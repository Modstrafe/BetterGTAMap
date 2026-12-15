//! A windowless OpenGL context for offscreen rendering through the production
//! renderer. Nothing is ever shown: on Windows a hidden helper window is created
//! only so WGL can initialise, and rendering targets an off-screen pbuffer and
//! the renderer's own framebuffer. The pixels come back via
//! [`vodka_view3d::render_offscreen`], which runs the live viewport's shaders.
//!
//! This is the authorised path to visual evidence with no visible window; it is
//! not the software rasteriser. On non-Windows hosts it reports that the path is
//! unavailable (the tracked crate still builds, so CI is unaffected).

use vodka_view3d::{Camera, Scene, Style};

/// Render a scene through the production renderer in a windowless GL context and
/// return RGBA8 pixels (top-left origin). Returns a descriptive error when a
/// context cannot be created (e.g. no GPU/driver, or an unsupported host).
pub fn render_scene_to_rgba(
    scene: &Scene,
    camera: &Camera,
    style: &Style,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    imp::render(scene, camera, style, width, height)
}

/// Run `work` with a windowless GL context current on this thread. The context
/// is gone when this returns, and so must be everything made with it.
pub fn with_gl<T>(
    width: u32,
    height: u32,
    work: impl FnOnce(&std::sync::Arc<glow::Context>) -> Result<T, String>,
) -> Result<T, String> {
    imp::with_gl(width, height, work)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::num::{NonZeroIsize, NonZeroU32};
    use std::sync::Arc;

    use glutin::config::{ConfigTemplateBuilder, GlConfig};
    use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, Version};
    use glutin::display::{Display, DisplayApiPreference, GlDisplay};
    use glutin::surface::SurfaceAttributesBuilder;
    use raw_window_handle::{
        RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
    };

    pub fn render(
        scene: &Scene,
        camera: &Camera,
        style: &Style,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, String> {
        with_gl(width, height, |gl| {
            vodka_view3d::render_offscreen(gl, scene, camera, style, width, height)
        })
    }

    // glow's context is neither Send nor Sync; egui_glow takes it in an Arc all the same.
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn with_gl<T>(
        width: u32,
        height: u32,
        work: impl FnOnce(&Arc<glow::Context>) -> Result<T, String>,
    ) -> Result<T, String> {
        let w = NonZeroU32::new(width).ok_or("zero width")?;
        let h = NonZeroU32::new(height).ok_or("zero height")?;

        // SAFETY: standard Win32 + WGL setup; the window is never shown and is
        // destroyed when `_win` drops.
        unsafe {
            let win = HiddenWindow::new()?;
            let mut wh = Win32WindowHandle::new(
                NonZeroIsize::new(win.hwnd).ok_or("null HWND")?,
            );
            wh.hinstance = NonZeroIsize::new(win.hinstance);
            let raw_window = RawWindowHandle::Win32(wh);
            let raw_display = RawDisplayHandle::Windows(WindowsDisplayHandle::new());

            let display = Display::new(raw_display, DisplayApiPreference::Wgl(Some(raw_window)))
                .map_err(|e| format!("WGL display: {e}"))?;

            // A window-capable, hardware-accelerated config (WGL creates the
            // context against the window's device context, so a pbuffer-only
            // config is rejected; a software config yields a GL 1.1 context
            // without framebuffer objects).
            let template = ConfigTemplateBuilder::new()
                .with_depth_size(24)
                .prefer_hardware_accelerated(Some(true))
                .build();
            let config = display
                .find_configs(template)
                .map_err(|e| format!("GL config: {e}"))?
                .reduce(|best, c| if c.depth_size() >= best.depth_size() { c } else { best })
                .ok_or("no GL config")?;

            // Ask for a modern core context so FBO/core-3 entry points load
            // (the production shaders target GL 3.3 / GLSL 330).
            let ctx_attrs = ContextAttributesBuilder::new()
                .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
                .build(Some(raw_window));
            let not_current = display
                .create_context(&config, &ctx_attrs)
                .map_err(|e| format!("GL context: {e}"))?;

            // A window surface on the hidden 16x16 window: it is only the GL
            // default framebuffer; we render to an off-screen FBO at the full
            // size and never present or show the window.
            let surf_attrs = SurfaceAttributesBuilder::<glutin::surface::WindowSurface>::new()
                .build(raw_window, w, h);
            let surface = display
                .create_window_surface(&config, &surf_attrs)
                .map_err(|e| format!("window surface: {e}"))?;
            let context = not_current
                .make_current(&surface)
                .map_err(|e| format!("make current: {e}"))?;

            let gl = Arc::new(glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)));
            {
                use glow::HasContext as _;
                let ver = gl.get_parameter_string(glow::VERSION);
                let rend = gl.get_parameter_string(glow::RENDERER);
                eprintln!("headless GL: {ver} / {rend}");
            }
            // Sanity: a couple of core-3 entry points must be present.
            if !gl_has(&display, "glGenFramebuffers") {
                return Err(
                    "GL context lacks framebuffer objects (glGenFramebuffers); driver too old for offscreen GL 3.3".into(),
                );
            }

            let done = work(&gl);

            // Release the context before the window/display drop.
            let _ = context;
            let _ = surface;
            done
        }
    }

    /// Whether the current GL context exposes a named entry point.
    fn gl_has(display: &Display, name: &str) -> bool {
        match CString::new(name) {
            Ok(cs) => !display.get_proc_address(cs.as_c_str()).is_null(),
            Err(_) => false,
        }
    }

    /// A never-shown Win32 window, used only to initialise WGL. Destroyed on drop.
    struct HiddenWindow {
        hwnd: isize,
        hinstance: isize,
    }

    impl HiddenWindow {
        unsafe fn new() -> Result<HiddenWindow, String> {
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, RegisterClassW, CW_USEDEFAULT, WNDCLASSW,
                WS_OVERLAPPEDWINDOW,
            };

            let hinstance = GetModuleHandleW(std::ptr::null());
            let class: Vec<u16> = "MapMasterHeadlessGL\0".encode_utf16().collect();
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.hInstance = hinstance;
            wc.lpszClassName = class.as_ptr();
            // Re-registration returns 0 with ERROR_CLASS_ALREADY_EXISTS; ignore.
            RegisterClassW(&wc);

            // WS_OVERLAPPEDWINDOW does NOT include WS_VISIBLE, so the window is
            // created hidden; we never call ShowWindow.
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                16,
                16,
                0,
                0,
                hinstance,
                std::ptr::null(),
            );
            if hwnd == 0 {
                return Err("CreateWindowExW failed".into());
            }
            Ok(HiddenWindow { hwnd, hinstance })
        }
    }

    impl Drop for HiddenWindow {
        fn drop(&mut self) {
            use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn render(
        _scene: &Scene,
        _camera: &Camera,
        _style: &Style,
        _width: u32,
        _height: u32,
    ) -> Result<Vec<u8>, String> {
        Err("headless GPU rendering is implemented on Windows (WGL) only".into())
    }

    pub fn with_gl<T>(
        _width: u32,
        _height: u32,
        _work: impl FnOnce(&std::sync::Arc<glow::Context>) -> Result<T, String>,
    ) -> Result<T, String> {
        Err("headless GPU rendering is implemented on Windows (WGL) only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vodka_view3d::{MeshData, MeshInstance};

    fn empty_scene() -> Scene {
        Scene {
            mesh_clip: None,
            stand_in_hole: None,
            mesh_view: Default::default(),
            lines: Vec::new(),
            boxes: Vec::new(),
            markers: Vec::new(),
            meshes: Vec::new(),
            hide_grid: false,
            ground: None,
        }
    }

    // Needs a real GPU / windowless GL context, so it is not run in CI (which
    // has none). Run on a workstation with: cargo test -p vodka-editor --
    // --ignored offscreen.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn offscreen_render_produces_a_nonuniform_image() {
        let scene = empty_scene();
        let camera = Camera::default();
        let style = Style::default();
        let px = render_scene_to_rgba(&scene, &camera, &style, 64, 64).expect("headless render");
        assert_eq!(px.len(), 64 * 64 * 4);
        // The sky gradient alone means the frame is not a single flat colour.
        assert!(px.chunks(4).any(|p| p != &px[0..4]), "image is uniform (nothing drawn)");
    }

    /// A clearly SYNTHETIC fixture (not an authentic GTA VI asset): a cube built
    /// from 12 flat-shaded triangles, ready to hand to the production renderer.
    fn synthetic_cube_scene(half: f32) -> Scene {
        let c = [
            [-half, -half, -half], [half, -half, -half], [half, half, -half], [-half, half, -half],
            [-half, -half, half], [half, -half, half], [half, half, half], [-half, half, half],
        ];
        let tris: [[usize; 3]; 12] = [
            [0, 1, 2], [0, 2, 3], // -Z
            [4, 6, 5], [4, 7, 6], // +Z
            [0, 5, 1], [0, 4, 5], // -Y
            [3, 2, 6], [3, 6, 7], // +Y
            [0, 3, 7], [0, 7, 4], // -X
            [1, 5, 6], [1, 6, 2], // +X
        ];
        let mut data = MeshData::default();
        for t in tris {
            let (a, b, cc) = (c[t[0]], c[t[1]], c[t[2]]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [cc[0] - a[0], cc[1] - a[1], cc[2] - a[2]];
            let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            n = [n[0] / len, n[1] / len, n[2] / len];
            let base = data.positions.len() as u32;
            for p in [a, b, cc] {
                data.positions.push(p);
                data.normals.push(n);
            }
            data.indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
        data.validate().expect("valid cube mesh");
        let mut scene = empty_scene();
        scene.meshes.push(MeshInstance {
            id: 1,
            version: 1,
            data: Arc::new(data),
            offset: [0.0, 0.0, 0.0],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: eframe::egui::Color32::WHITE,
            texture: None,
        });
        scene
    }

    /// The view modes through the production renderer, on a SYNTHETIC house: each
    /// one must really change the picture, in the way its name says.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn offscreen_view_modes_show_what_they_say() {
        use vodka_view3d::synthetic::{House, Leaf, DOOR};
        use vodka_view3d::{Line, MeshView, Vec3, Wires};
        let house = House { leaf: Leaf::Object, furniture: 3, ..House::default() };
        let size = 200u32;
        let mut cam = Camera::default();
        // Level, straight at the front wall from 9 m to the south, beside the door.
        cam.look_from(Vec3::new(2.2, -9.0, 1.0), 0.0);
        cam.pitch = 0.0;
        let shoot = |view: MeshView, drop_door: bool| {
            let mut s = empty_scene();
            s.hide_grid = true;
            s.meshes = house.instances();
            s.meshes.retain(|m| !drop_door || m.id != DOOR);
            s.mesh_view = view;
            render_scene_to_rgba(&s, &cam, &Style::default(), size, size).expect("render")
        };
        let at = |px: &[u8], x: u32, y: u32| -> [i32; 3] {
            let i = ((y * size + x) * 4) as usize;
            [px[i] as i32, px[i + 1] as i32, px[i + 2] as i32]
        };
        let differ = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
        let plain = shoot(MeshView::default(), false);
        let mid = size / 2;

        // Solid: the wall hides what is inside. See-through: the furniture shows.
        let no_furniture = |view: MeshView| {
            let mut s = empty_scene();
            s.hide_grid = true;
            s.meshes = House { furniture: 0, ..house }.instances();
            s.mesh_view = view;
            render_scene_to_rgba(&s, &cam, &Style::default(), size, size).expect("render")
        };
        assert_eq!(differ(&plain, &no_furniture(MeshView::default())), 0, "a solid wall hides the room");
        let xray = MeshView { opacity: 0.3, ..Default::default() };
        assert!(differ(&shoot(xray, false), &no_furniture(xray)) > 100, "X-ray must show the furniture");

        // Without walls the centre of the picture is no longer wall-coloured.
        let open = shoot(MeshView { hide_walls: true, ..Default::default() }, false);
        assert_ne!(at(&plain, mid, mid), at(&open, mid, mid));
        // Only the part above 2.5 m: the wall in the centre (1 m high) is gone.
        let upper = shoot(MeshView { only_box: Some(([-100.0, -100.0, 2.5], [100.0; 3])), ..Default::default() }, false);
        assert_ne!(at(&plain, mid, mid), at(&upper, mid, mid));
        // Wires over the surface leave most of it, wires alone leave little.
        let over = differ(&plain, &shoot(MeshView { wires: Wires::Over, ..Default::default() }, false));
        let only = differ(&plain, &shoot(MeshView { wires: Wires::Only, ..Default::default() }, false));
        assert!(over > 50 && only > over * 3, "over {over}, only {only}");
        // Walkable ground turns green, the wall does not change.
        let walk = shoot(MeshView { walkable: Some(35.0), ..Default::default() }, false);
        assert_eq!(at(&plain, mid, mid), at(&walk, mid, mid));
        let ground = at(&walk, mid, size - 10);
        assert!(ground[1] > ground[0] + 30 && ground[1] > ground[2] + 30, "{ground:?}");

        // A host line on top is drawn through the wall.
        let mut s = empty_scene();
        s.hide_grid = true;
        s.meshes = house.instances();
        s.lines = vec![Line { from: [2.2, 3.0, -50.0], to: [2.2, 3.0, 50.0], color: eframe::egui::Color32::RED, on_top: true }];
        let lined = render_scene_to_rgba(&s, &cam, &Style::default(), size, size).expect("render");
        assert!(differ(&plain, &lined) >= size as usize / 2, "the line must cross the picture");
    }

    /// A block-compressed texture whose alpha cuts holes, on one mesh used twice:
    /// each use in its own place and turned its own way.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn offscreen_block_textures_cut_holes_and_meshes_are_shared() {
        use vodka_view3d::scene::{TextureData, TextureFormat};
        use vodka_view3d::{Surface, Vec3};
        // BC1, 4x8: red above; below, the order of the two colours says that
        // index 3 is a hole.
        let red = [0x00, 0xf8, 0x00, 0x00, 0, 0, 0, 0];
        let hole = [0x00, 0x00, 0x00, 0xf8, 0xff, 0xff, 0xff, 0xff];
        let t = Arc::new(TextureData { width: 4, height: 8, format: TextureFormat::Bc1, levels: 1, data: [red, hole].concat() });
        // A square 2 m wide and high facing south, seen from 6 m south of it.
        let data = Arc::new(MeshData {
            positions: vec![[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 0.0, 1.0], [-1.0, 0.0, 1.0]],
            normals: vec![[0.0, -1.0, 0.0]; 4],
            uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            colors: vec![],
            indices: vec![0, 1, 2, 0, 2, 3],
            layers: None,
        });
        let shoot = |surface: Surface| {
            let mut s = empty_scene();
            s.hide_grid = true;
            let one = |x: f32, up: f32| MeshInstance {
                id: 1,
                version: 1,
                data: data.clone(),
                offset: [x, 0.0, 0.0],
                heading: 0.0,
                // up = -1: the same square upside down
                basis: Some([[up, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, up]]),
                surface,
                color: eframe::egui::Color32::WHITE,
                texture: Some(t.clone()),
            };
            s.meshes = vec![one(-1.5, 1.0), one(1.5, -1.0)];
            let mut cam = Camera::default();
            cam.look_from(Vec3::new(0.0, -6.0, 0.0), 0.0);
            cam.pitch = 0.0;
            render_scene_to_rgba(&s, &cam, &Style::default(), 200, 200).expect("render")
        };
        let red_at = |px: &[u8], x: usize, y: usize| {
            let i = (y * 200 + x) * 4;
            px[i] > 90 && px[i + 1] < 40 && px[i + 2] < 40
        };
        let px = shoot(Surface::Cutout);
        // 1.5 m to the side is 43 pixels from the middle, 0.5 m up 14.
        assert!(red_at(&px, 57, 86) && !red_at(&px, 57, 114), "left: red above, a hole below");
        assert!(!red_at(&px, 143, 86) && red_at(&px, 143, 114), "right: upside down");
        // Without the cut the lower half is there, and black.
        let i = (114 * 200 + 57) * 4;
        let solid = shoot(Surface::Solid);
        assert!(solid[i] < 30 && solid[i + 2] < 30 && px[i + 2] > 60, "{:?} {:?}", &solid[i..i + 3], &px[i..i + 3]);
        // Mixed by alpha: where it is 0 the sky shows, as through the hole.
        for s in [Surface::Decal, Surface::Glass] {
            let mixed = shoot(s);
            assert!(red_at(&mixed, 57, 86) && mixed[i..i + 3] == px[i..i + 3], "{s:?}");
        }
    }

    /// Ground shows each of its four textures where its vertices say so, in front
    /// of or behind things with one texture.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn offscreen_ground_mixes_its_four_textures() {
        use vodka_view3d::scene::{Layers, TextureData};
        use vodka_view3d::{MeshData, MeshInstance, Surface, Vec3};
        let plain = |c: [u8; 3]| Arc::new(TextureData::rgba8(1, 1, vec![c[0], c[1], c[2], 255]));
        let colours = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
        let [first, rest @ ..] = colours.map(plain);
        // Four squares of 1 m in a row facing south, one for each texture, and one
        // of half the first and half the second.
        let shares: [[u8; 3]; 5] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 0, 0], [128, 127, 0]];
        let mut m = MeshData::default();
        let mut weights = Vec::new();
        for (i, w) in shares.iter().enumerate() {
            let x = i as f32 - 2.5;
            let k = m.positions.len() as u32;
            m.positions.extend([[x, 0.0, -0.5], [x + 1.0, 0.0, -0.5], [x + 1.0, 0.0, 0.5], [x, 0.0, 0.5]]);
            m.normals.extend([[0.0, -1.0, 0.0]; 4]);
            m.uvs.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
            m.indices.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
            weights.extend([*w; 4]);
        }
        let single = m.clone();
        m.layers = Some(Layers { textures: rest, weights });
        let item = |id: u64, data: &MeshData, up: f32| MeshInstance {
            id,
            version: 1,
            data: Arc::new(data.clone()),
            offset: [0.0, 0.0, up],
            heading: 0.0,
            basis: None,
            surface: Surface::Solid,
            color: eframe::egui::Color32::WHITE,
            texture: Some(first.clone()),
        };
        let mut s = empty_scene();
        s.hide_grid = true;
        s.meshes = vec![item(1, &single, 1.2), item(2, &m, 0.0), item(3, &single, -1.2)];
        let mut cam = Camera::default();
        cam.look_from(Vec3::new(0.0, -6.0, 0.0), 0.0);
        cam.pitch = 0.0;
        let px = render_scene_to_rgba(&s, &cam, &Style::default(), 200, 200).expect("render");
        // Which channels are lit: 1 m is about 29 pixels.
        let lit = |x: i32, y: i32| { let i = ((100 - y) * 200 + 100 + x) as usize * 4; [0, 1, 2].map(|k| px[i + k] > 60) };
        let row = |y: i32| [-57, -29, 0, 29, 57].map(|x| lit(x, y));
        let (r, g, b, w, rg) = ([true, false, false], [false, true, false], [false, false, true], [true; 3], [true, true, false]);
        assert_eq!(row(0), [r, g, b, w, rg]);
        assert_eq!(row(34), [r; 5], "above: one texture");
        assert_eq!(row(-34), [r; 5], "below: one texture");
    }

    /// The map scan has a hole where the world's own geometry stands; nothing
    /// else is cut by it.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn offscreen_stand_ins_make_room_for_the_world() {
        use vodka_view3d::{Surface, Vec3};
        let shoot = |surface: Surface, hole: Option<[f32; 3]>| {
            let mut s = synthetic_cube_scene(5.0);
            s.hide_grid = true;
            s.stand_in_hole = hole;
            for m in &mut s.meshes {
                m.surface = surface;
            }
            let mut cam = Camera::default();
            cam.look_from(Vec3::new(0.0, -20.0, 1.0), 0.0);
            cam.pitch = 0.0;
            render_scene_to_rgba(&s, &cam, &Style::default(), 64, 64).expect("render")
        };
        let whole = shoot(Surface::Solid, None);
        assert_eq!(shoot(Surface::StandIn, None), whole, "without a hole a stand-in is solid");
        assert_eq!(shoot(Surface::Solid, Some([0.0, 0.0, 100.0])), whole, "only stand-ins are cut");
        assert_eq!(shoot(Surface::StandIn, Some([500.0, 0.0, 100.0])), whole, "a hole elsewhere cuts nothing");
        assert_ne!(shoot(Surface::StandIn, Some([0.0, 0.0, 100.0])), whole);
    }

    /// GPU visual-regression test through the PRODUCTION renderer (not the
    /// software rasteriser): render a synthetic cube and assert (1) the render is
    /// byte-for-byte deterministic across two passes — the property a visual
    /// baseline relies on — and (2) the cube actually draws, by occluding the sky
    /// in the centre of the frame (the centre differs from a geometry-free render
    /// through the same renderer and camera). GPU-gated so CI (no GPU) skips it.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn offscreen_cube_render_is_deterministic_and_occludes_the_sky() {
        let style = Style::default();
        let size = 256u32;
        let scene = synthetic_cube_scene(5.0);
        let (lo, hi) = vodka_view3d::scene_bounds(&scene).expect("cube has bounds");
        let cam = crate::photo::framed_camera(&crate::photo::STUDIO[1], lo, hi, 1.0); // three-quarter

        let a = render_scene_to_rgba(&scene, &cam, &style, size, size).expect("cube render");
        let b = render_scene_to_rgba(&scene, &cam, &style, size, size).expect("cube render 2");
        assert_eq!(a.len(), (size * size * 4) as usize);
        assert_eq!(a, b, "production GPU render is not deterministic");

        // Same camera, no geometry: the sky/grid only.
        let sky = render_scene_to_rgba(&empty_scene(), &cam, &style, size, size).expect("sky render");

        // The centre of the frame must change when the cube is present (it is
        // framed at the centre), proving real geometry was rasterised by the GPU.
        let idx = |x: u32, y: u32| ((y * size + x) * 4) as usize;
        let mut changed = 0u32;
        for y in (size / 2 - 32)..(size / 2 + 32) {
            for x in (size / 2 - 32)..(size / 2 + 32) {
                let i = idx(x, y);
                if a[i..i + 3] != sky[i..i + 3] {
                    changed += 1;
                }
            }
        }
        assert!(changed > 64 * 64 / 4, "cube did not occlude the sky in the centre (changed={changed})");
    }
}

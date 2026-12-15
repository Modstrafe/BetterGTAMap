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

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::num::{NonZeroIsize, NonZeroU32};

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

            let gl = glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s));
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

            let pixels = vodka_view3d::render_offscreen(&gl, scene, camera, style, width, height);

            // Release the context before the window/display drop.
            let _ = context;
            let _ = surface;
            pixels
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vodka_view3d::{MeshData, MeshInstance};

    fn empty_scene() -> Scene {
        Scene {
            mesh_clip: None,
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
            color: eframe::egui::Color32::WHITE,
            texture: None,
        });
        scene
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

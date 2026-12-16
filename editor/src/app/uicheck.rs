//! The editor used without a window: the real interface, the real renderer and
//! real pointer events, drawn into an off-screen picture. The steps click what a
//! person would click and look at what came of it.
//!
//! The world here is a SYNTHETIC house (see `vodka_view3d::synthetic`), never
//! the game's. Settings, map and mod folder are temporary, the user's own are
//! neither read nor written.

use super::*;
use crate::rooms::Room;
use eframe::egui_glow;
use eframe::glow::{self, HasContext as _};
use vodka_view3d::synthetic::{House, Leaf};

const SIZE: [u32; 2] = [1500, 900];
/// Where the synthetic property is in the world.
const PLACE: [f64; 3] = [100.0, 200.0, 11.0];

/// The editor on an off-screen picture.
struct Stage<'a> {
    gl: &'a Arc<glow::Context>,
    target: glow::Framebuffer,
    painter: egui_glow::Painter,
    ctx: egui::Context,
    app: EditorApp,
    time: f64,
    /// The keys held down.
    held: Modifiers,
    /// What was last put on the clipboard.
    clipboard: String,
    /// Every text on the screen after the last frame, with its place.
    texts: Vec<(String, Rect)>,
}

impl Stage<'_> {
    fn new(gl: &Arc<glow::Context>, app: EditorApp) -> Result<Stage<'_>, String> {
        let (w, h) = (SIZE[0] as i32, SIZE[1] as i32);
        // SAFETY: the context of `gl` is current on this thread.
        let target = unsafe {
            let target = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
            for (format, attachment) in [(glow::RGBA8, glow::COLOR_ATTACHMENT0), (glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)] {
                let buffer = gl.create_renderbuffer()?;
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
                gl.renderbuffer_storage(glow::RENDERBUFFER, format, w, h);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, attachment, glow::RENDERBUFFER, Some(buffer));
            }
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("the off-screen picture cannot be drawn to".into());
            }
            target
        };
        let painter = egui_glow::Painter::new(gl.clone(), "", None, true).map_err(|e| e.to_string())?;
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        Ok(Stage { gl, target, painter, ctx, app, time: 0.0, held: Modifiers::NONE, clipboard: String::new(), texts: Vec::new() })
    }

    /// One frame with these events, drawn.
    fn frame(&mut self, mut events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        events.insert(0, egui::Event::ModifiersChanged(self.held));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE[0] as f32, SIZE[1] as f32))),
            time: Some(self.time),
            max_texture_side: Some(self.painter.max_texture_side()),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
        for c in &out.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                self.clipboard = t.clone();
            }
        }
        self.texts.clear();
        for s in &out.shapes {
            collect_texts(&s.shape, s.clip_rect, &mut self.texts);
        }
        let shapes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        // SAFETY: as above.
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target)) };
        self.painter.clear(SIZE, [0.0, 0.0, 0.0, 1.0]);
        self.painter.paint_and_update_textures(SIZE, out.pixels_per_point, &shapes, &mut out.textures_delta);
    }

    /// A few frames without input: menus open and the layout settles.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
        // Meshes come to the GPU over several frames.
        for _ in 0..2000 {
            if self.app.view3d.waiting() == 0 {
                break;
            }
            self.frame(Vec::new());
        }
    }

    /// Turns the wheel over the form on the right until `text` is in view.
    fn scroll_to(&mut self, text: &str) -> Result<(), String> {
        let over = Pos2::new(SIZE[0] as f32 - 200.0, SIZE[1] as f32 * 0.5);
        for turn in std::iter::once(5000.0).chain([-150.0; 30]) {
            self.wheel(over, turn);
            let low = SIZE[1] as f32 * 0.8;
            if turn < 0.0 && self.texts.iter().any(|(t, r)| t == text && r.max.y < low) {
                return Ok(());
            }
        }
        // At the very end of the form it may stay lower.
        ensure(self.texts.iter().any(|(t, _)| t == text), &format!("\"{text}\" is nowhere in the form"))
    }

    fn wheel(&mut self, over: Pos2, turn: f32) {
        self.frame(vec![egui::Event::PointerMoved(over)]);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, turn),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: self.held,
        };
        self.frame(vec![wheel]);
        self.rest();
    }

    /// Half a second: what opens or scrolls has come to rest.
    fn rest(&mut self) {
        for _ in 0..30 {
            self.frame(Vec::new());
        }
    }

    fn click_at(&mut self, pos: Pos2) {
        let modifiers = self.held;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        // Clicks far enough apart not to be one double click.
        self.time += 1.0;
        self.settle();
    }

    /// Writes a number into the field whose text starts at `pos`.
    fn write_at(&mut self, pos: Option<Pos2>, text: &str) -> Result<(), String> {
        self.click_at(pos.ok_or_else(|| format!("there is no field for {text}"))?);
        self.frame(vec![egui::Event::Text(text.into())]);
        self.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        self.rest();
        Ok(())
    }

    /// The middle of the `n`th text that is `part`, from the top.
    fn nth(&self, part: &str, n: usize) -> Option<Pos2> {
        let mut all: Vec<Pos2> = self.texts.iter().filter(|(t, _)| t.trim() == part).map(|(_, r)| r.center()).collect();
        all.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        all.get(n).copied()
    }

    fn double_click_at(&mut self, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false, true, false] {
            self.frame(vec![button(pressed)]);
        }
        self.time += 1.0;
        self.settle();
    }

    /// The left button held from `a` to `b`.
    fn drag(&mut self, a: Pos2, b: Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(a)]);
        self.frame(vec![button(a, true)]);
        for k in 1..=10 {
            self.frame(vec![egui::Event::PointerMoved(a.lerp(b, k as f32 / 10.0))]);
        }
        self.frame(vec![button(b, false)]);
        self.time += 1.0;
        self.settle();
    }

    /// Click the one thing on the screen that says exactly `text`.
    fn click(&mut self, text: &str) -> Result<(), String> {
        self.click_where(text, |t| t == text)
    }

    /// Click the one thing that starts with `text`.
    fn click_start(&mut self, text: &str) -> Result<(), String> {
        self.click_where(text, |t| t.starts_with(text))
    }

    fn click_where(&mut self, text: &str, is: impl Fn(&str) -> bool) -> Result<(), String> {
        let found: Vec<Rect> = self.texts.iter().filter(|(t, _)| is(t)).map(|(_, r)| *r).collect();
        match found[..] {
            [r] => {
                self.click_at(r.center());
                Ok(())
            }
            _ => Err(format!("\"{text}\" is on the screen {} times, not once", found.len())),
        }
    }

    fn sees(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t.contains(text))
    }

    /// Where a point of the scene is in the 3D view.
    fn in_view(&self, p: [f32; 3]) -> Result<Pos2, String> {
        let rect = self.app.view3d.rect();
        self.app.view3d.camera.project(rect, p.into()).filter(|s| rect.contains(*s)).ok_or(format!("{p:?} is not in the view"))
    }

    fn pixels(&self) -> egui::ColorImage {
        // SAFETY: as above.
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target)) };
        self.painter.read_screen_rgba(SIZE)
    }

    fn save(&self, out: Option<&Path>, name: &str) -> Result<(), String> {
        let Some(dir) = out else { return Ok(()) };
        let img = self.pixels();
        let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b(), 255]).collect();
        let path = dir.join(name);
        image::save_buffer(&path, &rgba, SIZE[0], SIZE[1], image::ColorType::Rgba8).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// How many pixels of the 3D view differ from `before`.
    fn changed_in_view(&self, before: &egui::ColorImage) -> usize {
        let now = self.pixels();
        let r = self.app.view3d.rect();
        let (w, h) = (SIZE[0] as usize, SIZE[1] as usize);
        let (x0, x1) = (r.left().max(0.0) as usize, (r.right() as usize).min(w));
        let (y0, y1) = (r.top().max(0.0) as usize, (r.bottom() as usize).min(h));
        (y0..y1).flat_map(|y| (x0..x1).map(move |x| y * w + x)).filter(|&i| now.pixels()[i] != before.pixels()[i]).count()
    }
}

fn collect_texts(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| collect_texts(s, clip, out)),
        Shape::Text(t) => {
            let r = t.visual_bounding_rect().intersect(clip);
            if r.is_positive() {
                out.push((t.galley.text().to_owned(), r));
            }
        }
        _ => {}
    }
}

/// What the game would say of the made-up house: one room behind its door.
fn interior() -> crate::worldscene::Interior {
    use crate::worldscene::{Interior, Portal, Room};
    let p = [PLACE[0] as f32, PLACE[1] as f32, PLACE[2] as f32 - 1.0];
    let at = |x: f32, y: f32, z: f32| [p[0] + x, p[1] + y, p[2] + z];
    Interior {
        name: 1,
        rooms: vec![Room { name: 0, lo: at(-20.0, -20.0, -5.0), hi: at(20.0, 20.0, 10.0) }, Room { name: 2, lo: at(-3.8, 0.2, 0.0), hi: at(3.8, 5.8, 2.9) }],
        portals: vec![Portal { rooms: [1, 0], flags: 0, corners: vec![at(-0.5, 0.0, 0.0), at(0.5, 0.0, 0.0), at(0.5, 0.0, 2.1), at(-0.5, 0.0, 2.1)] }],
        holds: Vec::new(),
    }
}

/// In front of the house, a wall nobody sees that stops people, and next to it
/// one that stops bullets.
fn solids() -> Vec<crate::collision::Solid> {
    let p = [PLACE[0] as f32, PLACE[1] as f32, PLACE[2] as f32 - 1.0];
    let wall = |x: f32, flags| crate::collision::Solid {
        flags,
        material: 1,
        thing: false,
        verts: [(0.0, 0.0), (3.0, 0.0), (3.0, 2.5), (0.0, 2.5)].iter().map(|(a, z)| [p[0] + x + a, p[1] - 1.5, p[2] + z]).collect(),
        indices: vec![0, 1, 2, 0, 2, 3],
    };
    // Inside: the floor, a shelf 1 m above it, and the ceiling.
    let flat = |x: [f32; 2], y: [f32; 2], z: f32| crate::collision::Solid {
        flags: 0x3e,
        material: 2,
        thing: z == 1.0,
        verts: [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])].iter().map(|(x, y)| [p[0] + x, p[1] + y, p[2] + z]).collect(),
        indices: vec![0, 1, 2, 0, 2, 3],
    };
    // And open ground behind the camera, to put a room on.
    vec![
        wall(-3.5, 0x3c),
        wall(0.5, 0x02),
        flat([-4.0, 4.0], [0.0, 6.0], 0.0),
        flat([1.0, 3.0], [4.0, 5.0], 1.0),
        flat([-4.0, 4.0], [0.0, 6.0], 2.9),
        flat([10.0, 40.0], [-40.0, -10.0], 0.0),
    ]
}

/// The synthetic house as world geometry around [`PLACE`].
fn world() -> World {
    let house = House { leaf: Leaf::Object, furniture: 3, ..Default::default() };
    let mut instances = house.instances();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for m in &mut instances {
        // As in a `.mmscene`: the vertices themselves are in the world.
        let mut data = (*m.data).clone();
        for p in &mut data.positions {
            *p = [p[0] + PLACE[0] as f32, p[1] + PLACE[1] as f32, p[2] + PLACE[2] as f32 - 1.0];
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        m.data = Arc::new(data);
    }
    let scene = crate::worldscene::WorldScene {
        instances,
        center: [0.0; 3],
        bounds: Some((lo, hi)),
        textured: 0,
        textures: 0,
        interiors: vec![interior()],
        solids: solids(),
        pieces: Vec::new(),
    };
    World::new(scene, "synthetic house".into(), None)
}

/// The made-up model of the library's workbench: all of it behind its origin.
const BENCH: [[f32; 3]; 2] = [[-1.0, -1.4, 0.0], [1.0, -0.4, 0.8]];

fn ensure(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what.to_owned())
    }
}

/// Run `steps` on the editor with one property at `place` open. Settings, map and
/// mod folder are temporary. Must be the only thing the process does: the
/// folders go through the environment.
fn with_editor(
    place: [f64; 3],
    heading: f64,
    prepare: impl FnOnce(&mut EditorApp),
    out: Option<&Path>,
    steps: impl FnOnce(&mut Stage, Option<&Path>) -> Result<(), String>,
) -> i32 {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => {
            println!("no temporary folder: {e}");
            return 1;
        }
    };
    let (config, map, mods) = (dir.path().join("config"), dir.path().join("map"), dir.path().join("mod"));
    for d in [&config, &map, &mods].into_iter().map(|p| p.as_path()).chain(out) {
        if let Err(e) = std::fs::create_dir_all(d) {
            println!("{}: {e}", d.display());
            return 1;
        }
    }
    std::env::set_var("VODKAEDIT_CONFIG_DIR", &config);
    // A map given by the caller is looked at as it is.
    if std::env::var_os(mapscan::MAP_DIR_ENV).is_none() {
        std::env::set_var(mapscan::MAP_DIR_ENV, &map);
    }
    let done = crate::headless::with_gl(SIZE[0], SIZE[1], |gl| {
        let mut app = EditorApp::new(None);
        prepare(&mut app);
        let mut store = Store::load(&mods);
        let premises =
            Premises { id: "prop.check".into(), name: "Check".into(), kind: "house".into(), price: 1000, position: place, heading, ..Default::default() };
        store.premises.push(Doc::new_unsaved(premises));
        store.save_premises(0)?;
        app.open_folder(mods.clone(), false);
        let mut stage = Stage::new(gl, app)?;
        let result = steps(&mut stage, out);
        if result.is_err() {
            stage.save(out, "failed.png")?;
        }
        stage.app.view3d.destroy(gl);
        stage.app.showroom.view.destroy(gl);
        stage.painter.destroy();
        result
    });
    match done {
        Ok(()) => {
            println!("The interface did what it should.");
            0
        }
        Err(e) => {
            println!("FAILED: {e}");
            1
        }
    }
}

/// `--ui-check [picture folder]`: 0 when every step did what it should.
pub fn run(out: Option<&Path>) -> i32 {
    // No file there: the game's geometry is not loaded, the house takes its place.
    std::env::set_var(WORLD_SCENE_ENV, "none.mmscene");
    std::env::remove_var(mapscan::MAP_DIR_ENV);
    let models = match tempfile::tempdir().and_then(|d| {
        let mut model = crate::propmodels::box_scene(BENCH[0], BENCH[1], [230, 20, 200, 255], None);
        model.extend(crate::propmodels::box_top(BENCH[0], BENCH[1]));
        std::fs::write(d.path().join("prop_am_workbench_metal_01a.mmscene"), model)?;
        make_room(d.path())?;
        make_vehicles(d.path()).map(|_| d)
    }) {
        Ok(d) => d,
        Err(e) => {
            println!("no folder for models: {e}");
            return 1;
        }
    };
    std::env::set_var(crate::propmodels::MODELS_ENV, models.path());
    std::env::set_var(crate::vehicles::VEHICLES_ENV, models.path());
    std::env::set_var(crate::rooms::ROOMS_ENV, models.path());
    with_editor(PLACE, 0.0, |app| app.world = Some(world()), out, steps)
}

/// `--fly-world <project> <name> [picture folder]`: fly over one of the project's
/// own worlds, from corner to corner at 60 metres a second, and say how long the
/// frames took while its parts came and went.
pub fn fly_world(project: &Path, name: &str, out: Option<&Path>) -> i32 {
    std::env::set_var(WORLD_SCENE_ENV, "none.mmscene");
    std::env::remove_var(mapscan::MAP_DIR_ENV);
    let atlas = crate::ownworlds::Atlas::load(project);
    let Some(world) = atlas.find(name).cloned() else {
        println!("there is no world {name} in {}", project.display());
        return 1;
    };
    let mut place = world.at;
    place[2] += 1.0;
    let steps = |s: &mut Stage, out: Option<&Path>| {
        s.app.worlds.atlas = atlas;
        s.app.show_world(Some(name), &s.ctx.clone());
        let (lo, hi) = world
            .cells
            .iter()
            .fold((world.cells[0].lo, world.cells[0].hi), |(lo, hi), c| ([0, 1, 2].map(|k| lo[k].min(c.lo[k])), [0, 1, 2].map(|k| hi[k].max(c.hi[k]))));
        let at = |share: f32| vodka_view3d::Vec3::new(lo[0] + (hi[0] - lo[0]) * share, lo[1] + (hi[1] - lo[1]) * share, lo[2] + 60.0);
        let way = (at(1.0) - at(0.0)).length();
        let begin = Instant::now();
        let (mut frames, mut seen, mut flown, mut whole) = (Vec::new(), None, 0.0f32, None);
        let mut pictures = [0.0, 0.5, 0.9].into_iter().peekable();
        while flown < way {
            let camera = &mut s.app.view3d.camera;
            camera.look_from(at(flown / way), -45.0);
            camera.pitch = -18.0;
            let f = Instant::now();
            s.frame(Vec::new());
            // SAFETY: the context is current; the GPU's work is to count as well.
            unsafe { s.gl.finish() };
            let took = f.elapsed().as_secs_f32();
            frames.push(took * 1e3);
            let state = s.app.worlds.stream.as_ref().ok_or("the world is gone")?.state.clone();
            if let Some(e) = state.error {
                return Err(e);
            }
            if state.near > 0 && seen.is_none() {
                seen = Some(begin.elapsed().as_secs_f32());
            }
            // Once the first frame has put the camera where it is to be.
            if frames.len() > 3 && state.coming == 0 && s.app.view3d.waiting() == 0 && whole.is_none() {
                whole = Some(begin.elapsed().as_secs_f32());
            }
            // One sees the start whole, and flies when it is.
            if whole.is_none() {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            if pictures.next_if(|p| *p * way <= flown).is_some() {
                s.save(out, &format!("fly-{:02.0}.png", flown / way * 100.0))?;
            }
            std::thread::sleep(Duration::from_secs_f32((1.0 / 60.0 - took).max(0.0)));
            flown += f.elapsed().as_secs_f32().min(0.2) * 60.0;
        }
        let state = s.app.worlds.stream.as_ref().ok_or("the world is gone")?.state.clone();
        frames.sort_by(f32::total_cmp);
        let share = |p: f32| frames[((frames.len() - 1) as f32 * p) as usize];
        println!(
            "{} parts; the first in full after {:.1} s, all that is to be there after {:.1} s",
            state.all,
            seen.unwrap_or_default(),
            whole.unwrap_or_default()
        );
        println!(
            "{:.0} m flown, {} frames: half of them within {:.1} ms, 95 % within {:.1} ms, 99 % within {:.1} ms, the longest {:.1} ms",
            way,
            frames.len(),
            share(0.5),
            share(0.95),
            share(0.99),
            share(1.0)
        );
        println!("at the end: {} parts in full, {} simplified, {} on their way, {} over the budget", state.near, state.far, state.coming, state.over);
        Ok(())
    };
    with_editor(place, 0.0, |_| (), out, steps)
}

/// How far the top surfaces of the loaded world are from the heights the mod
/// measured in the running game, when there is a map scan of the place: the
/// share of points within 0.25 m and the median distance. Two sources that know
/// nothing of each other. With `shift` the world is moved aside first, to see
/// what a wrong place would score.
fn against_the_scan(s: &Stage, place: [f64; 3], shift: f32) -> Option<(usize, f64, f32)> {
    // Probes go through leaves; what is see-through was not measured either.
    let solid: Vec<_> = s.app.world.as_ref()?.scene.placed(place).into_iter().filter(|i| i.surface == vodka_view3d::Surface::Solid).collect();
    heights(s, place, &solid, shift)
}

/// The same for any geometry in the scene of the open place.
fn heights(s: &Stage, place: [f64; 3], solid: &[vodka_view3d::MeshInstance], shift: f32) -> Option<(usize, f64, f32)> {
    let w = s.app.world.as_ref()?;
    let [cx, cy, r] = w.hole(place)?;
    let ground = s.app.ground.as_ref()?;
    let bvh = vodka_view3d::Bvh::build(solid);
    let mut off: Vec<f32> = Vec::new();
    let n = (r / 2.0) as i32;
    for (i, j) in (-n..=n).flat_map(|i| (-n..=n).map(move |j| (i, j))) {
        // The scan has a height every 2 m.
        let (dx, dy) = (i as f32 * 2.0, j as f32 * 2.0);
        if dx.hypot(dy) > r - 4.0 {
            continue;
        }
        let Some(h) = ground.height(cx + dx, cy + dy) else { continue };
        let ray = vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(cx + dx + shift, cy + dy, 900.0), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
        if let Some(hit) = bvh.cast(&ray, 0.0, 2000.0) {
            off.push((hit.point.z - h).abs());
        }
    }
    off.sort_by(f32::total_cmp);
    let near = off.iter().filter(|d| **d < 0.25).count();
    (!off.is_empty()).then(|| (off.len(), near as f64 / off.len() as f64, off[off.len() / 2]))
}

/// Does the collision of objects lie where one sees them? Looks down every half
/// metre; where an object's is on top, the share of the spots with something
/// visible within 5 cm of it. With `shift` what is seen is moved aside first.
fn things_against_what_is_seen(s: &mut Stage, place: [f64; 3], shift: f32) -> Option<(usize, f64)> {
    use crate::collision::{Show, Stops};
    let w = s.app.world.as_mut()?;
    let [cx, cy, r] = w.hole(place)?;
    let mut top = |map_only: bool| {
        w.collision.map_only = map_only;
        vodka_view3d::Bvh::build(&w.collision.instances(Stops::People, Show::Only, place))
    };
    let (map, all) = (top(true), top(false));
    let seen = vodka_view3d::Bvh::build(&w.scene.placed(place));
    let down = |x: f32, y: f32, z: f32| vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(x, y, z), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
    let (mut n, mut near) = (0usize, 0usize);
    let k = (r * 2.0) as i32;
    for (i, j) in (-k..=k).flat_map(|i| (-k..=k).map(move |j| (i, j))) {
        let (x, y) = (cx + i as f32 * 0.5 + 0.13, cy + j as f32 * 0.5 + 0.17);
        if (x - cx).hypot(y - cy) > r - 4.0 {
            continue;
        }
        let Some(thing) = all.cast(&down(x, y, 900.0), 0.0, 2000.0).map(|h| h.point.z) else { continue };
        if map.cast(&down(x, y, 900.0), 0.0, 2000.0).is_some_and(|h| h.point.z > thing - 0.1) {
            continue;
        }
        n += 1;
        near += usize::from(seen.cast(&down(x + shift, y, thing + 0.05), 0.0, 0.1).is_some());
    }
    (n > 0).then(|| (n, near as f64 / n as f64))
}

/// Rooms of the game joined to each other, and one behind a door of a building.
fn real_joints(s: &mut Stage, place: [f64; 3], out: Option<&Path>) -> Result<(), String> {
    let list = s.app.rooms.of.list.as_ref().ok_or("there is no list of rooms")?;
    let doorways = |r: &Room| r.openings.iter().filter(|o| o.is_doorway()).count();
    let bed = list
        .all
        .iter()
        .filter(|r| r.doorway().is_some_and(|o| o.width < 1.5))
        .min_by(|a, b| (a.area - 15.0).abs().total_cmp(&(b.area - 15.0).abs()))
        .ok_or("no room with a doorway")?
        .clone();
    let hall = list
        .all
        .iter()
        .filter(|r| doorways(r) > 1 && r.doorway().is_some_and(|o| o.width < 1.5))
        .min_by(|a, b| a.area.total_cmp(&b.area))
        .ok_or("no room with two doorways")?
        .clone();
    let put = |s: &mut Stage, rooms: &[&Room]| -> Result<(), String> {
        let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
        doc.data.props = rooms.iter().enumerate().map(|(n, r)| Prop::new(&r.name(), &r.label(), [0.0, -12.0 * n as f64, -0.97])).collect();
        s.app.sel = Sel::Prop(0);
        models_are_ready(s, 120)
    };
    put(s, &[&hall, &bed])?;
    s.app.clear_the_room(0, &hall);
    s.app.sel = Sel::Prop(1);
    s.settle();
    let offer = s
        .app
        .joints(1)
        .offers
        .into_iter()
        .filter(|o| matches!(o.to, roombook::To::Room(0)))
        .min_by(|a, b| a.width().total_cmp(&b.width()))
        .ok_or("the hall is not offered to join to")?;
    s.app.join_room(1, &bed, &offer);
    s.settle();
    for (n, r) in [(0, &hall), (1, &bed)] {
        s.app.sel = Sel::Prop(n);
        let (_, fit) = s.app.room_fit().ok_or("the room is not selected")?;
        let said = roombook::describe(fit, &s.app.joints(n));
        println!("    {} of {:.1} m2, joined to {:?}: {}; way in: {}", r.name(), r.area, s.app.joints(n).with, said[0].1, said[1].1);
        ensure(!s.app.joints(n).with.is_empty() && !s.app.joints(n).shut, "the rooms are not joined, or have no way in")?;
    }
    // From the hall through both doorways.
    s.app.sel = Sel::None;
    let through = offer.seen_from(3.0);
    s.app.view3d.camera.look_from(through.0, through.1);
    s.settle();
    s.save(out, "rooms-joined.png")?;
    s.app.view3d.camera.look_from(through.0 + vodka_view3d::Vec3::new(-9.0, -9.0, 9.0), -45.0);
    s.app.view3d.camera.pitch = -38.0;
    s.settle();
    s.save(out, "rooms-joined-outside.png")?;
    println!("ok  two rooms of the game are joined, with a way in from outside");

    // Behind the doors around, the nearest first.

    let mut doors = s.app.around.doors.clone();
    let near = |d: &crate::surroundings::DoorHere| (d.at[0] - place[0]).hypot(d.at[1] - place[1]);
    doors.sort_by(|a, b| near(a).total_cmp(&near(b)));
    let (mut tried, mut open, mut clear, mut inside) = (0, 0, 0, 0);
    for d in doors.iter().take(40) {
        put(s, &[&bed])?;
        let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
        doc.data.doors = vec![crate::doors::door_of(&d.record, d.heading, place, "Door")];
        let Some(offer) = s.app.joints(0).offers.into_iter().next() else { return Err("the door is not offered to join to".into()) };
        s.app.join_room(0, &bed, &offer);
        s.settle();
        let walled = match s.app.joints(0).with.first() {
            Some((_, roombook::Of::Building { walled })) => *walled,
            _ => return Err("the room is not behind the door".into()),
        };
        open += usize::from(!walled);
        let (_, fit) = s.app.room_fit().ok_or("the room is not selected")?;
        tried += 1;
        let fits = fit.is_some_and(|f| f.is_clear());
        clear += fits as usize;
        if fits || !walled {
            let said = roombook::describe(fit, &s.app.joints(0));
            println!("    behind a door ({}): {}; way in: {}", crate::doors::space_label(d.record.space), said[0].1, said[1].1);
        }
        if fits && !walled && fit.is_some_and(|f| f.roofed >= 0.95) {
            inside += 1;
            if inside > 1 {
                continue;
            }
            let from = offer.seen_from(5.0);
            s.app.view3d.camera.look_from(from.0, from.1);
            s.settle();
            s.save(out, "room-behind-door.png")?;
            s.app.look_into_room(0, &bed);
            s.settle();
            s.save(out, "room-behind-door-inside.png")?;
        }
    }
    println!("ok  a room put behind {tried} doors of buildings; {open} of them have an opening in the wall, behind {clear} nothing is in its way, and {inside} have both and hide it in the building");
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    (doc.data.props, doc.data.doors) = (Vec::new(), Vec::new());
    s.app.sel = Sel::None;
    s.settle();
    Ok(())
}

/// `--ui-world <x> <y> <z> [heading] [picture folder]`: open a property at a
/// place of the real world and see that its surroundings load by themselves.
/// Needs the game and the reader; the pictures show the game's assets and stay
/// on this computer.
pub fn run_world(place: [f64; 3], heading: f64, out: Option<&Path>) -> i32 {
    std::env::remove_var(WORLD_SCENE_ENV);
    with_editor(
        place,
        heading,
        |_| (),
        out,
        |s, out| {
            s.settle();
            ensure(s.app.world_loader.busy() || s.app.world.is_some(), "nothing is being loaded")?;
            ensure(s.sees("Loading the world") || s.app.world.is_some(), "the editor does not say that it is loading")?;
            let t = Instant::now();
            let mut slowest = 0.0f64;
            let mut loaded = None;
            while s.app.world.is_none() || s.app.view3d.waiting() > 0 {
                if s.app.world.is_some() && loaded.is_none() {
                    loaded = Some(t.elapsed().as_secs_f64());
                }
                if let Some(e) = s.app.world_loader.error() {
                    return Err(e.to_owned());
                }
                ensure(t.elapsed() < Duration::from_secs(300), "the world did not load in 5 minutes")?;
                let f = Instant::now();
                s.frame(Vec::new());
                slowest = slowest.max(f.elapsed().as_secs_f64());
                std::thread::sleep(Duration::from_millis(if loaded.is_some() { 0 } else { 16 }));
            }
            println!(
                "ok  the world loaded by itself in {:.1} s and was on the GPU after {:.1} s; the longest frame meanwhile took {:.0} ms",
                loaded.unwrap_or_else(|| t.elapsed().as_secs_f64()),
                t.elapsed().as_secs_f64(),
                slowest * 1e3
            );
            let w = s.app.world.as_ref().ok_or("no world")?;
            ensure(w.region.is_some_and(|r| r.serves(place[0], place[1])), "another region was loaded")?;
            println!("    {} objects, {} with textures", w.scene.instances.len(), w.scene.textured);
            let eye = vodka_view3d::Vec3::new(0.0, 0.0, 0.7);
            s.app.view3d.camera.look_from(eye, heading as f32);
            s.settle();
            ensure(!s.app.world_loader.busy(), "the world is loaded again and again")?;
            ensure(s.sees("World: "), "the editor does not say what it loaded")?;
            if let Some(e) = s.app.view3d.texture_error() {
                return Err(e);
            }
            s.save(out, "world-street.png")?;
            if let Some((n, near, median)) = against_the_scan(s, place, 0.0) {
                println!("ok  against the heights measured in the game: {:.0} % of {n} points within 0.25 m, median {median:.2} m", near * 100.0);
                if let Some((_, wrong, m)) = against_the_scan(s, place, 10.0) {
                    println!("    moved 10 m aside for comparison: {:.0} %, median {m:.2} m", wrong * 100.0);
                    ensure(near > wrong, "the world fits the measured heights no better than when it is moved")?;
                }
            }
            for (stops, name) in crate::collision::Stops::EACH {
                // The game was asked for the height of the ground: objects are not in that.
                let solid = s
                    .app
                    .world
                    .as_mut()
                    .map(|w| {
                        w.collision.map_only = true;
                        w.collision.instances(stops, crate::collision::Show::Only, place)
                    })
                    .unwrap_or_default();
                if let Some((n, near, median)) = heights(s, place, &solid, 0.0) {
                    println!(
                        "    the collision that stops {name}, {} triangles: {:.1} % of {n} points, median {median:.3} m",
                        s.app.world.as_ref().map_or(0, |w| w.collision.triangles(stops)),
                        near * 100.0
                    );
                }
            }
            if let Some((n, near)) = things_against_what_is_seen(s, place, 0.0) {
                let aside = things_against_what_is_seen(s, place, 2.0).map_or(0.0, |a| a.1);
                println!(
                    "ok  the collision of objects lies on what one sees at {:.1} % of {n} spots; with that moved 2 m aside, at {:.1} %",
                    near * 100.0,
                    aside * 100.0
                );
                ensure(near > aside, "the collision of objects is not where they are seen")?;
            }
            let t = Instant::now();
            while !s.app.around.done {
                ensure(t.elapsed() < Duration::from_secs(120), "the doors were not found in 2 minutes")?;
                s.frame(Vec::new());
                std::thread::sleep(Duration::from_millis(16));
            }
            println!("ok  the doors were found in {:.1} s more", t.elapsed().as_secs_f64());
            // Turning around once, each frame waited for.
            let mut own: Vec<f64> = Vec::new();
            let mut times: Vec<f64> = (0..72)
                .map(|k| {
                    s.app.view3d.camera.look_from(eye, heading as f32 + k as f32 * 5.0);
                    let f = Instant::now();
                    s.frame(Vec::new());
                    own.push(f.elapsed().as_secs_f64() * 1e3);
                    // SAFETY: the context is current on this thread.
                    unsafe { s.gl.finish() };
                    f.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            times.sort_by(f64::total_cmp);
            own.sort_by(f64::total_cmp);
            let half = times.len() / 2;
            println!(
                "ok  a frame takes {:.1} ms (median of {}), at worst {:.1} ms; {:.1} ms of it before the GPU is waited for",
                times[half],
                times.len(),
                times[times.len() - 1],
                own[half]
            );
            s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, -60.0, 45.0), 0.0);
            s.app.view3d.camera.pitch = -30.0;
            s.settle();
            s.save(out, "world-above.png")?;
            for (show, stops, name) in [
                (crate::collision::Show::Over, crate::collision::Stops::People, "world-collision-over.png"),
                (crate::collision::Show::Only, crate::collision::Stops::All, "world-collision.png"),
            ] {
                (s.app.look.collision, s.app.look.stops) = (show, stops);
                s.settle();
                s.save(out, name)?;
            }
            s.app.look = Default::default();

            // The library's things on the ground in front of the place.
            let names: Vec<String> = s.app.lib.builtin.iter().map(|p| p.model.clone()).collect();
            for (i, n) in names.iter().enumerate() {
                let at = [(i % 6) as f32 * 2.5 - 6.0, (i / 6) as f32 * 3.0 + 3.0];
                let down = vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(at[0], at[1], 3.0), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
                let z = s.app.stand(&down, place).map_or(0.0, |p| p[2]);
                let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
                doc.data.props.push(Prop::new(n, "", [at[0] as f64, at[1] as f64, z as f64 - 1.0]));
            }
            let t = Instant::now();
            s.frame(Vec::new());
            while s.app.models.busy() {
                ensure(t.elapsed() < Duration::from_secs(120), "the models did not load in 2 minutes")?;
                s.frame(Vec::new());
                std::thread::sleep(Duration::from_millis(16));
            }
            if let Some(e) = s.app.models.error() {
                return Err(e.to_owned());
            }
            let missing: Vec<&str> = names.iter().filter(|n| s.app.models.get(n).is_none()).map(|n| n.as_str()).collect();
            ensure(missing.is_empty(), &format!("not in the game: {}", missing.join(", ")))?;
            println!("ok  the {} models of the library came in {:.1} s", names.len(), t.elapsed().as_secs_f64());
            // Standing at the origin, the ray goes down through the middle of each.
            let through: Vec<_> = names
                .iter()
                .filter_map(|n| {
                    let (shape, solid) = (s.app.models.shape(n)?, s.app.models.get(n)?.collision.as_ref()?);
                    let ray = vodka_view3d::Ray {
                        origin: vodka_view3d::Vec3::new(shape.middle[0], shape.middle[1], 50.0),
                        dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0),
                    };
                    Some((n, solid.cast(&ray, [0.0; 3], 0.0).map(|m| m.0.z), shape.middle[2] + shape.size[2] * 0.5))
                })
                .collect();
            for (n, z, top) in &through {
                println!("    {n}: {} of {top:.2} m", z.map_or("nothing at its middle,".into(), |z| format!("one stands at {z:.2}")));
            }
            ensure(!through.is_empty(), "no model of the library is solid")?;
            println!("ok  {} of them are solid", through.len());
            s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, -4.0, 3.5), 0.0);
            s.app.view3d.camera.pitch = -18.0;
            s.settle();
            s.save(out, "world-props.png")?;
            let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
            doc.data.props.clear();

            let rooms = s.app.world.as_ref().map_or(0, |w| w.scene.interiors.len());
            println!("ok  {} doors that are objects of their own and {rooms} interiors of the game around the place", s.app.around.doors.len());
            if !s.app.around.doors.is_empty() {
                let near = |d: &crate::surroundings::DoorHere| (d.at[0] - place[0]).hypot(d.at[1] - place[1]);
                let n = (0..s.app.around.doors.len()).min_by(|a, b| near(&s.app.around.doors[*a]).total_cmp(&near(&s.app.around.doors[*b]))).unwrap_or(0);
                s.app.go_in(GoIn::Door(n));
                s.settle();
                let listed = &s.app.around.doors[n].record;
                let look = s.app.door.as_ref().ok_or("the nearest door was not measured")?;
                ensure((look.record.form, look.record.space) == (listed.form, listed.space), "a door measured again near the place gives another result")?;
                println!("    the nearest: {} · {}", crate::doors::form_label(look.record.form), crate::doors::space_label(look.record.space));
                s.save(out, "world-door.png")?;
            }
            if rooms > 0 {
                s.app.go_in(GoIn::Interior(0));
                s.app.door = None;
                s.settle();
                s.save(out, "world-interior.png")?;
            }
            real_rooms(s, out)?;
            real_joints(s, place, out)?;
            real_garage(s, out)
        },
    )
}

fn steps(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    s.settle();
    ensure(s.app.cur == Some(0), "the property of the test folder is not open")?;
    // In front of the door, a little to the side, looking north at the house.
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(1.5, -9.0, 1.2), 0.0);
    s.settle();
    s.save(out, "1-start.png")?;
    println!("ok  the editor draws");

    // A click on the wall without the tool measures nothing.
    let door = s.in_view([0.0, 0.0, 1.0])?;
    s.click_at(door);
    ensure(s.app.door.is_none(), "a door was measured without the tool")?;

    s.click("Inspect door")?;
    ensure(s.app.tool == Tool::Door, "\"Inspect door\" did not take the tool")?;
    let door = s.in_view([0.0, 0.0, 1.0])?;
    s.click_at(door);
    let look = s.app.door.as_ref().ok_or("the click on the door measured nothing")?;
    ensure(look.record.form == vodka_view3d::doorway::Form::SeparateLeaf, "the door is not seen as a leaf of its own")?;
    ensure(look.record.space == vodka_view3d::doorway::Space::Furnished, "the furnished room behind the door was not found")?;
    ensure(s.sees(crate::doors::form_label(look.record.form)), "the result is not on the screen")?;
    s.save(out, "2-door.png")?;
    println!("ok  \"Inspect door\" and a click measure the door");

    s.click("Add to this property")?;
    let added = s.app.store.as_ref().and_then(|st| st.premises[0].data.doors.first().cloned()).ok_or("the door was not added")?;
    ensure(added.survey(PLACE).is_some(), "the added door has no measurements")?;
    ensure(s.app.sel == Sel::Door(0) && s.app.tool == Tool::Select, "the added door is not selected")?;
    s.save(out, "3-added.png")?;
    println!("ok  \"Add to this property\" adds it with its measurements");

    // What was added survives the disk.
    let store = s.app.store.as_mut().ok_or("no folder is open")?;
    store.save_premises(0)?;
    let again = Store::load(&store.folder);
    ensure(again.premises.first().and_then(|d| d.data.doors.first()).is_some_and(|d| d.survey(PLACE).is_some()), "the measured door is not in the saved file")?;
    println!("ok  the measured door is saved and read back");

    s.click("Close")?;
    ensure(s.app.door.is_none(), "\"Close\" left the result open")?;

    // The view modes, by their own menu.
    let solid = s.pixels();
    s.click("View")?;
    s.click("X-ray")?;
    ensure(s.app.look.xray, "\"X-ray\" did not switch on")?;
    s.save(out, "4-xray.png")?;
    s.click("X-ray")?;
    s.click("Hide walls")?;
    ensure(s.app.look.hide_walls && !s.app.look.xray, "\"Hide walls\" did not switch on")?;
    // Close the menu: a click beside it, on the empty sky.
    let r = s.app.view3d.rect();
    s.click_at(Pos2::new(r.right() - 30.0, r.top() + 30.0));
    ensure(!s.sees("Back to normal"), "the menu did not close")?;
    ensure(s.changed_in_view(&solid) > 2000, "the hidden walls changed nothing in the view")?;
    s.save(out, "5-no-walls.png")?;
    println!("ok  the \"View\" menu changes the view");

    // Collision: first what stops people, then bullets too.
    s.app.look = Default::default();
    s.settle();
    let plain = s.pixels();
    s.click("View")?;
    s.click("on top")?;
    ensure(s.sees("stops people, lets bullets through") && !s.sees("stops bullets only"), "the legend does not say what is shown")?;
    let people = s.changed_in_view(&plain);
    s.click("everything")?;
    ensure(s.sees("stops bullets only"), "the legend does not follow the choice")?;
    let all = s.changed_in_view(&plain);
    ensure(people > 500 && all > people + 500, &format!("collision is not in the view: {people} and {all} pixels changed"))?;
    s.save(out, "5-collision.png")?;
    s.click("alone")?;
    s.click_at(Pos2::new(r.right() - 30.0, r.top() + 30.0));
    ensure(s.changed_in_view(&plain) > all, "the house is still there")?;
    s.app.look = Default::default();
    s.settle();
    ensure(s.changed_in_view(&plain) < 50, "collision stays in the view")?;
    println!("ok  collision is shown for people and for everything, over the house and alone");

    // A thing from the library goes on the shelf the view looks at, not on the
    // ground under the house.
    let before = s.app.view3d.camera;
    let eye = vodka_view3d::Vec3::new(2.0, 1.0, 1.9);
    s.app.view3d.camera.look_from(eye, 0.0);
    s.app.view3d.camera.pitch = -(0.9f32 / 3.5).atan().to_degrees();
    s.settle();
    s.click("Metal workbench")?;
    let at = s.app.cur.and_then(|c| s.app.store.as_ref()?.premises.get(c)?.data.props.last().map(|p| p.offset)).ok_or("nothing was added")?;
    ensure((at[0] - 2.0).abs() < 0.05 && (at[1] - 4.5).abs() < 0.05 && at[2].abs() < 0.02, &format!("it was put at {at:?}"))?;
    s.click("Undo")?;
    s.app.view3d.camera = before;
    s.settle();
    println!("ok  a thing added while looking at a shelf in the house stands on the shelf");

    // The workbench is drawn as its model: where that is, not where its origin is.
    ensure(s.sees("2.00 x 1.00 x 0.80 m"), "the library does not give the model's size")?;
    ensure(s.sees("model not found"), "the library does not say that the other models are not there")?;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, -12.0, 2.5), 0.0);
    s.app.view3d.camera.pitch = -12.0;
    let plain = {
        s.settle();
        s.pixels()
    };
    let mut prop = Prop::new("prop_am_workbench_metal_01a", "Bench", [0.0, -4.0, -1.0]);
    prop.heading = 180.0;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.push(prop);
    let i = doc.data.props.len() - 1;
    s.app.sel = Sel::None;
    s.settle();
    // Facing south, it stands north of its origin: y -3.6 to -2.6.
    let pink = |s: &Stage, p: [f32; 3]| -> Result<bool, String> {
        let at = s.in_view(p)?;
        let c = s.pixels()[(at.x as usize, at.y as usize)];
        Ok(c.r() > 90 && c.b() > 80 && c.g() < c.r() / 2)
    };
    ensure(pink(s, [0.9, -3.6, 0.4])? && pink(s, [-0.9, -3.6, 0.75])?, "the model is not where it should stand")?;
    ensure(!pink(s, [0.0, -4.9, 0.0])?, "the model stands where its origin is")?;
    ensure(s.changed_in_view(&plain) > 500, "the model is not in the view")?;
    s.save(out, "5-model.png")?;
    let front = s.in_view([0.5, -3.6, 0.4])?;
    s.click_at(front);
    ensure(s.app.sel == Sel::Prop(i), "a click on the model did not select the prop")?;
    s.settle();
    s.save(out, "5-model-selected.png")?;
    s.app.settings.plan_view = true;
    s.settle();
    s.save(out, "5-model-plan.png")?;
    s.app.settings.plan_view = false;
    println!("ok  a prop is drawn as its own model, at its size and place, and can be clicked");

    // Another one, in the air over it, goes down onto its top; the first one,
    // with nothing but the ground under it, onto that.
    let height = |s: &Stage, i: usize| {
        s.app.store.as_ref().and_then(|st| st.premises.first()?.data.props.get(i).map(|p| p.height_above_ground())).ok_or("the prop is gone")
    };
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props[i].offset[2] = 1.4;
    doc.data.props.push(Prop::new("prop_am_workbench_metal_01a", "Second", [0.0, -3.1, 3.0]));
    s.settle();
    s.click("Put down")?;
    ensure(height(s, i)?.abs() < 0.02, &format!("the first went down to {}", height(s, i)?))?;
    s.app.sel = Sel::Prop(i + 1);
    s.settle();
    s.click("Put down")?;
    ensure((height(s, i + 1)? - 0.8).abs() < 0.02, &format!("the second went down to {}", height(s, i + 1)?))?;
    let plain = s.pixels();
    s.app.look.collision = crate::collision::Show::Over;
    s.settle();
    ensure(s.changed_in_view(&plain) > 300, "the collision of the props is not shown")?;
    s.save(out, "5-stacked.png")?;
    s.app.look = Default::default();
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.truncate(i);
    s.app.sel = Sel::None;
    s.app.view3d.camera = before;
    s.settle();
    println!("ok  \"Put down\" lets a prop down on the ground, and on another prop");
    room(s, out)?;

    // What there is to go into, from the list.
    s.app.look = Default::default();
    let t = Instant::now();
    s.click("Doors and rooms")?;
    while !s.app.around.done {
        ensure(t.elapsed() < Duration::from_secs(20), "the doors were not found in 20 s")?;
        s.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    s.settle();
    ensure(s.sees("Interiors of the game: 1"), "the interior is not listed")?;
    ensure(s.sees("Doors that are objects of their own: 1"), "the door is not listed")?;
    s.save(out, "6-doors-and-rooms.png")?;
    s.click_start("Door 1, ")?;
    let found = s.app.door.as_ref().ok_or("choosing the door in the list measured nothing")?;
    ensure(found.record.space == vodka_view3d::doorway::Space::Furnished, "the door in the list does not lead into the room")?;
    ensure(s.app.view3d.camera.position.y < -2.0, "the camera is not in front of the door")?;
    s.click_start("Interior 1: ")?;
    ensure(s.app.interior == Some(0), "the interior was not chosen")?;
    let c = s.app.view3d.camera.position;
    ensure(c.x.abs() < 3.8 && c.y > 0.2 && c.y < 5.8 && c.z > 0.5 && c.z < 2.5, "the camera is not inside the room")?;
    let r = s.app.view3d.rect();
    s.click_at(Pos2::new(r.right() - 30.0, r.bottom() - 30.0));
    ensure(s.app.dialog.is_none(), "the view reaches under the panel beside it")?;
    s.save(out, "7-inside.png")?;
    println!("ok  \"Doors and rooms\" leads to the door and into the room");
    let like = picture_of_the_place(s, out, "7-picture.png")?;
    ensure(like < 12.0, &format!("the picture is not what the view shows: {like:.1}"))?;
    s.click("Undo")?;
    ensure(
        s.app.store.as_ref().and_then(|st| st.premises.first()).is_some_and(|d| d.data.picture.is_empty() && !d.data.extra.contains_key(snapshot::TAKEN)),
        "\"Undo\" left the picture in the file",
    )?;
    println!("ok  the property is photographed as the view shows it");
    coloured(s, out)?;
    studio_pictures(s, out)?;
    entrance(s, out)?;
    built_room(s, out)?;
    built_house(s, out)?;
    basic_house(s, out)?;
    round_room(s, out)?;
    several(s, out)?;
    brought_in(s, out)?;
    own_world(s, out)?;
    garage(s, out)?;
    // The mod's folder lasts for both.
    let _folder = packages(s, out)?;
    export(s, out)
}

/// An entrance that moves the player into the house, made by two clicks.
fn entrance(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let list = |s: &Stage| s.app.store.as_ref().and_then(|st| st.premises.first()).map(|d| d.data.transitions.clone()).unwrap_or_default();
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(1.5, -9.0, 2.2), 0.0);
    s.app.view3d.camera.pitch = -14.0;
    s.settle();
    s.click_start("Entrances (")?;
    s.rest();
    s.click("Add an entrance")?;
    let at = s.in_view([1.5, -4.0, 0.0])?;
    s.click_at(at);
    ensure(list(s).is_empty() && s.app.tool == Tool::Spot(None, entrances::Spot::Inside), "the first click did not ask for the inside")?;
    // The same spot again is refused, and the tool stays in hand.
    s.click_at(at);
    ensure(list(s).is_empty() && s.app.tool != Tool::Select, "an entrance into itself was made")?;
    // In the house, looking at its floor.
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, 0.8, 1.8), 0.0);
    s.app.view3d.camera.pitch = -40.0;
    s.settle();
    let at = s.in_view([0.0, 2.6, 0.1])?;
    s.click_at(at);
    let made = list(s);
    let t = made.first().ok_or("the second click made no entrance")?;
    ensure(dist2(t.entrance, [1.5, -4.0]) < 0.1 && t.entrance[2].abs() < 0.1, &format!("the way in is at {:?}", t.entrance))?;
    ensure(dist2(t.inside, [0.0, 2.6]) < 0.2 && (-0.05..0.3).contains(&t.inside[2]), &format!("the player arrives at {:?}", t.inside))?;
    ensure((t.entrance_heading, t.inside_heading, s.app.tool) == (180.0, 0.0, Tool::Select), "the player would look the wrong way")?;
    s.rest();
    s.save(out, "8-entrance-inside.png")?;
    s.click("everyone")?;
    ensure(list(s)[0].everyone, "\"everyone\" was not taken")?;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(5.0, -10.0, 3.5), 25.0);
    s.app.view3d.camera.pitch = -16.0;
    s.settle();
    s.save(out, "8-entrance.png")?;
    // It is in the file, and the steps back take it away again.
    let store = s.app.store.as_mut().ok_or("no folder is open")?;
    store.save_premises(0)?;
    let again = Store::load(&store.folder);
    ensure(again.premises.first().is_some_and(|d| d.data.transitions == list(s)), "the entrance is not in the saved file")?;
    s.click("Undo")?;
    ensure(!list(s)[0].everyone, "\"Undo\" did not take back who may go in")?;
    s.click("Undo")?;
    ensure(list(s).is_empty(), "\"Undo\" did not take the entrance away")?;
    s.click_start("Entrances (")?;
    println!("ok  an entrance is made by two clicks, saved and taken back");
    Ok(())
}

/// Opens a choice of pieces at `at` in "Build a room" and takes the one named.
fn choose(s: &mut Stage, label: &str, at: Option<Pos2>) -> Result<(), String> {
    s.click_at(at.ok_or("no piece can be chosen")?);
    s.rest();
    let left = s.app.view3d.rect().left();
    let at = s.texts.iter().find(|(t, r)| t == "Search" && r.left() > left).map(|(_, r)| r.center()).ok_or("the choice cannot be searched")?;
    s.click_at(at);
    s.frame(vec![egui::Event::Text(label[8..].into())]);
    s.rest();
    let window = s.app.view3d.rect().right();
    let at = s.texts.iter().find(|(t, r)| t == label && r.right() < window).map(|(_, r)| r.center()).ok_or("the piece is not in the choice")?;
    s.click_at(at);
    s.rest();
    Ok(())
}

/// A room of one's own size from made-up pieces, beside the house.
fn built_room(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let props = |s: &Stage| s.app.cur_props().to_vec();
    let piece = |model: &str, label: &str, size| LibProp { model: model.into(), label: label.into(), category: "other".into(), size, high: None, tried: false };
    let before = s.app.lib.user.clone();
    s.app.lib.user.extend([
        piece("made_up_wall", "Made-up wall", [1.0, 0.2]),
        piece("made_up_floor", "Made-up floor", [1.5, 1.5]),
        piece("made_up_door", "Made-up door", [0.95, 0.06]),
    ]);
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(-14.0, -14.0, 5.0), 0.0);
    s.app.view3d.camera.pitch = -35.0;
    s.settle();
    s.click("Build a room...")?;
    s.rest();
    ensure(s.sees("Choose a piece for the walls, the floor or the ceiling"), "the window does not say what is missing")?;
    ensure(s.app.site_lines().is_empty(), "a room without pieces is drawn")?;
    let empty = s.pixels();
    for label in ["Made-up wall", "Made-up floor"] {
        // The first choice that is still open.
        let at = s.texts.iter().find(|(t, _)| t == "none").map(|(_, r)| r.center());
        choose(s, label, at)?;
    }
    ensure(s.changed_in_view(&empty) > 1000, "what would be built is not drawn")?;
    s.save(out, "8-build.png")?;

    // A door into the doorway, and the doorway to another wall, on the plan.
    let at = s.texts.iter().rev().find(|(t, _)| t == "none").map(|(_, r)| r.center());
    choose(s, "Made-up door", at)?;
    let (place, heading) = (s.app.site_at().ok_or("the room is nowhere")?, s.app.site.heading);
    s.app.settings.plan_view = true;
    s.app.view.scale = 34.0;
    // Right of the window.
    s.app.view.center = [place[0] - 6.0, place[1] + 3.0];
    s.settle();
    let (view, middle) = (s.app.view, s.app.canvas.center());
    let on = |x: f64, y: f64| {
        let [x, y] = geom::rotate([x, y], heading);
        let [x, y] = view.to_screen([place[0] + x, place[1] + y], [middle.x as f64, middle.y as f64]);
        Pos2::new(x as f32, y as f32)
    };
    s.save(out, "8-plan-before.png")?;
    s.drag(on(0.2, 0.0), on(2.3, 3.1));
    s.settle();
    let d = s.app.site.doorways();
    ensure(d.len() == 1 && d[0].wall == 1 && (d[0].at - 0.6).abs() < 0.06, &format!("the doorway went to {d:?}"))?;
    ensure(props(s).is_empty() && s.app.site_at() == Some(place), "moving the doorway changed something else")?;
    s.save(out, "8-plan.png")?;
    // The room itself, taken by its middle.
    s.drag(on(0.0, 1.0), on(-1.0, 2.0));
    s.settle();
    let now = s.app.site_at().ok_or("the room is nowhere")?;
    ensure(
        (now[0] - place[0] + 1.0).abs() < 0.06 && (now[1] - place[1] - 1.0).abs() < 0.06 && s.app.site.doorways()[0].wall == 1,
        &format!("the room went from {place:?} to {now:?}"),
    )?;
    s.drag(on(-1.0, 2.0), on(0.0, 1.0));
    s.settle();
    s.app.settings.plan_view = false;
    s.settle();
    ensure(props(s).is_empty(), "something was built before it was asked for")?;
    s.click_start("Build it: ")?;
    let made = props(s);
    let walls = made.iter().filter(|p| p.label == "Wall").count();
    let doors: Vec<usize> = (0..made.len()).filter(|i| made[*i].label == "Door").collect();
    ensure(
        walls > 40 && made.len() - walls == 13 && doors.len() == 1,
        &format!("{walls} walls, {} doors and {} others were built", doors.len(), made.len() - walls),
    )?;
    ensure(made.iter().all(|p| p.swing.is_some() == (p.label == "Door")), "the door has no hinge, or a wall has one")?;
    ensure(s.app.chosen().len() == made.len() && !s.app.site.open, "what was built is not chosen")?;
    s.save(out, "8-built.png")?;

    // The door alone: its hinge to the other end, and it opens from farther away.
    s.app.sel = Sel::Prop(doors[0]);
    s.rest();
    s.save(out, "8-door.png")?;
    ensure(s.sees("Opens like a door") && s.sees("Away from the player"), "the door has no properties")?;
    let was = made[doors[0]].swing.clone();
    let now = |s: &Stage| props(s)[doors[0]].swing.clone();
    s.click("other end").or_else(|_| s.click("one end"))?;
    if now(s) == was {
        s.click("one end")?;
    }
    let (Some(a), Some(b)) = (&was, now(s)) else { return Err("the door lost its hinge".into()) };
    ensure(a.hinge == b.edge && a.edge == b.hinge && a.angle == -b.angle, "the hinge did not go to the other end")?;
    let plain = s.pixels();
    s.click("Opens like a door")?;
    s.settle();
    ensure(now(s).is_none() && s.changed_in_view(&plain) > 30, "the door is still drawn as one")?;
    for _ in 0..2 {
        s.click("Undo")?;
    }
    ensure(now(s) == was, "\"Undo\" did not bring the door back")?;
    s.click("Undo")?;
    ensure(props(s).is_empty(), "\"Undo\" did not take the room away in one step")?;
    s.app.lib.user = before;
    s.settle();
    println!("ok  a room of one's own size is drawn, its doorway moved on the plan, built with a door that turns, and taken back");
    Ok(())
}

/// Two storeys of a shape drawn on the plan, with windows and stairs.
fn built_house(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let props = |s: &Stage| s.app.cur_props().to_vec();
    let piece = |model: &str, label: &str, size| LibProp { model: model.into(), label: label.into(), category: "other".into(), size, high: None, tried: false };
    let before = s.app.lib.user.clone();
    s.app.lib.user.extend([
        piece("made_up_wall", "Made-up wall", [1.0, 0.2]),
        piece("made_up_floor", "Made-up floor", [1.0, 1.0]),
        piece("made_up_steps", "Made-up steps", [0.9, 0.4]),
        piece("made_up_glass", "Made-up glass", [1.2, 0.06]),
    ]);
    s.app.site = Default::default();
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(-14.0, -14.0, 5.0), 0.0);
    s.app.view3d.camera.pitch = -35.0;
    s.settle();
    s.click("Build a room...")?;
    s.rest();
    // The choices that are still open, from the top: walls, floor, ceiling...
    let none = |s: &Stage, n: usize| s.nth("none", n);
    for label in ["Made-up wall", "Made-up floor"] {
        let at = none(s, 0);
        choose(s, label, at)?;
    }
    // As high as the storey, and a floor of 10 cm. The models are not there to be measured.
    s.write_at(s.nth("0.80 m", 0).or_else(|| s.nth("0.80", 0)), "2.8")?;
    s.write_at(s.nth("0.80 m", 0).or_else(|| s.nth("0.80", 0)), "0.1")?;
    s.click("Own shape")?;
    ensure(s.sees("4 walls, 20.0 m²"), "the shape did not start from the rectangle")?;

    let (place, heading) = (s.app.site_at().ok_or("the house is nowhere")?, s.app.site.heading);
    s.app.settings.plan_view = true;
    s.app.view.scale = 34.0;
    s.app.view.center = [place[0] - 6.0, place[1] + 3.0];
    s.settle();
    let (view, middle) = (s.app.view, s.app.canvas.center());
    let on = |x: f64, y: f64| {
        let [x, y] = geom::rotate([x, y], heading);
        let [x, y] = view.to_screen([place[0] + x, place[1] + y], [middle.x as f64, middle.y as f64]);
        Pos2::new(x as f32, y as f32)
    };
    // A double click makes a bay of 1 m at the back, dragging makes it 1.5 m,
    // and the wall on the right goes 1 m out.
    s.double_click_at(on(0.0, 5.0));
    ensure(s.app.site.corners().len() == 8, &format!("a double click made {:?}", s.app.site.corners()))?;
    s.drag(on(0.0, 6.0), on(0.1, 6.5));
    s.drag(on(2.0, 1.0), on(3.0, 1.2));
    let o = s.app.site.corners();
    let far = |axis: usize| o.iter().map(|p| p[axis]).fold(f64::MIN, f64::max);
    ensure((far(0) - 3.0).abs() < 0.06 && (far(1) - 6.5).abs() < 0.06, &format!("dragging the walls made {o:?}"))?;
    ensure(s.app.site_at() == Some(place), "a wall was dragged and the room went with it")?;
    s.click("Add a window")?;
    s.rest();
    s.save(out, "8-house-window.png")?;
    ensure(s.app.site.doorways().len() == 2, "no window was added")?;
    ensure(s.sees("over the floor") && s.sees("0.90"), "the window does not say how high it begins")?;

    // Two storeys need stairs, and those a piece for the steps.
    s.write_at(s.nth("storeys", 0).or_else(|| s.nth("storeys 1", 0)), "2")?;
    ensure(s.sees("Choose a piece for the steps"), "two storeys do not ask for stairs")?;
    let at = none(s, 1);
    choose(s, "Made-up steps", at)?;
    // The choice for windows is the last in the list, which scrolls.
    let over = s.nth("Walls", 0).ok_or("the list of pieces is gone")?;
    s.wheel(over, -5000.0);
    let open = s.texts.iter().filter(|(t, _)| t == "none").count();
    let at = none(s, open.saturating_sub(1));
    choose(s, "Made-up glass", at)?;
    ensure(s.nth("Put it here", 0).is_some(), "the buttons under the list are not on the screen")?;
    let was = s.app.site.stairs_at();
    ensure((was[0] + 1.5).abs() < 1e-6, &format!("the stairs do not stand at the wall but at {was:?}"))?;
    s.drag(on(was[0], was[1] + 1.0), on(was[0] + 0.2, was[1] + 1.2));
    let now = s.app.site.stairs_at();
    ensure((now[0] - was[0]).abs() < 1e-6 && (now[1] - was[1] - 0.2).abs() < 0.06, &format!("the stairs went from {was:?} to {now:?}"))?;
    // With a landing it is wider and goes to the wall by itself; and back.
    let plain = s.pixels();
    s.click("Landing")?;
    ensure(s.changed_in_view(&plain) > 300 && !s.sees("do not fit"), "a landing changed nothing, or has no room")?;
    s.save(out, "8-house-landing.png")?;
    s.click("Landing")?;
    s.save(out, "8-house-plan.png")?;
    s.app.settings.plan_view = false;
    // Seen from the front on the right, beside the window.
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new((place[0] + 3.0) as f32, (place[1] - 13.0) as f32, 8.0), 25.0);
    s.app.view3d.camera.pitch = -22.0;
    s.settle();
    s.save(out, "8-house.png")?;
    s.click_start("Build it: ")?;
    let made = props(s);
    let of = |label: &str| made.iter().filter(|p| p.label == label).collect::<Vec<_>>();
    ensure(of("Step").len() == 14 && of("Window").len() == 2, &format!("{} steps and {} windows were built", of("Step").len(), of("Window").len()))?;
    let heights = |label: &str| {
        let mut z: Vec<f64> = of(label).iter().map(|p| geom::snap(p.offset[2], 0.01)).collect();
        z.sort_by(f64::total_cmp);
        z.dedup();
        z
    };
    let (floors, windows) = (heights("Floor"), heights("Window"));
    ensure(floors.len() == 2 && (floors[1] - floors[0] - 2.8).abs() < 0.011, &format!("the floors are at {floors:?}"))?;
    ensure(windows.len() == 2 && (windows[1] - windows[0] - 2.8).abs() < 0.011, &format!("the windows are at {windows:?}"))?;
    let wall = of("Wall")[0].model.clone();
    let shape = scene3d::prop_shape(&s.app.lib, &s.app.models, &wall);
    ensure((shape.size[2] - 2.8).abs() < 1e-3, &format!("a wall of 2.8 m is drawn {} m high", shape.size[2]))?;
    s.save(out, "8-house-built.png")?;
    s.click("Undo")?;
    ensure(props(s).is_empty(), "\"Undo\" did not take the house away in one step")?;
    s.app.lib.user = before;
    s.app.site = Default::default();
    s.settle();
    println!("ok  a house of two storeys is drawn on the plan, with a bay, windows and stairs, built and taken back");
    Ok(())
}

/// Slanted and round walls, with the pieces the program makes.
fn round_room(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    s.app.site = Default::default();
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(-14.0, -14.0, 5.0), 0.0);
    s.app.view3d.camera.pitch = -35.0;
    s.settle();
    s.click("Build a room...")?;
    s.rest();
    s.click("Make plain pieces")?;
    s.rest();
    models_are_ready(s, 20)?;
    s.click("Own shape")?;
    let (place, heading) = (s.app.site_at().ok_or("the room is nowhere")?, s.app.site.heading);
    s.app.settings.plan_view = true;
    s.app.view.scale = 34.0;
    s.app.view.center = [place[0] - 6.0, place[1] + 3.0];
    s.settle();
    let (view, middle) = (s.app.view, s.app.canvas.center());
    let on = |x: f64, y: f64| {
        let [x, y] = geom::rotate([x, y], heading);
        let [x, y] = view.to_screen([place[0] + x, place[1] + y], [middle.x as f64, middle.y as f64]);
        Pos2::new(x as f32, y as f32)
    };
    let is = |s: &Stage, c: usize, p: [f64; 2]| geom::dist2(s.app.site.corners()[c], p) < 0.06;
    // The corner at the back on the right goes out and is cut, the one on the
    // left is made round: the buttons are for the corner touched last.
    s.drag(on(2.0, 5.0), on(2.0, 6.0));
    ensure(s.app.site.corners().len() == 4 && is(s, 2, [2.0, 6.0]), &format!("dragging a corner made {:?}", s.app.site.corners()))?;
    ensure(s.app.site_at() == Some(place), "a corner was dragged and the room went with it")?;
    s.click("Cut the corner")?;
    ensure(s.app.site.corners().len() == 5 && is(s, 2, [2.0, 5.0]), &format!("cutting it made {:?}", s.app.site.corners()))?;
    s.drag(on(-2.0, 5.0), on(-2.0, 5.5));
    s.click("Round the corner")?;
    let round = s.app.site.corners();
    ensure(round.len() > 6 && s.sees(&format!("{} walls", round.len())), &format!("rounding it made {round:?}"))?;
    s.save(out, "8-round-plan.png")?;
    // A new corner goes out, and in line again it is gone.
    s.write_at(s.nth("wall", 0).or_else(|| s.nth("wall 4", 0)), "2")?;
    s.click("New corner")?;
    ensure(is(s, 2, [2.0, 2.5]), &format!("the new corner is not in the middle of wall 2: {:?}", s.app.site.corners()))?;
    s.drag(on(2.0, 2.5), on(2.8, 2.5));
    ensure(is(s, 2, [2.8, 2.5]), "the new corner does not go out")?;
    s.drag(on(2.8, 2.5), on(2.05, 2.5));
    ensure(s.app.site.corners() == round, &format!("the corner is still there: {:?}", s.app.site.corners()))?;
    s.app.settings.plan_view = false;
    s.settle();
    s.click_start("Build it: ")?;
    models_are_ready(s, 20)?;
    let made = s.app.cur_props().to_vec();
    let slanted = made.iter().filter(|p| p.label == "Wall" && (geom::snap(p.heading - heading, 0.01).rem_euclid(90.0) - 45.0).abs() < 44.9).count();
    ensure(slanted >= 12, &format!("only {slanted} of {} pieces are slanted", made.len()))?;
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(place[0] as f32 + 6.0, place[1] as f32 - 4.0, 8.5), 45.0);
    s.app.view3d.camera.pitch = -38.0;
    s.settle();
    s.click("Labels")?;
    s.save(out, "8-round-built.png")?;
    s.click("Labels")?;
    s.click("Undo")?;
    ensure(s.app.cur_props().is_empty(), "\"Undo\" did not take the room away")?;
    for name in s.app.own_model_names() {
        s.app.bring.shelf.delete(&name)?;
    }
    s.app.own_models_changed();
    s.app.site = Default::default();
    s.settle();
    println!("ok  a room gets a slanted and a round wall on the plan, and a corner that is dragged back into line is gone");
    Ok(())
}

/// With nothing in the library: the program makes the pieces itself.
fn basic_house(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    s.app.site = Default::default();
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(-14.0, -14.0, 5.0), 0.0);
    s.app.view3d.camera.pitch = -35.0;
    s.settle();
    s.click("Build a room...")?;
    s.rest();
    s.click("Make plain pieces")?;
    s.rest();
    models_are_ready(s, 20)?;
    ensure(s.sees("Plain wall") && s.sees("Plain floor") && s.app.bring.shelf.all.len() == 5, "the pieces were not made and chosen")?;
    ensure(!s.sees("Make plain pieces"), "they are offered again")?;
    s.click("Add a window")?;
    s.rest();
    let at = s.app.site_at().ok_or("the room is nowhere")?;
    ensure(!s.sees("Open over") && !s.sees("stay open"), "the pieces do not fit together")?;
    s.save(out, "8-basic.png")?;
    s.click_start("Build it: ")?;
    models_are_ready(s, 20)?;
    let made = s.app.cur_props().to_vec();
    let count = |label: &str| made.iter().filter(|p| p.label == label).count();
    ensure((count("Door"), count("Window"), count("Floor")) == (1, 1, 20), &format!("{} objects were built", made.len()))?;
    // Any model that was brought in may be a piece, and is drawn as itself.
    ensure(made.iter().all(|p| s.app.models.get(&p.model).is_some()), "a piece is not drawn as its model")?;
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(at[0] as f32 + 6.0, at[1] as f32 - 6.0, 6.5), 38.0);
    s.app.view3d.camera.pitch = -30.0;
    s.settle();
    s.click("Labels")?;
    s.save(out, "8-basic-built.png")?;
    s.click("Labels")?;
    s.click("Undo")?;
    ensure(s.app.cur_props().is_empty(), "\"Undo\" did not take the room away")?;
    for name in s.app.own_model_names() {
        s.app.bring.shelf.delete(&name)?;
    }
    s.app.own_models_changed();
    s.app.site = Default::default();
    s.settle();
    println!("ok  with an empty library the plain pieces are made, a room is built from them and taken back");
    Ok(())
}

fn dist2(a: [f64; 3], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Several props at once, with the handles, the clipboard, the list and the
/// plan; and what is left of it when the program ends without saving.
fn several(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let props = |s: &Stage| s.app.store.as_ref().and_then(|st| st.premises.first()).map(|d| d.data.props.clone()).unwrap_or_default();
    let xs = |s: &Stage| props(s).iter().map(|p| geom::snap(p.offset[0], 0.01)).collect::<Vec<_>>();
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props = [("One", -2.0), ("Two", 0.0), ("Three", 2.0)].map(|(n, x)| Prop::new("prop_check", n, [x, -4.0, -1.0])).to_vec();
    doc.commit();
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, -11.0, 3.0), 0.0);
    s.app.view3d.camera.pitch = -18.0;
    s.settle();

    let at = s.in_view([-2.0, -4.0, 0.6])?;
    s.click_at(at);
    s.held = Modifiers::COMMAND;
    let at = s.in_view([2.0, -4.0, 0.6])?;
    s.click_at(at);
    s.held = Modifiers::NONE;
    ensure(s.app.chosen() == [0, 2] && s.sees("2 props chosen"), "Ctrl and a click did not add a prop")?;
    s.save(out, "8-several.png")?;

    // The red arrow, 3 m to the east. One step back undoes it for both.
    let (a, b) = (s.in_view([0.4, -4.0, 0.0])?, s.in_view([3.4, -4.0, 0.0])?);
    s.drag(a, b);
    ensure(xs(s) == [1.0, 0.0, 5.0], &format!("the arrow moved them to {:?}", xs(s)))?;
    ensure(props(s).iter().all(|p| p.offset[1] == -4.0 && p.offset[2] == -1.0), "the arrow moved them off its axis")?;
    ensure(s.app.chosen() == [0, 2], "moving them let go of them")?;
    s.click("Undo")?;
    ensure(xs(s) == [-2.0, 0.0, 2.0], "\"Undo\" did not take the move back in one step")?;
    s.click("+90")?;
    ensure(xs(s) == [0.0, 0.0, 0.0], "they do not turn as one piece")?;
    s.click("Undo")?;
    println!("ok  several props are chosen, moved by a handle and turned together");

    let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::COMMAND };
    s.held = Modifiers::COMMAND;
    let from = s.app.view3d.camera.position;
    s.frame(vec![key(Key::A, true)]);
    s.frame(Vec::new());
    s.frame(vec![key(Key::A, false)]);
    ensure(s.app.view3d.camera.position == from, "Ctrl+A moved the camera")?;
    s.held = Modifiers::NONE;
    ensure(s.app.chosen().len() == 3, "Ctrl+A did not choose all")?;
    s.frame(vec![egui::Event::Cut]);
    s.settle();
    ensure(props(s).is_empty(), "Ctrl+X left props behind")?;
    let text = s.clipboard.clone();
    s.frame(vec![egui::Event::Paste(text)]);
    s.settle();
    let back = props(s);
    ensure(back.len() == 3 && back[2].label == "Three", "Ctrl+V did not bring them back")?;
    ensure((back[2].offset[0] - back[0].offset[0] - 4.0).abs() < 0.01, "Ctrl+V did not keep their places to each other")?;
    s.click("Undo")?;
    s.click("Undo")?;
    ensure(xs(s) == [-2.0, 0.0, 2.0], "two steps back do not lead before the cut")?;
    println!("ok  props go through the clipboard");

    // The list: one that is hidden is not there for the mouse.
    s.app.sel = Sel::None;
    s.settle();
    ensure(s.sees("Contents (3)"), "the list of contents is not there")?;
    // Its label is in the view as well.
    let left = s.app.view3d.rect().left();
    let row = s.texts.iter().find(|(t, r)| t == "Two" && r.right() < left).map(|(_, r)| r.center()).ok_or("\"Two\" is not in the list")?;
    s.click_at(row);
    ensure(s.app.sel == Sel::Prop(1), "the list does not choose")?;
    let full = s.pixels();
    s.click("Hide chosen")?;
    s.app.sel = Sel::None;
    s.settle();
    ensure(s.changed_in_view(&full) > 500, "the hidden prop is still drawn")?;
    let at = s.in_view([0.0, -4.0, 0.6])?;
    s.click_at(at);
    ensure(s.app.sel == Sel::None, "a hidden prop was clicked")?;
    s.save(out, "9-contents.png")?;
    s.click("Show all")?;
    println!("ok  the list of contents finds, hides and shows");

    s.app.settings.plan_view = true;
    s.app.request_fit();
    s.settle();
    // The word stands beside the place's own point.
    let origin = s.texts.iter().find(|(t, _)| t == "position").map(|(_, r)| r.left_top() - Vec2::new(9.0, 9.0)).ok_or("the plan is not shown")?;
    let scale = s.app.view.scale as f32;
    let on = |x: f32, y: f32| origin + Vec2::new(x, -y) * scale;
    s.drag(on(-3.2, -5.2), on(0.9, -2.8));
    ensure(s.app.chosen() == [0, 1], &format!("the frame in the plan chose {:?}", s.app.chosen()))?;
    s.save(out, "10-plan.png")?;
    s.app.settings.plan_view = false;
    s.settle();
    println!("ok  a frame in the plan chooses what is in it");

    // The program is gone before anything was saved.
    let folder = s.app.store.as_ref().map(|st| st.folder.clone()).ok_or("no folder is open")?;
    s.app.safety_tick(Instant::now() + crate::recovery::EVERY);
    s.app.open_folder(folder, false);
    s.settle();
    ensure(props(s).is_empty() && s.sees("Unsaved work was found"), "the unsaved work is not offered")?;
    s.save(out, "11-recovery.png")?;
    s.click("Restore it")?;
    ensure(xs(s) == [-2.0, 0.0, 2.0] && s.sees("unsaved"), "the unsaved work did not come back")?;
    println!("ok  unsaved work survives a crash");
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.clear();
    s.app.sel = Sel::None;
    s.settle();
    Ok(())
}

/// "Take" in the property's form. Returns how far the picture is from the
/// middle of the view, in steps of brightness, on average over its parts.
fn picture_of_the_place(s: &mut Stage, out: Option<&Path>, name: &str) -> Result<f64, String> {
    let before = s.pixels();
    s.click("Take")?;
    s.settle();
    let (p, dir) = s.app.store.as_ref().and_then(|st| Some((st.premises.first()?.data.clone(), st.premises_dir()))).ok_or("no property is open")?;
    ensure(snapshot::is_taken(&p), "the property does not know its picture was taken here")?;
    let img = image::open(dir.join(&p.picture)).map_err(|e| format!("the picture \"{}\": {e}", p.picture))?.to_rgb8();
    ensure(img.dimensions() == (snapshot::SIDE, snapshot::SIDE), "the picture has the wrong size")?;
    if let Some(dir) = out {
        img.save(dir.join(name)).map_err(|e| e.to_string())?;
    }
    // By parts: labels and outlines are in the view alone.
    const PARTS: usize = 8;
    let frame = snapshot::frame(s.app.view3d.rect(), 1.0);
    let mean = |at: &dyn Fn(f32, f32) -> [u8; 3], i: usize, j: usize| {
        let n = 24;
        let mut sum = [0.0; 3];
        for (a, b) in (0..n).flat_map(|a| (0..n).map(move |b| (a, b))) {
            let c = at((i as f32 + (a as f32 + 0.5) / n as f32) / PARTS as f32, (j as f32 + (b as f32 + 0.5) / n as f32) / PARTS as f32);
            (0..3).for_each(|k| sum[k] += c[k] as f64);
        }
        sum.map(|v| v / (n * n) as f64)
    };
    let view = |x: f32, y: f32| {
        let p = frame.lerp_inside(Vec2::new(x, y));
        let c = before.pixels()[p.y as usize * SIZE[0] as usize + p.x as usize];
        [c.r(), c.g(), c.b()]
    };
    let taken = |x: f32, y: f32| img.get_pixel((x * 512.0) as u32, (y * 512.0) as u32).0;
    let off: f64 = (0..PARTS * PARTS)
        .map(|n| {
            let (a, b) = (mean(&view, n % PARTS, n / PARTS), mean(&taken, n % PARTS, n / PARTS));
            (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f64>() / 3.0
        })
        .sum();
    Ok(off / (PARTS * PARTS) as f64)
}

/// A wall gets a colour by a click, keeps it when all is drawn anew, and loses it.
fn coloured(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    s.frame(vec![egui::Event::PointerGone]);
    s.settle();
    let before = s.pixels();
    s.click("View")?;
    s.rest();
    s.click("Colour a surface...")?;
    s.rest();
    ensure(s.sees("Click a surface in the view."), "the window for colours is not there")?;
    // The wall to the right of the middle, beside the window.
    let r = s.app.view3d.rect();
    let at = r.lerp_inside(Vec2::new(0.85, 0.5));
    let color = |s: &Stage| s.pixels().pixels()[at.y as usize * SIZE[0] as usize + at.x as usize];
    s.click_at(at);
    s.rest();
    s.app.paint.color = [40, 90, 220];
    s.click("Colour it")?;
    s.frame(vec![egui::Event::PointerGone]);
    s.settle();
    let c = color(s);
    ensure(c.b() > c.r() + 60, &format!("the wall is not blue: {c:?}"))?;
    s.save(out, "21-coloured.png")?;
    let kept = crate::surfaces::Colours::load();
    ensure(kept.len() == 1 && kept.unreadable.is_none(), "the colour is not kept")?;
    s.click("As it was")?;
    s.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    s.frame(vec![egui::Event::PointerGone]);
    s.rest();
    ensure(s.app.tool == Tool::Select, "Esc does not put the tool away")?;
    ensure(s.changed_in_view(&before) < 2_000, "the wall is not as it was")?;
    println!("ok  a surface is given a colour by a click, and its own back");
    Ok(())
}

/// The photo studio: the light in the view, one wide picture, a series from all
/// round, and the view as it was once the window is closed.
fn studio_pictures(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("mapmaster-studio-{}", std::process::id()));
    // Away from "Take", which shows its frame.
    s.frame(vec![egui::Event::PointerGone]);
    s.settle();
    let before = s.pixels();
    s.click("Studio...")?;
    s.rest();
    s.app.studio.folder = Some(dir.clone());
    s.click("Evening")?;
    s.rest();
    ensure(s.changed_in_view(&before) > 50_000, "the evening does not show in the view")?;
    s.save(out, "15-studio.png")?;
    ensure(s.app.view3d.shadow_error().is_none(), "there are no shadows on this computer")?;
    let shaded = s.pixels();
    s.click("Shadows")?;
    s.frame(vec![egui::Event::PointerGone]);
    s.rest();
    ensure(s.changed_in_view(&shaded) > 20_000, "the shadows are not seen in the view")?;
    s.click("Shadows")?;
    s.frame(vec![egui::Event::PointerGone]);
    s.rest();
    let take = |s: &mut Stage, button: &str, n: usize| -> Result<Vec<PathBuf>, String> {
        s.click(button)?;
        let start = Instant::now();
        while s.app.studio.is_busy() || start.elapsed().as_millis() < 200 {
            ensure(start.elapsed().as_secs() < 60, "the pictures are never done")?;
            std::thread::sleep(std::time::Duration::from_millis(20));
            s.settle();
        }
        let mut all: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
        all.sort();
        ensure(all.len() == n, &format!("{} pictures instead of {n}", all.len()))?;
        Ok(all)
    };
    let one = take(s, "Take picture", 1)?;
    let img = image::open(&one[0]).map_err(|e| e.to_string())?.to_rgb8();
    ensure(img.dimensions() == (1920, 1080), "the picture has the wrong size")?;
    let sky = img.get_pixel(960, 4).0;
    if let Some(d) = out {
        img.save(d.join("16-studio-picture.png")).map_err(|e| e.to_string())?;
    }
    ensure(s.app.studio.way == studio::Round::Here, "in a room the series does not turn on the spot")?;
    let all = take(s, "All round", 9)?;
    let side =
        all.iter().filter(|p| !one.contains(p)).map(|p| image::open(p).map(|i| i.to_rgb8())).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    ensure((1..side.len()).all(|k| side[k] != side[k - 1]), "two pictures of the series are the same")?;
    if let Some(d) = out {
        let mut sheet = image::RgbImage::new(4 * 480, 2 * 270);
        for (k, i) in side.iter().enumerate() {
            let small = image::imageops::thumbnail(i, 480, 270);
            image::imageops::replace(&mut sheet, &small, (k as i64 % 4) * 480, (k as i64 / 4) * 270);
        }
        sheet.save(d.join("17-studio-round.png")).map_err(|e| e.to_string())?;
    }
    for p in &all {
        std::fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    std::fs::remove_dir(&dir).map_err(|e| e.to_string())?;

    // At night a lamp lights the room around it.
    ensure(s.sees("Lamps (0)"), "the studio does not count the lamps")?;
    let c = s.app.view3d.camera;
    let at = c.position + vodka_view3d::Vec3::new(c.forward().x, c.forward().y, 0.0).normalized() * 2.5;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    let lamp = Prop::new("prop_am_light_floor_lamp_01a", "Lamp", [f64::from(at.x), f64::from(at.y), -1.0]);
    doc.data.props.push(lamp);
    s.click("Night")?;
    s.frame(vec![egui::Event::PointerGone]);
    s.rest();
    let bright = |i: &egui::ColorImage| i.pixels().iter().map(|p| u64::from(p.r()) + u64::from(p.g())).sum::<u64>();
    let night = s.pixels();
    s.click("Lamps (1)")?;
    s.frame(vec![egui::Event::PointerGone]);
    s.rest();
    let lit = s.pixels();
    ensure(s.changed_in_view(&night) > 50_000 && bright(&lit) > bright(&night) + 1_000_000, "the lamp does not light the room")?;
    s.save(out, "17-studio-lamp.png")?;
    s.click("Lamps (1)")?;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.pop();
    s.app.studio.open = false;
    s.frame(vec![egui::Event::PointerGone]);
    s.rest();
    ensure(s.changed_in_view(&before) < 2_000, "the view keeps the light of the studio")?;
    println!("ok  the studio takes pictures of any size, light and side, and a lamp lights a room at night (the sky is {sky:?})");
    Ok(())
}

/// A made-up room as the reader gives it.
fn make_room(dir: &Path) -> std::io::Result<()> {
    let (room, plates) = crate::rooms::made_up(ROOM);
    let mut scene = crate::propmodels::plate_scene(&plates, [60, 200, 90, 255], None);
    scene.extend(crate::propmodels::plate_solids(&plates));
    std::fs::write(dir.join(format!("{}.mmscene", room.name())), scene)?;
    std::fs::write(dir.join(crate::rooms::LIST_FILE), crate::rooms::list_file(&[room]))
}

const ROOM: u64 = 0x0000_4d4d_726f_6f6d;

/// Wait until the place's models and the list of rooms are there.
fn models_are_ready(s: &mut Stage, seconds: u64) -> Result<(), String> {
    let t = Instant::now();
    s.settle();
    while s.app.models.busy() || s.app.rooms.of.busy() {
        ensure(t.elapsed() < Duration::from_secs(seconds), "the models did not come in time")?;
        s.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
    if let Some(e) = s.app.models.error().or(s.app.rooms.of.error.as_deref()).or(s.app.rooms.of.sheet_error.as_deref()) {
        return Err(e.to_owned());
    }
    s.settle();
    Ok(())
}

/// A room from the library on open ground: added, checked, gone into, furnished.
fn room(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let before = s.app.view3d.camera;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(25.0, -38.0, 12.0), 0.0);
    s.app.view3d.camera.pitch = -45.0;
    s.settle();
    s.click("rooms")?;
    models_are_ready(s, 20)?;
    ensure(s.sees("1 room"), "the room is not offered")?;
    s.save(out, "5-rooms.png")?;
    s.click("24 m²")?;
    models_are_ready(s, 20)?;
    let props = |s: &Stage| s.app.store.as_ref().and_then(|st| st.premises.first()).map(|d| d.data.props.clone()).ok_or("no property is open");
    let put = props(s)?.pop().ok_or("the room was not added")?;
    // Its floor's middle is where the middle of the view meets the ground, and
    // as far over it as a floor has to be.
    ensure(
        put.model == format!("0x{ROOM:016x}")
            && (put.offset[0] - 23.0).abs() < 0.11
            && (put.offset[1] + 29.0).abs() < 0.11
            && (put.height_above_ground() - crate::rooms::AIR as f64).abs() < 0.02,
        &format!("it was put at {:?}", put.offset),
    )?;
    ensure(s.sees("Nothing of the world is in it") && s.sees("1.2 m wide, 3 cm over the ground"), "it is not said how the room stands")?;
    s.save(out, "5-room.png")?;
    s.click("Look inside")?;
    s.settle();
    let c = s.app.view3d.camera.position;
    ensure((c.x - 25.0).abs() < 0.2 && c.y > -29.0 && c.y < -28.0 && (c.z - 1.6).abs() < 0.05, &format!("the camera is at {c:?}"))?;
    s.app.view3d.camera.pitch = -35.0;
    s.settle();
    s.save(out, "5-room-inside.png")?;
    s.click("all")?;
    s.click("Metal workbench")?;
    models_are_ready(s, 20)?;
    let bench = props(s)?.pop().ok_or("the workbench was not added")?;
    ensure(
        (bench.offset[0] - 25.0).abs() < 0.2
            && bench.offset[1] > -28.0
            && bench.offset[1] < -23.0
            && (bench.height_above_ground() - crate::rooms::AIR as f64).abs() < 0.02,
        &format!("the workbench is not on the room's floor: {:?}", bench.offset),
    )?;

    // Moved into the house, it says so.
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    let i = doc.data.props.len() - 2;
    doc.data.props[i].offset = [-1.0, -5.0, -1.0];
    s.app.sel = Sel::Prop(i);
    s.settle();
    ensure(s.sees("The world reaches into it"), "a room with a wall of the house in it is not pointed out")?;
    // The panel shows the buttons once scrolled to; what they do is asked here.
    let (room, _) = s.app.room_fit().ok_or("the room is not known")?;
    s.app.clear_the_room(i, &room);
    s.settle();
    ensure(!s.sees("The world reaches into it"), "no clear spot was found for the room")?;
    println!("ok  a room of the library is put on the ground, checked against the world, gone into and furnished");

    // Another one, joined to it: doorway to doorway, and then no way in is left.
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.truncate(i + 1);
    doc.data.props.push(Prop::new(&room.name(), "Second", [60.0, -60.0, -0.97]));
    s.app.sel = Sel::Prop(i + 1);
    s.settle();
    let offers = s.app.joints(i + 1).offers;
    let of = |what: fn(&roombook::To) -> bool| offers.iter().find(|o| what(&o.to)).cloned();
    let first = of(|t| matches!(t, roombook::To::Room(_))).ok_or("the first room is not offered to join to")?;
    s.app.join_room(i + 1, &room, &first);
    s.settle();
    let p = props(s)?;
    let ways = [&p[i], &p[i + 1]].map(|p| room.ways(scene3d::prop_origin(p.offset), p.heading as f32)[0]);
    ensure(ways[0].meets(&ways[1]) && (ways[0].at - ways[1].at).length() < 0.03, &format!("the doorways are at {:?} and {:?}", ways[0].at, ways[1].at))?;
    ensure(s.sees("Joined to") && s.sees("None: neither this room"), "two rooms without a way in are not pointed out")?;
    s.save(out, "5-rooms-joined.png")?;
    // Behind the door of the house: the doorway at the door, the room beyond.
    let behind = of(|t| matches!(t, roombook::To::Door(_))).ok_or("the door is not offered to join to")?;
    s.app.join_room(i + 1, &room, &behind);
    s.settle();
    let p = props(s)?;
    let (way, door) = (
        room.ways(scene3d::prop_origin(p[i + 1].offset), p[i + 1].heading as f32)[0],
        s.app.store.as_ref().and_then(|st| st.premises.first()?.data.doors.first()).map(|d| d.offset).ok_or("the door is gone")?,
    );
    let (x, y) = (way.at.x - door[0] as f32, way.at.y - door[1] as f32);
    ensure(
        x.abs() < 0.05 && (0.0..=crate::rooms::BEHIND + 0.05).contains(&y) && way.out.y < -0.99 && way.at.z.abs() < 0.3,
        &format!("the doorway is at {way:?}, the door at {door:?}"),
    )?;
    ensure(
        s.sees("which the mod cannot open yet") && s.sees("Through the door, once something can open it"),
        "it is not said that the room is behind the door",
    )?;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.truncate(i);
    s.app.sel = Sel::None;
    s.app.view3d.camera = before;
    s.settle();
    println!("ok  a room is joined to another one, and put behind the door of a building");
    Ok(())
}

/// A made-up package of one property.
fn package(id: &str, version: &str, name: &str, property: &str, change: impl FnOnce(&mut crate::package::v2::Manifest)) -> Vec<u8> {
    use crate::package::v2;
    let caps = crate::capability::Table::built_in();
    let mut m = v2::Manifest {
        id: id.into(),
        name: name.into(),
        version: version.into(),
        creator: "UI check".into(),
        description: "Made up for a test.".into(),
        runtime: caps.runtime.clone(),
        game_builds: caps.builds.iter().map(|b| b.id.clone()).collect(),
        ..Default::default()
    };
    change(&mut m);
    let data = serde_json::json!({"properties": [{"format": 1, "id": property, "name": name, "price": 100}]}).to_string().into_bytes();
    v2::build(m, &[v2::Entry { path: "commerce/properties.json".into(), data }])
}

/// "Packages": the mod is found by itself, and a package goes in, off, on, up,
/// back, out and back again.
fn packages(s: &mut Stage, out: Option<&Path>) -> Result<tempfile::TempDir, String> {
    let err = |e: std::io::Error| e.to_string();
    let dir = tempfile::tempdir().map_err(err)?;
    let layer = dir.path().join("drive").join("A layer");
    let folder = layer.join("mods").join("VodkaShop");
    let there = folder.join("packages");
    std::fs::create_dir_all(&there).map_err(err)?;
    let put = |p: &Path, b: &[u8]| std::fs::write(p, b).map_err(err);
    put(&layer.join("vodka.exe"), b"not a program")?;
    put(&folder.join("shop.json"), b"{}")?;
    put(&there.join("b-conflict.mmgta"), &package("b.conflict", "1.0.0", "Harbour store", "prop.yard", |_| ()))?;
    put(&there.join("c-build.mmgta"), &package("c.build", "2.0.0", "Loft of another build", "prop.loft", |m| m.game_builds = vec!["0123456789abcdef".into()]))?;
    put(
        &there.join("d-missing.mmgta"),
        &package("d.missing", "1.0.0", "Extension", "prop.ext", |m| m.dependencies = vec![("not.there".into(), "1.2".into())]),
    )?;
    put(&there.join("e-damaged.vodka"), b"PK\x03\x04 and nothing more")?;
    let (one, two) = (dir.path().join("yard-1.mmgta"), dir.path().join("yard-2.mmgta"));
    put(&one, &package("a.yard", "1.0.0", "Workshop yard", "prop.yard", |_| ()))?;
    put(&two, &package("a.yard", "1.1.0", "Workshop yard", "prop.yard", |_| ()))?;

    std::env::set_var(crate::places::SEARCH_ENV, dir.path().join("drive"));
    s.click("Packages")?;
    let t = Instant::now();
    while s.app.packages.busy() {
        ensure(t.elapsed() < Duration::from_secs(20), "the mod was not found in 20 s")?;
        s.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    s.settle();
    for seen in ["Harbour store", "Wrong game build", "Package missing", "Damaged"] {
        ensure(s.sees(seen), &format!("\"{seen}\" is not on the screen"))?;
    }
    s.save(out, "11-packages.png")?;
    println!("ok  the folder of the mod is found and its packages are shown with their states");

    // A file is looked at before anything happens.
    s.app.packages.look_at(&one);
    s.settle();
    ensure(s.sees("the mod will take it") && s.sees("b.conflict would no longer be taken"), "the package is not shown before it is put in")?;
    ensure(!there.join("a.yard.mmgta").exists(), "it was put in without being asked")?;
    s.save(out, "12-package-offer.png")?;
    s.click("Install")?;
    ensure(there.join("a.yard.mmgta").is_file() && s.sees("a.yard 1.0.0 is in"), "the package is not in")?;
    ensure(s.sees("ID conflict"), "the conflict of the property ids is not shown")?;
    s.click("Switch off")?;
    ensure(there.join("disabled").join("a.yard.mmgta").is_file() && !there.join("a.yard.mmgta").exists(), "it is not switched off")?;
    ensure(!s.sees("ID conflict"), "a package that is off still takes an id")?;
    s.click("Switch on")?;
    s.app.packages.look_at(&two);
    s.settle();
    s.click("Update")?;
    ensure(s.sees("updated from 1.0.0 to 1.1.0"), "it was not updated")?;
    s.save(out, "13-package-updated.png")?;
    s.click("Roll back to 1.0.0")?;
    ensure(std::fs::read(there.join("a.yard.mmgta")).map_err(err)? == std::fs::read(&one).map_err(err)?, "the old version is not back")?;
    s.click("Remove")?;
    ensure(there.join("a.yard.mmgta").exists(), "it was removed without a question")?;
    s.click("Yes, take it out")?;
    ensure(!there.join("a.yard.mmgta").exists() && s.sees("Removed"), "it is not out")?;
    s.save(out, "14-package-removed.png")?;
    s.click("Put back")?;
    ensure(there.join("a.yard.mmgta").is_file(), "it is not back")?;
    s.app.packages.look_at(&there.join("e-damaged.vodka"));
    s.settle();
    ensure(s.sees("Not put in"), "a damaged package is not refused")?;
    s.click("Back to the editor")?;
    ensure(!s.app.packages.open && s.sees("Premises ("), "the editor is not back")?;
    println!("ok  a package is put in, switched off and on, updated, rolled back, removed and put back");
    Ok(dir)
}

/// A package made in the Studio goes into the mod's folder, and then its next
/// version as a change.
fn export(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    s.click_start("Premises (")?;
    s.click("Export\u{2026}")?;
    s.rest();
    s.app.export.need = ("a.yard".into(), "1.0".into());
    s.settle();
    s.click("Needs it")?;
    ensure(s.sees("a.yard, 1.0 or newer"), "what the package needs is not shown")?;
    s.save(out, "18-export.png")?;
    let first = dir.path().join("first.mmgta");
    s.app.export_to(&first);
    s.rest();
    ensure(first.is_file() && s.sees("1.0.0 is written: 1 property"), &format!("no package: {:?}", s.app.status))?;
    s.click_start("Look at it in")?;
    s.rest();
    s.save(out, "20-export-offer.png")?;
    ensure(s.app.packages.open && s.sees("the mod will take it"), "the package is not offered to the mod")?;
    s.click("Install")?;
    s.click("Back to the editor")?;

    s.click("Export\u{2026}")?;
    s.rest();
    ensure(
        s.sees("1.0.0 went out last") && s.app.export.draft.meta.version == "1.0.1" && s.sees("a.yard, 1.0 or newer"),
        "the next version does not go on from the last",
    )?;
    s.click_start("Only these, as a change")?;
    let second = dir.path().join("second.mmgta");
    s.app.export_to(&second);
    s.rest();
    ensure(second.is_file(), &format!("no second package: {:?}", s.app.status))?;
    s.save(out, "19-export-next.png")?;
    s.click_start("Look at it in")?;
    s.rest();
    s.save(out, "20-export-offer.png")?;
    s.click("Update")?;
    ensure(s.sees("updated from 1.0.0 to 1.0.1"), "the change was not put in")?;
    s.click("Back to the editor")?;
    println!("ok  a package made here needs another, goes into the mod's folder and is followed by its next version");
    Ok(())
}

/// Two made-up vehicles as the reader gives them: a van by name, 2 x 5 x 2 m
/// with its origin off the middle, and a boat.
fn make_vehicles(dir: &Path) -> std::io::Result<()> {
    let boxes = [
        (crate::vehicles::model_key(VAN), 1, [-1.0, -2.0, -0.4], [1.0, 3.0, 1.6], [230, 20, 200, 255]),
        (BOAT, 0, [-1.5, -5.0, -1.0], [1.5, 5.0, 1.0], [20, 60, 230, 255]),
    ];
    for (key, _, lo, hi, color) in boxes {
        let scene = if key == BOAT {
            crate::propmodels::box_scene(lo, hi, color, None)
        } else {
            // With a block for each of its wheels, reaching out at the sides.
            let wheel = |x: f32, y: f32| ([x - 0.1, y - 0.4, -0.4], [x + 0.1, y + 0.4, 0.4], [30, 30, 30, 255], 35);
            crate::propmodels::boxes_scene(&[
                ([-0.8, lo[1], -0.2], [0.8, hi[1], hi[2]], color, 0),
                wheel(-0.9, -1.0),
                wheel(0.9, -1.0),
                wheel(-0.9, 2.0),
                wheel(0.9, 2.0),
            ])
        };
        std::fs::write(dir.join(format!("0x{key:016x}.mmscene")), &scene)?;
        if key != BOAT {
            std::fs::write(dir.join(format!("{VAN}.mmscene")), &scene)?;
        }
    }
    let list = crate::vehicles::list_file(&["Boats", "Vans"], &boxes.map(|(key, kind, lo, hi, _)| (key, kind, lo, hi)));
    std::fs::write(dir.join(crate::vehicles::LIST_FILE), list)
}

const VAN: &str = "made_up_van";
const BOAT: u64 = 0x0123_4567_89ab_cdef;

/// Wait until the vehicles screen has all it asked for.
fn garage_is_ready(s: &mut Stage, seconds: u64) -> Result<(), String> {
    let t = Instant::now();
    s.settle();
    while s.app.showroom.garage.busy() {
        ensure(t.elapsed() < Duration::from_secs(seconds), "the vehicles did not come in time")?;
        s.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
    let g = &s.app.showroom.garage;
    if let Some(e) = g.of.error.as_deref().or(g.of.sheet_error.as_deref()).or(g.models.error()) {
        return Err(e.to_owned());
    }
    s.settle();
    for _ in 0..2000 {
        if s.app.showroom.view.waiting() == 0 {
            break;
        }
        s.frame(Vec::new());
    }
    Ok(())
}

/// Boxes of one colour each as a file somebody could have made.
fn open_model(boxes: &[(&'static str, [f32; 3], [f32; 3], [f32; 3])]) -> String {
    let blocks: Vec<crate::basics::Block> = boxes.iter().map(|(name, lo, hi, c)| (*name, *lo, *hi, [c[0], c[1], c[2], 1.0])).collect();
    crate::basics::gltf(&blocks, "The check of the interface, CC0")
}

/// Brings a file into the project through the window that asks about it.
fn bring(s: &mut Stage, file: &Path, what: bringin::What, out: Option<(&Path, &str)>) -> Result<(), String> {
    let ready = |s: &mut Stage| -> Result<(), String> {
        let t = Instant::now();
        s.settle();
        while s.app.bringing() {
            ensure(t.elapsed() < Duration::from_secs(20), "the file was not read in time")?;
            s.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(5));
        }
        s.settle();
        Ok(())
    };
    let ctx = s.ctx.clone();
    s.app.bring_in(Some(file.to_owned()), what, &ctx);
    ready(s)?;
    let told = if what == bringin::What::World { "The game does not have this world" } else { "The game does not have this model" };
    ensure(s.sees(told), "nothing says that the game does not have it")?;
    ensure(s.sees("CC0"), "the licence in the file is not shown")?;
    if let Some((dir, name)) = out {
        s.save(Some(dir), name)?;
    }
    s.click("Import")?;
    ready(s)?;
    ensure(!s.sees(told), "the window stays open")
}

/// A model in the open format is brought in, shown in the library and put into
/// the place in its own colours.
fn brought_in(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = dir.path().join("Old Sofa.gltf");
    // Blue below, yellow above.
    let sofa = open_model(&[("cloth", [-1.0, -0.5, 0.0], [1.0, 0.5, 1.0], [0.0, 0.05, 0.9]), ("wood", [-1.0, -0.5, 1.0], [1.0, 0.5, 2.0], [0.9, 0.7, 0.0])]);
    std::fs::write(&file, sofa).map_err(|e| e.to_string())?;
    bring(s, &file, bringin::What::Model, out.map(|o| (o, "20-import.png")))?;
    ensure(s.app.lib_cat == Some(bringin::YOURS) && s.sees("old_sofa"), "the model is not in the library")?;
    let before = s.app.store.as_ref().map_or(0, |st| st.premises[0].data.props.len());
    // High above the house, where nothing hides it.
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, -9.0, 41.0), 0.0);
    s.app.add_prop_at("old_sofa", [0.0, 0.0, 39.0]);
    models_are_ready(s, 20)?;
    let place = &s.app.store.as_ref().ok_or("no folder is open")?.premises[0].data;
    ensure(place.props.len() == before + 1 && place.props[before].model == "old_sofa", "it was not added to the place")?;
    let size = s.app.models.shape("old_sofa").ok_or("its size is not known")?.size;
    ensure(size.iter().zip([2.0, 1.0, 2.0]).all(|(a, b)| (a - b).abs() < 1e-3), &format!("it is {size:?} large"))?;
    s.app.sel = Sel::None;
    s.settle();
    let at = |s: &Stage, z: f32| -> Result<Color32, String> {
        let p = s.in_view([0.0, -0.5, z])?;
        Ok(s.pixels()[(p.x as usize, p.y as usize)])
    };
    let (low, high) = (at(s, 40.5)?, at(s, 41.5)?);
    ensure(low.b() > 90 && low.r() < 60 && high.r() > 90 && high.b() < 60, &format!("it is not in its own colours: {low:?} {high:?}"))?;
    s.save(out, "21-own-model.png")?;
    let told = s.app.premises_issues(0);
    ensure(told.iter().any(|i| i.text.contains("is your own: the game does not have it")), "the checks do not say that the game lacks it")?;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.truncate(before);
    s.app.delete_own_model("old_sofa");
    s.app.lib_cat = None;
    s.settle();
    ensure(s.app.models.get("old_sofa").is_none(), "what was deleted is still there")?;
    println!("ok  a glTF model is brought in with its licence, offered in the library, put into the place in its colours and deleted");
    Ok(())
}

/// A town in the open format is cut into parts; what is near the camera is there
/// in full and to stand on, the rest simplified, and that moves with the camera.
fn own_world(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = dir.path().join("Little Town.gltf");
    let mut boxes = Vec::new();
    for k in 0..400 {
        let (x, y) = ((k % 20) as f32 * 60.0 - 570.0, (k / 20) as f32 * 60.0 - 570.0);
        // The place is free, and every house has its own yard and a step too small to be seen from afar.
        if x.hypot(y) > 50.0 {
            boxes.push(("brick", [x - 6.0, y - 6.0, 0.0], [x + 6.0, y + 6.0, 7.0 + (k % 7) as f32 * 2.0], [0.75, 0.1, 0.05]));
            boxes.push(("stone", [x - 0.6, y - 7.0, 0.0], [x + 0.6, y - 6.0, 0.3], [0.05, 0.1, 0.8]));
        }
        boxes.push(("grass", [x - 30.0, y - 30.0, -0.5], [x + 30.0, y + 30.0, 0.0], [0.1, 0.35, 0.08]));
    }
    std::fs::write(&file, open_model(&boxes)).map_err(|e| e.to_string())?;
    let house = s.app.world.take();
    bring(s, &file, bringin::What::World, out.map(|o| (o, "24-import-world.png")))?;
    let mut longest = 0.0f64;
    let mut ready = |s: &mut Stage| -> Result<(), String> {
        let t = Instant::now();
        s.settle();
        while s.app.worlds.stream.as_ref().is_some_and(|w| w.busy()) || s.app.around.busy() {
            ensure(t.elapsed() < Duration::from_secs(60), "the parts of the world did not come in time")?;
            let f = Instant::now();
            s.frame(Vec::new());
            longest = longest.max(f.elapsed().as_secs_f64());
            std::thread::sleep(Duration::from_millis(2));
        }
        s.settle();
        Ok(())
    };
    ready(s)?;
    let state = |s: &Stage| s.app.worlds.stream.as_ref().map(|w| w.state.clone()).ok_or("no world of one's own is shown");
    let first = state(s)?;
    ensure(first.error.is_none() && first.near > 0 && first.far > 0 && first.near + first.far == first.all, &format!("{first:?}"))?;
    ensure(s.sees(&format!("World: little_town, {} of {} parts in full", first.near, first.all)), "the editor does not say what is loaded")?;
    s.save(out, "25-own-world.png")?;

    // From the street: a house stands where it was put, and one can stand on it.
    let place = PLACE;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(30.0, 10.0, 3.0), 0.0);
    ready(s)?;
    let wall = s.in_view([30.0, 84.0, 4.0])?;
    let c = s.pixels()[(wall.x as usize, wall.y as usize)];
    ensure(i32::from(c.r()) > 60 + i32::from(c.g().max(c.b())), &format!("the house is not there in its colour: {c:?}"))?;
    let down = |x: f32, y: f32| vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(x, y, 80.0), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
    let stands = |s: &Stage, x: f32, y: f32| s.app.world.as_ref().and_then(|w| w.collision.cast(&down(x, y), place)).map(|m| m.0.z);
    ensure(stands(s, 30.0, 90.0).is_some_and(|z| z > 6.0) && stands(s, 0.0, 0.0).is_some_and(|z| (z - 0.5).abs() < 0.01), "one cannot stand on it")?;
    ensure(stands(s, 0.0, 560.0).is_none(), "what is far away is loaded in full")?;

    // Half a kilometre on, other parts are in full, and these no more.
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, 540.0, 30.0), 180.0);
    ready(s)?;
    let then = state(s)?;
    ensure(stands(s, 0.0, 560.0).is_some() && then.near < then.all, "the world does not follow the camera")?;
    s.save(out, "26-own-world-far.png")?;
    let name = "little_town";
    s.app.show_world(None, &s.ctx.clone());
    s.settle();
    ensure(s.app.world.is_none() && !s.sees("parts in full"), "the game's world does not come back")?;
    s.app.worlds.atlas.delete(name)?;
    s.app.world = house;
    (s.app.world_placed, s.app.around) = (None, Default::default());
    s.settle();
    println!(
        "ok  a town of {} parts is brought in and follows the camera: {} and then {} in full, the longest frame {:.0} ms",
        first.all,
        first.near,
        then.near,
        longest * 1e3
    );
    Ok(())
}

/// The vehicles screen: looking at one of the game's, taking it, a picture of it.
fn garage(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    s.click_start("Vehicles (")?;
    garage_is_ready(s, 20)?;
    s.save(out, "8-list.png")?;
    ensure(s.sees("The game's vehicles") && s.sees("10.0 m") && s.sees("5.0 m"), "the two vehicles are not offered")?;
    // What colour is in the middle of the view, over the ground.
    let middle = |s: &Stage| {
        let r = s.app.showroom.view.rect();
        s.pixels()[(r.center().x as usize, r.center().y as usize)]
    };
    s.click("10.0 m")?;
    garage_is_ready(s, 20)?;
    let c = middle(s);
    ensure(c.b() > 100 && c.r() < 90, &format!("the boat is not in the view: {c:?}"))?;
    ensure(s.sees("10.00 x 3.00 x 2.00 m") && s.sees("0x0123456789abcdef"), "the boat's size or number is missing")?;
    s.click("Use this vehicle")?;
    let file = |s: &Stage| s.app.store.as_ref().and_then(|st| st.vehicles.first()).map(|d| d.data.clone()).ok_or("there is no vehicle file");
    let v = file(s)?;
    ensure(v.model == "0x0123456789abcdef" && v.category == "boats", &format!("the file says {} and {}", v.model, v.category))?;
    ensure(!s.sees("Use this vehicle"), "what is in the file is still offered")?;

    // A name in the file finds its vehicle in the list.
    let doc = s.app.store.as_mut().and_then(|st| st.vehicles.first_mut()).ok_or("there is no vehicle file")?;
    doc.data.model = VAN.into();
    garage_is_ready(s, 20)?;
    let c = middle(s);
    ensure(c.r() > 90 && c.g() > 90 && c.b() > 90, &format!("the van is not in the view, or not white: {c:?}"))?;
    ensure(s.sees("5.00 x 2.00 x 2.00 m") && !s.sees("Not a vehicle of the game"), "the van was not recognised by its name")?;
    ensure(s.sees("The game's choice"), "the paint is not offered")?;
    let doc = s.app.store.as_mut().and_then(|st| st.vehicles.first_mut()).ok_or("there is no vehicle file")?;
    doc.data.paint = Some([230, 20, 200]);
    s.settle();
    let c = middle(s);
    ensure(c.r() > 90 && c.g() < 80 && s.sees("#e614c8"), &format!("the van is not painted: {c:?}"))?;
    s.save(out, "8-vehicles.png")?;
    s.click("Take picture")?;
    let (v, dir) = (file(s)?, s.app.store.as_ref().map(|st| st.vehicles_dir()).unwrap_or_default());
    let img = image::open(dir.join(&v.picture)).map_err(|e| format!("the picture \"{}\": {e}", v.picture))?.to_rgb8();
    ensure(img.dimensions() == (512, 512), "the picture has the wrong size")?;
    let pink = img.pixels().filter(|p| p[0] > 90 && p[1] < 80 && p[2] > 70).count();
    ensure(pink > 512 * 512 / 8, &format!("the van fills {pink} pixels of its picture"))?;
    s.click("Undo")?;
    ensure(file(s)?.picture.is_empty(), "\"Undo\" left the picture in the file")?;
    tuning(s, out)?;

    let doc = s.app.store.as_mut().and_then(|st| st.vehicles.first_mut()).ok_or("there is no vehicle file")?;
    doc.data.model = "no_such_car".into();
    garage_is_ready(s, 20)?;
    ensure(s.sees("Not a vehicle of the game"), "a wrong name is not pointed out")?;
    println!("ok  a vehicle of the game is looked at, taken into the file, found by its name and photographed in its paint");
    Ok(())
}

/// A look is chosen for the van, kept as a tuning and put on again.
fn tuning(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    use crate::look::{Finish, Shelf, Slot};
    let van = |s: &Stage| s.app.store.as_ref().and_then(|st| st.vehicles.first()).map(|d| d.data.clone()).ok_or("there is no vehicle file");
    let plain = s.app.showroom.view.rect();
    let plain = s.pixels().region(&plain, Some(1.0));
    let choose = |s: &mut Stage, what: &str| -> Result<(), String> {
        s.click(what)?;
        garage_is_ready(s, 20)
    };
    // The form is longer than the window.
    s.scroll_to("Save this look as a tuning")?;
    choose(s, "As it is")?;
    choose(s, "Metallic")?;
    ensure(van(s)?.look.finish == Some(Finish::Metallic), "the finish is not in the file")?;
    // The wheels, the spoiler and the rack are models the project brought in.
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let gold = [0.8, 0.5, 0.05];
    for (name, lo, hi) in
        [("gold_wheel", [0.0, -0.5, 0.0], [0.4, 0.5, 1.0]), ("gold_lip", [-0.8, -0.1, 0.0], [0.8, 0.1, 0.3]), ("gold_rack", [-0.6, -0.8, 0.0], [0.6, 0.8, 0.2])]
    {
        let file = dir.path().join(format!("{name}.gltf"));
        std::fs::write(&file, open_model(&[("gold", lo, hi, gold)])).map_err(|e| e.to_string())?;
        bring(s, &file, bringin::What::Model, None)?;
    }
    // The n-th of the fields for a model gets this one.
    let model = |s: &mut Stage, n: usize, name: &str| -> Result<(), String> {
        s.scroll_to("Save this look as a tuning")?;
        let mut fields: Vec<Rect> = s.texts.iter().filter(|(t, _)| t == "Choose").map(|(_, r)| *r).collect();
        fields.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
        let at = fields.get(n).ok_or_else(|| format!("there are {} models to choose, not {}", fields.len(), n + 1))?.center();
        s.click_at(at);
        s.click(name)?;
        garage_is_ready(s, 20)?;
        models_are_ready(s, 20)
    };
    model(s, 0, "gold_wheel")?;
    choose(s, "Add a part")?;
    choose(s, "Spoiler")?;
    ensure(s.sees("until then it is not saved"), "nothing says that the part has no model yet")?;
    ensure(van(s)?.look.to_json().get("parts").is_none(), "a part without a model would be saved")?;
    model(s, 1, "gold_lip")?;
    choose(s, "Add a part")?;
    choose(s, "Roof")?;
    model(s, 2, "gold_rack")?;
    let v = van(s)?;
    let at = |slot| v.look.parts.iter().find(|p| p.slot == slot).map(|p| (p.model.clone(), p.offset)).ok_or("a part is missing");
    let ((lip, behind), (rack, above)) = (at(Slot::Spoiler)?, at(Slot::Roof)?);
    ensure(lip == "gold_lip" && behind[1] < -1.5 && (behind[2] - 1.6).abs() < 0.01, &format!("the spoiler is at {behind:?}"))?;
    ensure(rack == "gold_rack" && above[1].abs() < 1.0 && (above[2] - 1.6).abs() < 0.01, &format!("the rack is at {above:?}"))?;
    let rect = s.app.showroom.view.rect();
    let dressed = s.pixels().region(&rect, Some(1.0));
    let changed = plain.pixels().iter().zip(dressed.pixels()).filter(|(a, b)| a != b).count();
    ensure(changed > 3000, &format!("the look changed {changed} pixels of the view"))?;
    s.save(out, "18-look.png")?;

    s.scroll_to("Save this look as a tuning")?;
    s.click("Save this look as a tuning")?;
    ensure(s.sees("paint, part.roof, part.spoiler, wheels"), "the window does not say what the tuning changes")?;
    let t = s.app.showroom.tunings.open.as_mut().ok_or("no tuning is being written")?;
    ensure(t.fits == [VAN], "a tuning with parts is not kept for its vehicle")?;
    (t.name, t.for_sale, t.price) = ("Street".into(), true, 1500);
    s.settle();
    ensure(s.sees("today it cannot"), "a tuning for sale does not say that the mod cannot sell it yet")?;
    s.save(out, "19-tuning.png")?;
    s.click("Create tuning")?;
    let folder = s.app.store.as_ref().map(|st| st.folder.clone()).ok_or("no folder")?;
    let kept = Shelf::load(&folder);
    ensure(kept.broken.is_empty() && kept.all.len() == 1 && kept.all[0].1.look == v.look, "the tuning is not on the disk")?;

    // Off again, and on by the tuning.
    let doc = s.app.store.as_mut().and_then(|st| st.vehicles.first_mut()).ok_or("there is no vehicle file")?;
    (doc.data.look, doc.data.paint) = Default::default();
    s.settle();
    s.scroll_to("Save this look as a tuning")?;
    s.click("Put on")?;
    ensure(van(s)?.look == v.look && van(s)?.paint == v.paint, "the tuning was not put on")?;
    s.scroll_to("Save this look as a tuning")?;
    s.click("Edit")?;
    s.click("Delete…")?;
    s.click("Delete for good")?;
    ensure(Shelf::load(&folder).all.is_empty() && !s.sees("Delete for good"), "the tuning was not deleted")?;
    println!("ok  a vehicle gets a finish, wheels and parts of its own models, and its look is kept, put on again and deleted as a tuning");

    // A whole vehicle of the open format: its body is found by the name of the material.
    let file = dir.path().join("My Pickup.gltf");
    let mut boxes =
        vec![("Car Paint", [-0.8, -2.0, 0.3], [0.8, 2.0, 1.5], [0.02, 0.5, 0.03]), ("Window glass", [-0.7, 0.2, 1.5], [0.7, 1.2, 1.9], [0.1, 0.1, 0.12])];
    boxes.extend([(-0.9, -1.2), (0.9, -1.2), (-0.9, 1.2), (0.9, 1.2)].map(|(x, y)| ("Tyre", [x - 0.1, y - 0.35, 0.0], [x + 0.1, y + 0.35, 0.7], [0.02; 3])));
    std::fs::write(&file, open_model(&boxes)).map_err(|e| e.to_string())?;
    bring(s, &file, bringin::What::Vehicle, out.map(|o| (o, "22-import-vehicle.png")))?;
    garage_is_ready(s, 20)?;
    ensure(s.sees("my_pickup") && s.sees("Yours") && s.sees("4.00 x 2.00 x 1.90 m"), "the vehicle is not shown")?;
    let middle = |s: &Stage| {
        let r = s.app.showroom.view.rect();
        s.pixels()[(r.center().x as usize, r.center().y as usize)]
    };
    let c = middle(s);
    ensure(c.g() > c.r() + 40, &format!("it is not in its own green: {c:?}"))?;
    let was = van(s)?;
    s.click("Use this vehicle")?;
    let doc = s.app.store.as_mut().and_then(|st| st.vehicles.first_mut()).ok_or("there is no vehicle file")?;
    (doc.data.paint, doc.data.look) = (Some([230, 20, 200]), Default::default());
    garage_is_ready(s, 20)?;
    let c = middle(s);
    ensure(c.r() > 90 && c.g() < 80, &format!("it was not painted: {c:?}"))?;
    let wheels = s.app.showroom.garage.models.get("my_pickup").map(|m| crate::dress::wheels_of(&m.placed([0.0; 3], 0.0).collect::<Vec<_>>(), &m.pieces));
    ensure(wheels.is_some_and(|w| w.len() == 4), "its four wheels were not found")?;
    s.save(out, "23-own-vehicle.png")?;
    let doc = s.app.store.as_mut().and_then(|st| st.vehicles.first_mut()).ok_or("there is no vehicle file")?;
    doc.data = was;
    s.settle();
    println!("ok  a glTF vehicle is brought in, shown in its own colours, painted, and its wheels are found");
    Ok(())
}

/// The rooms of the installed game: all listed and pictured; those with a way in
/// put before the place, where each must be whole when looked at from inside.
fn real_rooms(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let t = Instant::now();
    s.click("rooms")?;
    models_are_ready(s, 300)?;
    let all = s.app.rooms.of.list.as_ref().ok_or("there is no list of rooms")?.all.clone();
    println!(
        "ok  {} rooms of the game found and pictured in {:.1} s, {} with a way in",
        all.len(),
        t.elapsed().as_secs_f64(),
        all.iter().filter(|r| r.doorway().is_some()).count()
    );
    ensure(all.len() > 20, "the list is too short")?;
    s.save(out, "rooms.png")?;
    // High over everything, where nothing of the world is near.
    let mut whole = 0;
    for r in &all {
        let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
        let mut p = Prop::new(&r.name(), "", [0.0, 0.0, 400.0]);
        p.heading = 30.0;
        doc.data.props = vec![p];
        s.app.sel = Sel::Prop(0);
        models_are_ready(s, 60)?;
        let (_, fit) = s.app.room_fit().ok_or(format!("{} is not known as a room", r.name()))?;
        let f = fit.ok_or(format!("{} has no collision", r.name()))?;
        let way = matches!(f.way, crate::rooms::Way::Out { .. });
        if way != r.doorway().is_some() {
            println!("    {}: {f:?} {:?}", r.name(), r.openings);
        }
        ensure(f.blocked == 0 && f.looked > 60, &format!("{}: {f:?}", r.name()))?;
        whole += (way == r.doorway().is_some()) as usize;
    }
    println!("ok  every one is closed around its middle; the doorways of {whole} of {} are as listed", all.len());
    // One like a bedroom, on the ground before the place.
    let bed = all
        .iter()
        .filter(|r| r.doorway().is_some_and(|o| o.width < 1.5))
        .min_by(|a, b| (a.area - 15.0).abs().total_cmp(&(b.area - 15.0).abs()))
        .ok_or("no room with a doorway")?;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.clear();
    s.app.sel = Sel::None;
    s.app.view3d.camera.look_from(vodka_view3d::Vec3::new(0.0, -14.0, 9.0), 0.0);
    s.app.view3d.camera.pitch = -35.0;
    s.settle();
    s.app.add_in_view(&bed.name());
    models_are_ready(s, 60)?;
    let (_, fit) = s.app.room_fit().ok_or("the room is not selected")?;
    println!(
        "    {} of {:.1} m2 before the place: {}; way in: {}",
        bed.name(),
        bed.area,
        roombook::describe(fit, &Default::default())[0].1,
        roombook::describe(fit, &Default::default())[1].1
    );
    let t = Instant::now();
    s.app.clear_the_room(0, bed);
    let took = t.elapsed().as_secs_f64();
    s.settle();
    let at = s.app.store.as_ref().and_then(|st| st.premises.first()?.data.props.first()).map(|p| (p.offset, p.heading)).ok_or("the room is gone")?;
    let mut asked = [0.0; 2];
    let mut fit = None;
    s.app.fit_of = None;
    for t in &mut asked {
        let start = Instant::now();
        fit = s.app.room_fit().ok_or("the room is not selected")?.1;
        *t = start.elapsed().as_secs_f64() * 1000.0;
    }
    println!(
        "    a clear spot looked for in {took:.2} s: at {at:?}: {}; way in: {}",
        roombook::describe(fit, &Default::default())[0].1,
        roombook::describe(fit, &Default::default())[1].1
    );
    println!("    a room is checked in {:.2} ms, and in {:.3} ms while nothing moves", asked[0], asked[1]);
    ensure(asked[1] < 1.0, "a room is checked anew in every frame")?;
    ensure(fit.is_some_and(|f| f.is_clear()), "no clear spot was found")?;
    let eye = vodka_view3d::Vec3::new(at.0[0] as f32, at.0[1] as f32 - 11.0, at.0[2] as f32 + 7.0);
    s.app.view3d.camera.look_from(eye, 0.0);
    s.app.view3d.camera.pitch = -28.0;
    s.settle();
    s.save(out, "room-outside.png")?;
    let t = Instant::now();
    s.app.sel = Sel::None;
    s.settle();
    s.app.take_picture = Some(studio::Shoot::Listing);
    s.settle();
    let taken = s
        .app
        .store
        .as_ref()
        .and_then(|st| Some(st.premises_dir().join(&st.premises.first()?.data.picture)))
        .filter(|p| p.is_file())
        .ok_or("no picture was taken")?;
    if let Some(dir) = out {
        std::fs::copy(&taken, dir.join("room-picture.png")).map_err(|e| e.to_string())?;
    }
    println!("ok  the place is photographed for its listing in {:.2} s", t.elapsed().as_secs_f64());
    s.app.look_into_room(0, bed);
    for m in ["prop_am_sofa_01a_3s", "prop_am_table_coffee_01a"] {
        s.app.view3d.camera.pitch = -22.0;
        s.settle();
        s.app.add_in_view(m);
        s.app.view3d.camera.heading += 35.0;
    }
    s.app.sel = Sel::None;
    s.app.look_into_room(0, bed);
    s.app.view3d.camera.pitch = -15.0;
    models_are_ready(s, 60)?;
    s.save(out, "room-inside.png")?;
    let doc = s.app.store.as_mut().and_then(|st| st.premises.first_mut()).ok_or("no property is open")?;
    doc.data.props.clear();
    s.app.sel = Sel::None;
    s.click("all")
}

/// The vehicles of the installed game: all listed and pictured, some looked at.
fn real_garage(s: &mut Stage, out: Option<&Path>) -> Result<(), String> {
    let t = Instant::now();
    s.click_start("Vehicles (")?;
    garage_is_ready(s, 180)?;
    let list = s.app.showroom.garage.of.list.as_ref().ok_or("there is no list of vehicles")?;
    println!("ok  {} vehicles of {} kinds listed and pictured in {:.1} s", list.all.len(), list.kinds.len(), t.elapsed().as_secs_f64());
    ensure(list.all.len() > 100, "the list is too short")?;
    s.save(out, "vehicles.png")?;
    // One of every kind, in full detail.
    let one: Vec<(String, String, [f32; 3])> =
        (0..list.kinds.len()).filter_map(|k| list.all.iter().find(|v| v.kind == k).map(|v| (list.kinds[k].clone(), v.name(), v.size))).collect();
    let t = Instant::now();
    for (kind, name, size) in &one {
        s.app.showroom.look_at = Some(name.clone());
        garage_is_ready(s, 60)?;
        let shape = s.app.showroom.garage.models.shape(name).ok_or(format!("{kind}: {name} has no model"))?;
        // The game's own box may be larger: rotors turn, doors open.
        ensure(
            (0..3).all(|k| shape.size[k] > size[k] * 0.3 && shape.size[k] < size[k] * 3.0),
            &format!("{kind}: {name} measures {:?}, the game says {size:?}", shape.size),
        )?;
        if ["Coupes", "Aircraft", "Boats", "Motorcycles"].contains(&kind.as_str()) {
            s.save(out, &format!("vehicle-{}.png", kind.to_lowercase()))?;
        }
    }
    println!("ok  one of each kind looked at in full detail, {:.1} s each", t.elapsed().as_secs_f64() / one.len() as f64);
    Ok(())
}

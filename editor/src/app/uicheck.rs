//! The editor used without a window: the real interface, the real renderer and
//! real pointer events, drawn into an off-screen picture. The steps click what a
//! person would click and look at what came of it.
//!
//! The world here is a SYNTHETIC house (see `vodka_view3d::synthetic`), never
//! the game's. Settings, map and mod folder are temporary, the user's own are
//! neither read nor written.

use super::*;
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
            for (format, attachment) in
                [(glow::RGBA8, glow::COLOR_ATTACHMENT0), (glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)]
            {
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
        Ok(Stage { gl, target, painter, ctx, app, time: 0.0, texts: Vec::new() })
    }

    /// One frame with these events, drawn.
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(SIZE[0] as f32, SIZE[1] as f32))),
            time: Some(self.time),
            max_texture_side: Some(self.painter.max_texture_side()),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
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
    }

    fn click_at(&mut self, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        // Clicks far enough apart not to be one double click.
        self.time += 1.0;
        self.settle();
    }

    /// Click the one thing on the screen that says exactly `text`.
    fn click(&mut self, text: &str) -> Result<(), String> {
        let found: Vec<Rect> = self.texts.iter().filter(|(t, _)| t == text).map(|(_, r)| *r).collect();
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
    let scene = crate::worldscene::WorldScene { instances, bounds: Some((lo, hi)), textured: 0, textures: 0 };
    World { scene, source: "synthetic house".into() }
}

fn ensure(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what.to_owned())
    }
}

/// `--ui-check [picture folder]`: 0 when every step did what it should.
///
/// Must be the only thing the process does: it redirects the settings and the
/// map through the environment.
pub fn run(out: Option<&Path>) -> i32 {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => {
            println!("no temporary folder: {e}");
            return 1;
        }
    };
    let (config, map, mods) = (dir.path().join("config"), dir.path().join("map"), dir.path().join("mod"));
    for d in [&config, &map, &mods] {
        if let Err(e) = std::fs::create_dir_all(d) {
            println!("{}: {e}", d.display());
            return 1;
        }
    }
    if let Some(o) = out {
        if let Err(e) = std::fs::create_dir_all(o) {
            println!("{}: {e}", o.display());
            return 1;
        }
    }
    std::env::set_var("VODKAEDIT_CONFIG_DIR", &config);
    std::env::set_var(mapscan::MAP_DIR_ENV, &map);
    // No file there: the game's geometry is not loaded, the house takes its place.
    std::env::set_var("VODKA_WORLD_SCENE", dir.path().join("none.mmscene"));
    let done = crate::headless::with_gl(SIZE[0], SIZE[1], |gl| {
        let mut app = EditorApp::new(None);
        app.world = Some(world());
        let mut store = Store::load(&mods);
        let place = Premises {
            id: "prop.check".into(),
            name: "Check".into(),
            kind: "house".into(),
            price: 1000,
            position: PLACE,
            ..Default::default()
        };
        store.premises.push(Doc::new_unsaved(place));
        store.save_premises(0)?;
        app.open_folder(mods.clone(), false);
        let mut stage = Stage::new(gl, app)?;
        let result = steps(&mut stage, out);
        if result.is_err() {
            stage.save(out, "failed.png")?;
        }
        stage.app.view3d.destroy(gl);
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
    ensure(
        again.premises.first().and_then(|d| d.data.doors.first()).is_some_and(|d| d.survey(PLACE).is_some()),
        "the measured door is not in the saved file",
    )?;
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
    Ok(())
}

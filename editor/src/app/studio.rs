//! The photo studio: pictures of the open property in any size and light. The
//! 3D view shows the light, the lens and the frame while the window is open, so
//! that the picture is what one sees.

use super::*;
use crate::photo;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use vodka_view3d::{Body, Camera, Lamp, Light, Scene, Shadows, Style, Vec3};

/// The smallest and the largest side of a picture.
const SIDES: std::ops::RangeInclusive<u32> = 64..=4096;
/// The sizes offered by name.
const SIZES: [(&str, [u32; 2]); 6] = [
    ("Listing in the game", [512, 512]),
    ("Square", [1024, 1024]),
    ("Full HD", [1920, 1080]),
    ("4K", [3840, 2160]),
    ("Upright", [1080, 1920]),
    ("Banner", [1600, 500]),
];

/// Something this near above the camera, metres, is a ceiling.
const CEILING: f32 = 8.0;

/// A light with the sky that belongs to it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Mood {
    /// Where the sun stands: degrees against the clock from north, and above
    /// the horizon.
    from: f32,
    above: f32,
    /// How bright it is where the sun does not reach, 0 to 1.
    shade: f32,
    sun: [u8; 3],
    sky: [u8; 3],
    horizon: [u8; 3],
    ground: [u8; 3],
}

const NOON: Mood = Mood { from: 212.0, above: 49.0, shade: 0.38, sun: [255; 3], sky: [92, 128, 168], horizon: [178, 190, 200], ground: [62, 66, 60] };
const MOODS: [(&str, Mood); 5] = [
    ("Day", NOON),
    ("Morning", Mood { from: 280.0, above: 22.0, shade: 0.34, sun: [255, 232, 205], sky: [120, 152, 190], horizon: [226, 208, 190], ground: [66, 64, 58] }),
    ("Evening", Mood { from: 75.0, above: 12.0, shade: 0.3, sun: [255, 190, 130], sky: [72, 82, 128], horizon: [236, 158, 112], ground: [52, 46, 46] }),
    ("Overcast", Mood { from: 200.0, above: 80.0, shade: 0.72, sun: [214, 220, 228], sky: [150, 158, 166], horizon: [186, 190, 194], ground: [70, 72, 70] }),
    ("Night", Mood { from: 150.0, above: 40.0, shade: 0.3, sun: [78, 94, 140], sky: [8, 11, 24], horizon: [24, 30, 50], ground: [10, 12, 16] }),
];

impl Mood {
    fn light(&self) -> Light {
        let (s, c) = self.above.to_radians().sin_cos();
        let [x, y] = geom::rotate([0.0, f64::from(c)], f64::from(self.from));
        Light { from: Vec3::new(x as f32, y as f32, s), shade: self.shade, color: self.sun.map(|v| f32::from(v) / 255.0) }
    }
}

/// The lamps of the property: whether they are on, how bright, how far and in
/// what colour they shine.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Lamps {
    pub on: bool,
    bright: f32,
    reach: f32,
    color: [u8; 3],
}

/// Where the light of a lamp of this shape is: a tall one has it at the top.
fn bulb(shape: &crate::propmodels::Shape, p: &Prop) -> Vec3 {
    let up = if shape.size[2] > 0.8 { shape.size[2] * 0.35 } else { 0.0 };
    Vec3::from(scene3d::prop_center(p.offset, shape.shift(p.heading as f32))) + Vec3::Z * up
}

/// The lamp itself, a little larger: its shade lets the light out.
fn body(shape: &crate::propmodels::Shape, p: &Prop) -> Body {
    Body {
        middle: Vec3::from(scene3d::prop_center(p.offset, shape.shift(p.heading as f32))),
        heading: p.heading as f32,
        half: shape.size.map(|s| s * 0.5 + 0.01),
    }
}

/// How a series goes round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Round {
    /// The camera goes around the middle and looks at it.
    About,
    /// The camera stays and turns: for rooms.
    Here,
}

/// What is asked of the next frame of the 3D view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shoot {
    /// The listing's picture, 512 x 512.
    Listing,
    /// Pictures into the folder: one, or so many from all round.
    File(u32),
}

/// Pictures being taken beside the window.
struct Series {
    of: usize,
    names: Vec<String>,
    folder: PathBuf,
    news: Receiver<Result<String, String>>,
    stop: Arc<AtomicBool>,
}

/// What is remembered of the studio until the editor is opened again.
#[derive(Serialize, Deserialize)]
struct Remembered {
    size: [u32; 2],
    mood: Mood,
    lamps: Lamps,
    shadows: bool,
    plain: Option<[u8; 3]>,
    lens: f32,
    round: u32,
    folder: Option<PathBuf>,
}

pub(super) struct Studio {
    pub open: bool,
    size: [u32; 2],
    mood: Mood,
    lamps: Lamps,
    /// Walls and things stop the light.
    pub shadows: bool,
    /// One colour behind everything instead of the sky.
    plain: Option<[u8; 3]>,
    lens: f32,
    round: u32,
    pub way: Round,
    /// What the view hides is missing in the picture too.
    cut: bool,
    /// Where pictures go; else the user's pictures.
    pub folder: Option<PathBuf>,
    series: Option<Series>,
}

impl Default for Studio {
    fn default() -> Self {
        Studio {
            open: false,
            size: [1920, 1080],
            mood: NOON,
            lamps: Lamps { on: false, bright: 1.0, reach: 7.0, color: [255, 214, 165] },
            shadows: true,
            plain: None,
            lens: Camera::default().fov_y,
            round: 8,
            way: Round::About,
            cut: false,
            folder: None,
            series: None,
        }
    }
}

impl Studio {
    pub fn remember(&self) -> Option<serde_json::Value> {
        let Studio { size, mood, lamps, shadows, plain, lens, round, folder, .. } = self;
        let r = Remembered { size: *size, mood: *mood, lamps: *lamps, shadows: *shadows, plain: *plain, lens: *lens, round: *round, folder: folder.clone() };
        serde_json::to_value(r).ok()
    }

    /// As it was left. What a file says that the window could not is put right.
    pub fn remembered(of: Option<&serde_json::Value>) -> Studio {
        let normal = Studio::default();
        let Some(r) = of.and_then(|v| Remembered::deserialize(v).ok()) else { return normal };
        let mut mood = r.mood;
        mood.from = mood.from.clamp(0.0, 360.0);
        mood.above = mood.above.clamp(2.0, 90.0);
        mood.shade = mood.shade.clamp(0.0, 1.0);
        let lamps = Lamps { bright: r.lamps.bright.clamp(0.1, 5.0), reach: r.lamps.reach.clamp(1.0, 30.0), ..r.lamps };
        Studio {
            size: r.size.map(|s| s.clamp(*SIDES.start(), *SIDES.end())),
            mood,
            lamps,
            shadows: r.shadows,
            plain: r.plain,
            lens: r.lens.clamp(10.0, 100.0),
            round: r.round.clamp(2, 72),
            folder: r.folder,
            ..normal
        }
    }

    pub fn aspect(&self) -> f32 {
        self.size[0] as f32 / self.size[1] as f32
    }

    /// The opening of the view's camera.
    pub fn lens(&self) -> f32 {
        if self.open {
            self.lens
        } else {
            Camera::default().fov_y
        }
    }

    /// The light and the sky, put into the style of the 3D view or a picture.
    pub fn dress(&self, style: &mut Style) {
        let normal = Style::default();
        if !self.open {
            (style.light, style.sky, style.horizon, style.ground) = (normal.light, normal.sky, normal.horizon, normal.ground);
            style.shadows = Shadows::Off;
            return;
        }
        let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
        let m = &self.mood;
        style.light = m.light();
        style.shadows = if self.shadows { Shadows::Quick } else { Shadows::Off };
        [style.sky, style.horizon, style.ground] = match self.plain {
            Some(c) => [rgb(c); 3],
            None => [rgb(m.sky), rgb(m.horizon), rgb(m.ground)],
        };
    }

    pub fn is_busy(&self) -> bool {
        self.series.is_some()
    }

    fn folder(&self) -> Option<PathBuf> {
        self.folder.clone().or_else(|| Some(dirs::picture_dir().or_else(dirs::home_dir)?.join("MapMaster")))
    }
}

/// The camera after `part` of a whole turn around the upright through `middle`,
/// or on the spot.
fn turned(camera: &Camera, middle: Option<Vec3>, part: f32) -> Camera {
    let by = part * 360.0;
    let mut c = *camera;
    let at = middle.map_or(camera.position, |m| m + (camera.position - m).rotated_z(by));
    c.look_from(at, camera.heading + by);
    c.pitch = camera.pitch;
    c
}

impl EditorApp {
    /// The props of the open property that are lamps and are not hidden.
    fn lamp_props(&self) -> impl Iterator<Item = &Prop> {
        self.cur_props().iter().filter(|p| !self.group.hidden.contains(&p.key) && crate::library::is_lamp(&self.lib, &p.model))
    }

    /// What shines in the view and in pictures.
    pub(super) fn lamps(&self) -> Vec<Lamp> {
        let l = &self.studio.lamps;
        if !self.studio.open || !l.on {
            return Vec::new();
        }
        let color = l.color.map(|c| (f32::from(c) / 255.0).powf(2.2) * l.bright);
        self.lamp_props()
            .map(|p| {
                let shape = scene3d::prop_shape(&self.lib, &self.models, &p.model);
                Lamp { at: bulb(&shape, p), color, reach: l.reach, body: Some(body(&shape, p)) }
            })
            .collect()
    }

    pub(super) fn studio_cuts(&self) -> bool {
        self.studio.cut
    }

    /// Opens the window. Under a ceiling a series turns on the spot: around
    /// the place it would go through the walls.
    pub(super) fn open_studio(&mut self) {
        let eye = self.view3d.camera.position;
        let up = vodka_view3d::Ray { origin: eye, dir: Vec3::Z };
        let place = self.cur_doc().map(|d| d.data.position);
        let ceiling = place.and_then(|p| self.meets(None, &up, p)).is_some_and(|m| (m.0 - eye).length() < CEILING);
        self.studio.way = if ceiling { Round::Here } else { Round::About };
        self.studio.open = true;
        self.settings.plan_view = false;
    }

    /// Takes what was asked for, of `scene` as the view shows it.
    pub(super) fn shoot(&mut self, what: Shoot, scene: &Scene) {
        let rounds = match what {
            Shoot::Listing => return self.photograph_property(scene),
            Shoot::File(_) if self.studio.is_busy() => return,
            Shoot::File(n) => n.max(1),
        };
        let (Some(folder), Some(name)) = (self.studio.folder(), self.cur_doc().map(|d| d.data.id.clone())) else {
            return self.say_error("There is no folder for pictures; choose one");
        };
        let middle = (self.studio.way == Round::About).then(|| self.view3d.pivot.map_or(Vec3::ZERO, Vec3::from));
        let camera = self.camera_of_frame(self.studio.aspect());
        let cameras: Vec<Camera> = (0..rounds).map(|k| turned(&camera, middle, k as f32 / rounds as f32)).collect();
        let style = self.style_of_picture();
        let scene = snapshot::plain(scene, self.studio.cut);
        let (size, stop, (send, news)) = (self.studio.size, Arc::new(AtomicBool::new(false)), channel());
        self.studio.series = Some(Series { of: cameras.len(), names: Vec::new(), folder: folder.clone(), news, stop: stop.clone() });
        std::thread::spawn(move || {
            let mut each = |img: image::RgbaImage| {
                let name = crate::store::save_picture(&img, &folder, &name)?;
                // Nobody listens any more once the editor closes.
                let heard = send.send(Ok(name)).is_ok();
                if heard && !stop.load(Ordering::Relaxed) {
                    Ok(())
                } else {
                    Err(String::new())
                }
            };
            if let Err(e) = photo::pictures(&scene, &cameras, &style, size, &mut each) {
                if !e.is_empty() {
                    let _ = send.send(Err(e));
                }
            }
        });
    }

    /// Hears how far the pictures are.
    fn series_tick(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.studio.series else { return };
        let error = loop {
            match s.news.try_recv() {
                Ok(Ok(name)) => s.names.push(name),
                Ok(Err(e)) => break Some(e),
                Err(TryRecvError::Disconnected) => break None,
                Err(TryRecvError::Empty) => return ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        };
        let Some(s) = self.studio.series.take() else { return };
        let at = s.folder.display();
        match (error, s.names.as_slice()) {
            (Some(e), []) => self.say_error(format!("No picture: {e}")),
            (Some(e), n) => self.say_error(format!("Only {} of {} pictures are in {at}: {e}", n.len(), s.of)),
            (None, [one]) if s.of == 1 => self.say(format!("Picture {one} is in {at}")),
            (None, n) if n.len() < s.of => self.say(format!("Stopped; {} of {} pictures are in {at}", n.len(), s.of)),
            (None, n) => self.say(format!("{} pictures are in {at}", n.len())),
        }
    }

    pub(super) fn studio_window(&mut self, ctx: &egui::Context) {
        self.series_tick(ctx);
        if !self.studio.open {
            return;
        }
        let (mut open, mut ask, mut choose) = (true, None, false);
        let folder = self.studio.folder();
        let lamps = self.lamp_props().count();
        let no_shadows = self.view3d.shadow_error();
        let s = &mut self.studio;
        egui::Window::new("Photo studio").id(egui::Id::unique("photo studio")).default_pos([270.0, 290.0]).default_width(300.0).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.label(egui::RichText::new("The frame in the view is the picture. Labels and outlines are left out.").color(WEAK).small());
            ui.horizontal(|ui| {
                let now = SIZES.iter().find(|(_, z)| *z == s.size).map_or("Own size", |(n, _)| n);
                egui::ComboBox::from_id_salt("picture size").width(140.0).selected_text(now).show_ui(ui, |ui| {
                    for (name, size) in SIZES {
                        ui.selectable_value(&mut s.size, size, format!("{name}, {} x {}", size[0], size[1]));
                    }
                });
                ui.add(egui::DragValue::new(&mut s.size[0]).range(SIDES));
                ui.label("x");
                ui.add(egui::DragValue::new(&mut s.size[1]).range(SIDES));
            });
            ui.horizontal(|ui| {
                ui.label("Lens");
                ui.add(egui::Slider::new(&mut s.lens, 10.0..=100.0).max_decimals(0).suffix("°")).on_hover_text("Small: far away and flat. Large: close and wide. 60 is the normal view");
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                for (name, mood) in MOODS {
                    if ui.selectable_label(s.mood == mood, name).clicked() {
                        s.mood = mood;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Sun");
                ui.add(egui::DragValue::new(&mut s.mood.from).range(0.0..=360.0).speed(1.0).max_decimals(0).suffix("°").prefix("from ")).on_hover_text("0 is north, 90 is west");
                ui.add(egui::DragValue::new(&mut s.mood.above).range(2.0..=90.0).speed(0.5).max_decimals(0).suffix("° high"));
                ui.color_edit_button_srgb(&mut s.mood.sun);
            });
            ui.horizontal(|ui| {
                ui.label("Shade");
                ui.add(egui::Slider::new(&mut s.mood.shade, 0.0..=1.0).show_value(false)).on_hover_text("How bright it is where the sun does not reach");
            });
            ui.horizontal(|ui| {
                ui.add_enabled(lamps > 0, egui::Checkbox::new(&mut s.lamps.on, format!("Lamps ({lamps})")))
                    .on_hover_text("The lamps of this property shine. The nearest 16 do")
                    .on_disabled_hover_text("There is no lamp in this property: add one from \"lighting\" in the library");
                if s.lamps.on && lamps > 0 {
                    ui.add(egui::DragValue::new(&mut s.lamps.bright).range(0.1..=5.0).speed(0.02).fixed_decimals(1).prefix("bright "));
                    ui.add(egui::DragValue::new(&mut s.lamps.reach).range(1.0..=30.0).speed(0.1).fixed_decimals(1).suffix(" m").prefix("to "));
                    ui.color_edit_button_srgb(&mut s.lamps.color);
                }
            });
            ui.add_enabled(no_shadows.is_none(), egui::Checkbox::new(&mut s.shadows, "Shadows"))
                .on_hover_text("Walls, furniture and ceilings stop the sun and the lamps. The view shows it coarser than the picture. Without it light goes through everything")
                .on_disabled_hover_text(no_shadows.unwrap_or_default());
            ui.horizontal(|ui| {
                let mut plain = s.plain.is_some();
                if ui.checkbox(&mut plain, "One colour behind it").changed() {
                    s.plain = plain.then_some([238, 238, 240]);
                }
                if let Some(c) = &mut s.plain {
                    ui.color_edit_button_srgb(c);
                }
            });
            ui.checkbox(&mut s.cut, "Cut open as in the view").on_hover_text("What \"View\" hides, walls or a storey, is missing in the picture too");
            ui.separator();
            if let Some(series) = &s.series {
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(series.names.len() as f32 / series.of as f32).desired_width(170.0).text(format!("{} of {}", series.names.len(), series.of)));
                    if ui.button("Stop").clicked() {
                        series.stop.store(true, Ordering::Relaxed);
                    }
                });
            }
            ui.add_enabled_ui(s.series.is_none(), |ui| ui.horizontal(|ui| {
                if ui.button("Take picture").clicked() {
                    ask = Some(Shoot::File(1));
                }
                if ui.button("All round").on_hover_text("So many pictures while the camera goes once round").clicked() {
                    ask = Some(Shoot::File(s.round));
                }
                ui.add(egui::DragValue::new(&mut s.round).range(2..=72));
                ui.selectable_value(&mut s.way, Round::About, "around it").on_hover_text("The camera goes around the chosen prop, else the place");
                ui.selectable_value(&mut s.way, Round::Here, "on the spot").on_hover_text("The camera stays and turns: for a room");
            }));
            ui.horizontal(|ui| {
                if ui.button("Use for the listing").on_hover_text("A square of the middle, 512 x 512, in this light").clicked() {
                    ask = Some(Shoot::Listing);
                }
                choose = ui.button("Folder...").on_hover_text(folder.as_ref().map_or(String::new(), |f| f.display().to_string())).clicked();
            });
            ui.label(egui::RichText::new("Light of the editor, not of the game, and which lamps shine in the game is not known. Pictures show the game's own models; keep them for yourself.").color(WEAK).small());
        });
        self.studio.open = open;
        if !open || ask.is_some() {
            let now = self.studio.remember();
            if now != self.settings.studio {
                self.settings.studio = now;
                if let Err(e) = self.settings.save() {
                    self.say_error(format!("Could not save the settings: {e}"));
                }
            }
        }
        if ask.is_some() {
            self.take_picture = ask;
        }
        if choose {
            if let Some(f) = rfd::FileDialog::new().pick_folder() {
                self.studio.folder = Some(f);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_is_the_light_the_editor_always_had() {
        let (day, normal) = (NOON.light(), Light::default());
        let away = (day.from.normalized() - normal.from.normalized()).length();
        assert!(away < 0.02 && day.shade == normal.shade && day.color == normal.color, "{day:?} {normal:?}");
        let mut style = Style::default();
        Studio { open: true, ..Default::default() }.dress(&mut style);
        let n = Style::default();
        assert_eq!((style.sky, style.horizon, style.ground), (n.sky, n.horizon, n.ground));
        // Closing the window gives the view its own light back.
        Studio { open: true, mood: MOODS[4].1, plain: Some([1, 2, 3]), ..Default::default() }.dress(&mut style);
        assert!(style != n);
        Studio::default().dress(&mut style);
        assert!(style == n);
    }

    #[test]
    fn the_studio_is_as_it_was_left() {
        let left =
            Studio { size: [1600, 500], mood: MOODS[2].1, plain: Some([1, 2, 3]), lens: 35.0, shadows: false, round: 12, open: true, ..Default::default() };
        let text = serde_json::to_string(&left.remember()).unwrap();
        let read = |t: &str| Studio::remembered(serde_json::from_str::<serde_json::Value>(t).ok().as_ref());
        let again = read(&text);
        assert_eq!((again.size, again.mood, again.plain, again.lens, again.shadows, again.round), (left.size, left.mood, left.plain, left.lens, false, 12));
        assert!(!again.open, "the window is opened by the one who wants it");
        // A file somebody broke: what is out of range is put right, what cannot be read is as at first.
        let odd = read(&text.replace("[1600,500]", "[1,99999]").replace("35.0", "4000.0"));
        assert_eq!((odd.size, odd.lens), ([64, 4096], 100.0));
        assert_eq!(read("{\"size\": 3}").size, Studio::default().size);
        assert_eq!(Studio::remembered(None).mood, NOON);
    }

    #[test]
    fn a_floor_lamp_shines_from_its_top() {
        let mut p = Prop::new("lamp", "", [2.0, 3.0, -1.0]);
        p.heading = 90.0;
        let tall = bulb(&crate::propmodels::Shape::standing([0.4, 0.4, 1.6]), &p);
        assert!((tall - Vec3::new(2.0, 3.0, 1.36)).length() < 1e-4, "{tall:?}");
        // Its origin at a side of it: the light goes round with the model.
        let table = bulb(&crate::propmodels::Shape { size: [0.3, 0.3, 0.5], middle: [1.0, 0.0, 0.25] }, &p);
        assert!((table - Vec3::new(2.0, 4.0, 0.25)).length() < 1e-4, "{table:?}");
    }

    #[test]
    fn all_round_looks_at_the_middle_from_the_same_distance() {
        let middle = Vec3::new(2.0, -1.0, 1.0);
        let from = Camera { position: Vec3::new(2.0, -11.0, 5.0), heading: 0.0, pitch: -20.0, ..Camera::default() };
        for k in 0..6 {
            let c = turned(&from, Some(middle), k as f32 / 6.0);
            let to = middle - c.position;
            assert!((to.length() - (middle - from.position).length()).abs() < 1e-3 && c.pitch == -20.0);
            let flat = |v: Vec3| Vec3::new(v.x, v.y, 0.0).normalized();
            assert!((flat(to) - flat(c.forward())).length() < 1e-3, "{k}");
        }
        assert!((turned(&from, Some(middle), 0.25).position.x - 12.0).abs() < 1e-3, "against the clock: from the east");
        let here = turned(&from, None, 0.25);
        assert!(here.position == from.position && (here.forward().x + from.forward().y).abs() < 1e-3, "a quarter turn to the left on the spot");
    }
}

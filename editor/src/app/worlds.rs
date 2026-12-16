//! The project's own worlds: which one is shown, where it stands, and keeping
//! what is near the camera loaded ([`crate::worldstream`]).

use super::*;
use crate::ownworlds::OwnWorld;
use crate::worldstream::{Eye, Stream};

/// Deleting one asks for a second click on the same.
type Sure = Option<String>;

#[derive(Default)]
pub struct Worlds {
    pub atlas: crate::ownworlds::Atlas,
    pub stream: Option<Stream>,
    sure: Sure,
}

impl EditorApp {
    /// The worlds of the folder that is open now.
    pub(super) fn own_worlds_opened(&mut self, folder: &std::path::Path) {
        self.worlds = Worlds { atlas: crate::ownworlds::Atlas::load(folder), ..Default::default() };
        if self.world_is_own {
            self.forget_world();
        }
        if let Some(e) = self.worlds.atlas.broken.first() {
            self.say_error(format!("One of your worlds cannot be read: {e}"));
        }
        self.world_wanted = true;
    }

    /// Shows the world that was shown when this folder was open last.
    pub(super) fn own_world_again(&mut self, ctx: &egui::Context) {
        if let Some(name) = self.settings.own_world.clone().filter(|n| self.worlds.atlas.find(n).is_some()) {
            self.show_world(Some(&name), ctx);
        }
    }

    /// Nothing of the world is loaded any more, nor what was measured in it.
    fn forget_world(&mut self) {
        (self.world, self.world_placed, self.sight, self.geom.result, self.door, self.interior) = (None, None, None, None, None, None);
        self.around = Default::default();
        self.world_is_own = false;
    }

    /// Shows one of the project's own worlds instead of the game's, or the
    /// game's again.
    pub(super) fn show_world(&mut self, name: Option<&str>, ctx: &egui::Context) {
        let world = name.and_then(|n| self.worlds.atlas.find(n)).cloned();
        self.forget_world();
        self.worlds.stream = world.map(|w| Stream::start(w, ctx));
        self.world_is_own = self.worlds.stream.is_some();
        let shown = self.worlds.stream.as_ref().map(|s| s.name.clone());
        if self.settings.own_world != shown {
            self.settings.own_world = shown;
            if let Err(e) = self.settings.save() {
                self.say_error(format!("Could not save the settings: {e}"));
            }
        }
    }

    /// Says where the camera is, and takes what was loaded since.
    pub(super) fn follow_own_world(&mut self, place: [f64; 3], ctx: &egui::Context) {
        let Some(s) = &mut self.worlds.stream else { return };
        let c = self.view3d.camera.position;
        s.look_from(Eye { x: place[0] + f64::from(c.x), y: place[1] + f64::from(c.y), radius: self.settings.detail_radius() });
        let new = s.poll();
        let whole = !s.busy();
        if let Some(w) = new {
            // What is measured on a door stays: the door is still where it was.
            (self.world, self.world_placed, self.sight) = (Some(w), None, None);
            self.worlds_doors = false;
        }
        if whole && !self.worlds_doors {
            // Only when the camera rests: it takes longer than loading.
            if let Some(w) = &self.world {
                self.around.start(&w.scene, &w.source, ctx);
            }
            self.worlds_doors = true;
        }
        self.around.poll();
    }

    /// The camera above its southern edge, looking over it.
    fn look_over(&mut self, w: &OwnWorld, place: [f64; 3]) {
        let first = (w.cells[0].lo, w.cells[0].hi);
        let (lo, hi) = w.cells.iter().fold(first, |(lo, hi), c| ([0, 1, 2].map(|k| lo[k].min(c.lo[k])), [0, 1, 2].map(|k| hi[k].max(c.hi[k]))));
        let wide = (hi[1] - lo[1]).max(hi[0] - lo[0]).min(1500.0);
        let from = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5 - wide * 0.55, lo[2] + (wide * 0.35).max(8.0)];
        self.top_view = None;
        let eye = scene3d::world_to_scene(place, [0, 1, 2].map(|k| f64::from(from[k]) + w.at[k]));
        self.view3d.camera.look_from(eye.into(), 0.0);
        self.view3d.camera.pitch = -28.0;
    }

    /// In the menu "Map": which world is shown.
    pub(super) fn own_worlds_menu(&mut self, ui: &mut Ui, place: Option<[f64; 3]>) {
        enum Do {
            Show(Option<String>),
            Over(String),
            Here(String),
            Delete(String),
            Import,
        }
        let mut go = None;
        let shown = self.worlds.stream.as_ref().map(|s| s.name.clone());
        ui.label(egui::RichText::new("Which world").strong());
        if ui.radio(shown.is_none(), "The game's").on_hover_text("From the installed game, where the editor can read it, and the map scan").clicked() {
            go = Some(Do::Show(None));
        }
        for w in &self.worlds.atlas.all {
            let name = &w.about.name;
            let [x, y, _] = w.about.size;
            let hover = format!("{name}\n{}\n{x:.0} x {y:.0} m, {} triangles in {} cells", w.about.credit(), w.about.triangles, w.cells.len());
            ui.horizontal(|ui| {
                let on = shown.as_ref() == Some(name);
                if ui.radio(on, w.about.label()).on_hover_text(hover).clicked() {
                    go = Some(Do::Show(Some(name.clone())));
                }
                if on && ui.small_button("Look over it").on_hover_text("The camera goes above its edge").clicked() {
                    go = Some(Do::Over(name.clone()));
                }
                if on
                    && ui
                        .add_enabled(place.is_some(), egui::Button::new("Bring it here").small())
                        .on_hover_text("Its origin goes to the ground of the open place")
                        .clicked()
                {
                    go = Some(Do::Here(name.clone()));
                }
                let sure = self.worlds.sure.as_ref() == Some(name);
                let delete = if sure { "Delete for good" } else { "Delete" };
                if ui.small_button(delete).on_hover_text("Its files in worlds\\ are deleted").clicked() {
                    if sure {
                        go = Some(Do::Delete(name.clone()));
                    } else {
                        self.worlds.sure = Some(name.clone());
                    }
                }
            });
        }
        let import = ui
            .add_enabled(self.store.is_some(), egui::Button::new("Import a world..."))
            .on_hover_text("A town or an island in the open glTF format (.glb, .gltf). What is near the camera is loaded as you fly.");
        if import.clicked() {
            go = Some(Do::Import);
            ui.close();
        }
        let ctx = ui.ctx().clone();
        match go {
            None => {}
            Some(Do::Show(n)) => {
                self.show_world(n.as_deref(), &ctx);
                if let (Some(w), Some(p)) = (n.and_then(|n| self.worlds.atlas.find(&n).cloned()), place) {
                    self.look_over(&w, p);
                }
            }
            Some(Do::Over(n)) => {
                if let (Some(w), Some(p)) = (self.worlds.atlas.find(&n).cloned(), place) {
                    self.look_over(&w, p);
                }
                ui.close();
            }
            Some(Do::Here(n)) => {
                let Some(p) = place else { return };
                match self.worlds.atlas.place(&n, scene3d::scene_to_world(p, [0.0; 3])) {
                    Ok(()) => self.show_world(Some(&n), &ctx),
                    Err(e) => self.say_error(e),
                }
            }
            Some(Do::Delete(n)) => {
                self.worlds.sure = None;
                if shown.as_ref() == Some(&n) {
                    self.show_world(None, &ctx);
                }
                match self.worlds.atlas.delete(&n) {
                    Ok(()) => self.say(format!("Deleted the world {n}")),
                    Err(e) => self.say_error(e),
                }
            }
            Some(Do::Import) => self.bring_in(None, bringin::What::World, &ctx),
        }
    }

    /// A world that was just written: it is shown.
    pub(super) fn own_world_came(&mut self, w: OwnWorld, ctx: &egui::Context) {
        let (name, label) = (w.about.name.clone(), w.about.label().to_owned());
        self.worlds.atlas.add(w.clone());
        self.show_world(Some(&name), ctx);
        if let Some(p) = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)).map(|d| d.data.position) {
            self.look_over(&w, p);
        }
        self.say(format!("{label} is in worlds\\ now"));
    }

    /// What there is of it, in one line; `false`: the game's world is shown.
    pub(super) fn own_world_state(&self, ui: &mut Ui) -> bool {
        let Some(s) = &self.worlds.stream else { return false };
        let t = &s.state;
        let label = self.worlds.atlas.find(&s.name).map_or(s.name.as_str(), |w| w.about.label());
        ui.separator();
        let color = if s.busy() { AMBER } else { GREEN };
        ui.colored_label(color, format!("World: {label}, {} of {} parts in full", t.near, t.all)).on_hover_text(format!(
            "{} more are simplified, {} on their way. \"Full detail within\" in the Map menu says how far around the camera everything is shown.",
            t.far, t.coming
        ));
        if t.over > 0 {
            ui.separator();
            ui.colored_label(AMBER, format!("{} parts are too many for the memory", t.over))
                .on_hover_text("They stay simplified. A smaller \"Full detail within\" helps.");
        }
        if let Some(e) = &t.error {
            ui.separator();
            ui.colored_label(AMBER, "Not all of it can be read").on_hover_text(e);
        }
        if let Some(e) = self.view3d.texture_error() {
            ui.separator();
            ui.colored_label(AMBER, "Some textures are missing").on_hover_text(e);
        }
        true
    }
}

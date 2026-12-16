//! Bringing in a model in the open glTF format: the window in which it gets its
//! name, its size and what is known of its maker.

use super::*;
use crate::gltf_in::{self, Imported, Options, Role};
use crate::ownmodels::{self, Own, Shelf};
use crate::ownworlds::{self, OwnWorld};
use std::sync::mpsc::{Receiver, TryRecvError};

/// In the library, among the kinds of models.
pub const YOURS: &str = "yours";

/// What a file is to become.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Model,
    Vehicle,
    World,
}

/// The project's own models and the one on its way.
#[derive(Default)]
pub struct Bring {
    pub shelf: Shelf,
    of: Option<Coming>,
}

/// A file being looked at or brought in.
struct Coming {
    path: PathBuf,
    options: Options,
    own: Own,
    /// Where a world is to stand. `None`: it is a model.
    world: Option<[f64; 3]>,
    /// A world being cut up and written.
    writing: Option<Receiver<Result<OwnWorld, String>>>,
    /// As it was read last, with which options.
    read: Option<(Box<Imported>, Options)>,
    job: Option<(Receiver<Result<Box<Imported>, String>>, Options)>,
    /// To be kept once it is read as it is wanted.
    wanted: bool,
    error: Option<String>,
}

fn same(a: &Options, b: &Options) -> bool {
    (a.scale, a.turn, a.foot, a.side, a.vehicle, a.solid, &a.roles) == (b.scale, b.turn, b.foot, b.side, b.vehicle, b.solid, &b.roles)
}

impl Coming {
    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (path, options, ctx) = (self.path.clone(), self.options.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(gltf_in::read(&path, &options).map(Box::new));
            ctx.request_repaint();
        });
        self.job = Some((rx, self.options.clone()));
    }

    fn poll(&mut self) {
        let Some((rx, with)) = &self.job else { return };
        let done = match rx.try_recv() {
            Ok(d) => d,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("reading it stopped unexpectedly".into()),
        };
        let with = with.clone();
        self.job = None;
        match done {
            Ok(model) => {
                if self.read.is_none() {
                    let a = &model.about;
                    (self.own.title, self.own.author, self.own.license) = (a.title.clone(), a.author.clone(), a.license.clone());
                    if !a.source.is_empty() {
                        self.own.source.clone_from(&a.source);
                    }
                }
                self.read = Some((model, with));
            }
            Err(e) => (self.error, self.wanted) = (Some(e), false),
        }
    }
}

impl EditorApp {
    /// The models of the folder that is open now.
    pub(super) fn own_models_changed(&mut self) {
        self.models.set_own(&self.bring.shelf);
        self.showroom.garage.models.set_own(&self.bring.shelf);
    }

    pub(super) fn own_model_names(&self) -> Vec<String> {
        self.bring.shelf.all.iter().filter(|o| !o.vehicle).map(|o| o.name.clone()).collect()
    }

    /// Asks for a file, unless one is given.
    pub(super) fn bring_in(&mut self, file: Option<PathBuf>, what: What, ctx: &egui::Context) {
        if self.store.is_none() {
            return;
        }
        let title = if what == What::World { "Import a world" } else { "Import a model" };
        let pick = || rfd::FileDialog::new().set_title(title).add_filter("glTF 2.0 model", &["glb", "gltf"]).pick_file();
        let Some(path) = file.or_else(pick) else { return };
        let source = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let vehicle = what == What::Vehicle;
        let own = Own { name: ownmodels::name_for(&path), source, vehicle, ..Default::default() };
        let options = if what == What::World { ownworlds::options(1.0, 0.0) } else { Options { vehicle, ..Default::default() } };
        // On the ground of the open place.
        let here = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)).map_or([0.0; 3], |d| scene3d::scene_to_world(d.data.position, [0.0; 3]));
        let world = (what == What::World).then_some(here);
        let mut c = Coming { path, options, own, world, writing: None, read: None, job: None, wanted: false, error: None };
        c.start(ctx);
        self.bring.of = Some(c);
    }

    /// Whether a file is being read.
    pub(super) fn bringing(&self) -> bool {
        self.bring.of.as_ref().is_some_and(|c| c.job.is_some() || c.wanted)
    }

    pub(super) fn bring_window(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.bring.of.take() else { return };
        c.poll();
        if let Some(done) = c.writing.as_ref().map(|w| w.try_recv()) {
            match done {
                Ok(Ok(w)) => {
                    self.own_world_came(w, ctx);
                    return;
                }
                Ok(Err(e)) => (c.writing, c.wanted, c.error) = (None, false, Some(e)),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => (c.writing, c.wanted, c.error) = (None, false, Some("writing it stopped unexpectedly".into())),
            }
        }
        let current = c.read.as_ref().is_some_and(|(_, with)| same(with, &c.options));
        if c.wanted && c.job.is_none() && c.writing.is_none() {
            if current && c.world.is_some() {
                self.write_world(&mut c, ctx);
                self.bring.of = Some(c);
                return;
            }
            if current {
                self.keep_brought(c);
                return;
            }
            c.start(ctx);
        }
        let (mut open, mut go) = (true, false);
        let title = if c.world.is_some() { "Import a world" } else { "Import a model" };
        egui::Window::new(title).id(egui::Id::unique("bring_in")).default_width(430.0).resizable(false).collapsible(false).open(&mut open).show(ctx, |ui| {
            ui.label(egui::RichText::new(c.path.file_name().unwrap_or_default().to_string_lossy()).monospace());
            if let Some(e) = &c.error {
                ui.label(egui::RichText::new(e).color(RED));
            }
            let Some((model, with)) = &c.read else {
                if c.job.is_some() {
                    ui.label(egui::RichText::new("Reading it…").color(AMBER));
                }
                if c.writing.is_some() {
                    ui.label(egui::RichText::new("Cutting it into parts…").color(AMBER));
                }
                return;
            };
            let a = &model.about;
            let [w, l, h] = a.size.map(|v| v / with.scale * c.options.scale);
            ui.label(format!("{w:.2} x {l:.2} x {h:.2} m, {} triangles, {} textures", a.triangles, a.textures)).on_hover_text("Width, length and height");
            ui.add_space(6.0);
            egui::Grid::new("bring_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                let line = |ui: &mut Ui, name: &str, tip: &str, text: &mut String, hint: &str| {
                    let label = ui.label(name).on_hover_text(tip).id;
                    ui.add(egui::TextEdit::singleline(text).desired_width(290.0).hint_text(hint)).labelled_by(label);
                    ui.end_row();
                };
                line(ui, "Name", "What it is asked for by: small letters, digits and _", &mut c.own.name, "");
                line(ui, "Title", "What people read", &mut c.own.title, "what it is");
                line(ui, "Made by", "As its maker asks to be named", &mut c.own.author, "not said in the file");
                line(ui, "Licence", "Such as CC0 or CC-BY 4.0: what you may do with it", &mut c.own.license, "not said in the file");
                line(ui, "From", "The page it was downloaded from", &mut c.own.source, "");
                ui.label("Scale").on_hover_text("The format counts in metres, but not every maker does");
                ui.add(egui::DragValue::new(&mut c.options.scale).range(0.0001..=10_000.0).speed(0.01).max_decimals(4).prefix("x "));
                ui.end_row();
                ui.label("Turn").on_hover_text("If its front is not the front");
                ui.horizontal(|ui| {
                    for (turn, name) in [(0.0, "0°"), (90.0, "90°"), (180.0, "180°"), (270.0, "270°")] {
                        ui.selectable_value(&mut c.options.turn, turn, name);
                    }
                });
                ui.end_row();
                ui.label("Origin");
                ui.checkbox(&mut c.options.foot, "in the middle of its foot").on_hover_text("Else where the file has it");
                ui.end_row();
                if let Some(at) = &mut c.world {
                    ui.label("Stands at").on_hover_text("Where its origin is in the world: at first on the ground of the open place");
                    ui.horizontal(|ui| {
                        for (v, name) in at.iter_mut().zip(["x ", "y ", "z "]) {
                            ui.add(egui::DragValue::new(v).speed(1.0).max_decimals(2).prefix(name));
                        }
                    });
                } else {
                    ui.label("Vehicle");
                    ui.checkbox(&mut c.options.vehicle, "it can be painted and gets wheels and parts");
                }
                ui.end_row();
            });
            if c.options.vehicle {
                ui.add_space(4.0);
                ui.label(egui::RichText::new("What its materials are").strong());
                egui::ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                    egui::Grid::new("bring_roles").num_columns(2).min_col_width(150.0).max_col_width(230.0).spacing([10.0, 4.0]).show(ui, |ui| {
                        for (name, guess) in &a.materials {
                            ui.add(egui::Label::new(name).truncate());
                            let mut role = c.options.roles.get(name).copied().unwrap_or(*guess);
                            let was = role;
                            let says = |r: Role| Role::ALL.iter().find(|x| x.0 == r).map_or("", |x| x.1);
                            egui::ComboBox::from_id_salt(("role", name)).selected_text(says(role)).width(120.0).show_ui(ui, |ui| {
                                for (r, name) in Role::ALL {
                                    ui.selectable_value(&mut role, r, name);
                                }
                            });
                            if role != was {
                                c.options.roles.insert(name.clone(), role);
                            }
                            ui.end_row();
                        }
                    });
                });
            }
            for n in &a.notes {
                ui.label(egui::RichText::new(n).color(WEAK).small());
            }
            let only_here = if c.world.is_some() {
                "The game does not have this world: it is seen here in the editor, instead of the game's."
            } else {
                "The game does not have this model: it is seen here in the editor, and places that use it cannot be exported."
            };
            ui.label(egui::RichText::new(only_here).color(AMBER).small());
            let valid = ownmodels::name_is_valid(&c.own.name);
            if !valid {
                ui.label(egui::RichText::new("The name may have 1 to 64 small letters, digits and _").color(RED).small());
            } else if c.world.is_none() && self.bring.shelf.find(&c.own.name).is_some() || c.world.is_some() && self.worlds.atlas.find(&c.own.name).is_some() {
                ui.label(egui::RichText::new("One of this name is there: it will be replaced").color(AMBER).small());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = ui.add_enabled(valid && !c.wanted, egui::Button::new("Import")).clicked();
                if c.wanted {
                    ui.label(egui::RichText::new("Bringing it in…").color(AMBER));
                }
            });
        });
        if go {
            (c.wanted, c.error) = (true, None);
            ctx.request_repaint();
        }
        if open {
            self.bring.of = Some(c);
        }
    }

    /// Cuts a world up and writes it, in the background.
    fn write_world(&mut self, c: &mut Coming, ctx: &egui::Context) {
        let (Some(dir), Some(at), Some((model, _))) = (self.worlds.atlas.dir().map(std::path::Path::to_owned), c.world, c.read.take()) else {
            (c.wanted, c.error) = (false, Some("no project is open".into()));
            return;
        };
        if self.worlds.stream.as_ref().is_some_and(|s| s.name == c.own.name) {
            // Its files are about to be replaced.
            self.show_world(None, ctx);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (own, ctx) = (c.own.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(ownworlds::write(&dir, own, at, &model, &mut |_| ()));
            ctx.request_repaint();
        });
        c.writing = Some(rx);
    }

    fn keep_brought(&mut self, mut c: Coming) {
        let Some((model, _)) = &c.read else { return };
        c.own.vehicle = c.options.vehicle;
        let (name, label) = (c.own.name.clone(), c.own.label().to_owned());
        if let Err(e) = self.bring.shelf.keep(c.own.clone(), model) {
            c.wanted = false;
            c.error = Some(e);
            self.bring.of = Some(c);
            return;
        }
        self.own_models_changed();
        self.say(format!("{label} is in models\\ now"));
        if c.options.vehicle {
            self.showroom.look_at = Some(name);
        } else {
            self.lib_cat = Some(YOURS);
        }
    }

    pub(super) fn delete_own_model(&mut self, name: &str) {
        match self.bring.shelf.delete(name) {
            Ok(()) => {
                self.own_models_changed();
                self.say(format!("Deleted the model {name}"));
            }
            Err(e) => self.say_error(e),
        }
    }

    /// The project's own models as the library shows them.
    pub(super) fn own_in_library(&self) -> Vec<LibProp> {
        let row = |o: &Own| LibProp {
            model: o.name.clone(),
            label: o.label().to_owned(),
            category: YOURS.into(),
            size: [f64::from(o.size[0]), f64::from(o.size[1])],
            high: Some(f64::from(o.size[2])),
            tried: false,
        };
        self.bring.shelf.all.iter().filter(|o| !o.vehicle).map(row).collect()
    }

    /// Above the game's vehicles: those brought in.
    pub(super) fn own_vehicles(&mut self, ui: &mut Ui, file: Option<&str>) {
        let mut bring = false;
        let mut look = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Your own").strong());
            let shown = self.showroom.look_at.as_deref().or(file);
            for o in self.bring.shelf.all.iter().filter(|o| o.vehicle) {
                if ui.selectable_label(shown == Some(o.name.as_str()), o.label()).on_hover_text(format!("{}\n{}", o.name, o.credit())).clicked() {
                    look = Some(o.name.clone());
                }
            }
            bring = ui
                .add_enabled(self.store.is_some(), egui::Button::new("Import a vehicle..."))
                .on_hover_text("A model in the open glTF format (.glb, .gltf). The game does not have it: it is for looking at and dressing here.")
                .clicked();
        });
        if look.is_some() {
            self.showroom.look_at = look;
        }
        if bring {
            self.bring_in(None, What::Vehicle, &ui.ctx().clone());
        }
    }
}

//! The look of a vehicle in the form beside it, and the tunings: looks with a
//! name, to be put on other vehicles or to be sold.

use super::*;
use crate::dress::{self, Measures};
use crate::look::{self, Coat, Finish, Look, Part, Shelf, Slot, Tuning, Wheels};
use crate::vehicles::model_key;
use vodka_view3d::MeshInstance;

/// What the vehicle in the view wears, kept until something of it changes.
#[derive(Default)]
pub struct Dressed {
    of: Option<(String, usize, Option<[u8; 3]>, Look, Vec<bool>)>,
    meshes: Vec<MeshInstance>,
}

/// The tunings of the open folder and the one being written.
#[derive(Default)]
pub struct Tunings {
    pub shelf: Shelf,
    /// The folder they are of.
    folder: Option<PathBuf>,
    pub open: Option<Tuning>,
    /// Asked once whether it shall go.
    sure: bool,
}

const FINISHES: [(Finish, &str); 6] = [
    (Finish::Gloss, "Gloss"),
    (Finish::Metallic, "Metallic"),
    (Finish::Pearl, "Pearl"),
    (Finish::Satin, "Satin"),
    (Finish::Matte, "Matte"),
    (Finish::Chrome, "Chrome"),
];

fn finish_name(f: Finish) -> &'static str {
    FINISHES.iter().find(|x| x.0 == f).map_or("", |x| x.1)
}

fn finish_box(ui: &mut Ui, id: &str, f: &mut Finish) {
    let r = egui::ComboBox::from_id_salt(id).selected_text(finish_name(*f)).width(84.0).show_ui(ui, |ui| {
        for (one, name) in FINISHES {
            ui.selectable_value(f, one, name);
        }
    });
    r.response.on_hover_text("How the paint throws light back");
}

/// A colour that may be left as it is.
fn coat_row(ui: &mut Ui, id: &str, coat: &mut Option<Coat>, first: Coat) {
    ui.horizontal(|ui| match coat {
        Some(c) => {
            ui.color_edit_button_srgb(&mut c.color);
            finish_box(ui, id, &mut c.finish);
            if ui.small_button("Reset").on_hover_text("As the vehicle has it").clicked() {
                *coat = None;
            }
        }
        None => {
            if ui.button("Choose a colour").clicked() {
                *coat = Some(first);
            }
        }
    });
}

/// A model by name: typed, or one of the project's own. `none` is what stands
/// there while there is no name.
fn model_field(ui: &mut Ui, model: &mut String, own: &[String], none: &str) {
    ui.horizontal(|ui| {
        let mut text = model.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(150.0).font(egui::TextStyle::Monospace).hint_text(none));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Model name"));
        if r.changed() {
            text.retain(|c| c.is_ascii_alphanumeric() || c == '_');
            text.truncate(64);
            *model = text;
        }
        ui.add_enabled_ui(!own.is_empty(), |ui| {
            let r = ui.menu_button("Choose", |ui| {
                for name in own {
                    if ui.button(name).clicked() {
                        *model = name.clone();
                    }
                }
            });
            r.response.on_disabled_hover_text("This project has no models of its own yet: \"Import a model...\" in the library brings one in");
        });
    });
}

impl EditorApp {
    /// The vehicle in its look, at its own origin.
    pub(super) fn dressed(&mut self, name: &str, paint: Option<[u8; 3]>, look: &Look) -> Vec<MeshInstance> {
        let Some(model) = self.showroom.garage.models.get(name) else { return Vec::new() };
        let there: Vec<bool> = dress::models_of(look).map(|n| self.models.get(n).is_some()).collect();
        let key = (name.to_owned(), Arc::as_ptr(model) as usize, paint, look.clone(), there);
        let worn = &mut self.showroom.dressed;
        if worn.of.as_ref() != Some(&key) {
            let find = |n: &str| Some((self.models.get(n)?.clone(), self.models.shape(n)?));
            worn.meshes = dress::dressed(model, paint, look, &find);
            worn.of = Some(key);
        }
        worn.meshes.clone()
    }

    /// Where a part of this kind sits on the vehicle at first.
    fn mount_of(&self, vehicle: &str, slot: Slot) -> [f64; 3] {
        let m = self.showroom.garage.models.get(vehicle).and_then(|m| Measures::of(&m.placed([0.0; 3], 0.0).collect::<Vec<_>>(), &m.pieces));
        m.map_or([0.0; 3], |m| m.mount(slot).to_array().map(|v| (f64::from(v) * 1000.0).round() / 1000.0))
    }

    /// The rows for what is changed of the vehicle besides its colour.
    pub(super) fn look_form(&mut self, ui: &mut Ui, v: &mut Vehicle) {
        let own = self.own_model_names();
        ui.add_space(10.0);
        section(ui, "Look", None);
        if v.extra.contains_key("look") {
            ui.label(
                egui::RichText::new("This file has a look that this version cannot read. It is kept as long as nothing is chosen here.").color(AMBER).small(),
            );
        }
        egui::Grid::new("look_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Finish");
            ui.horizontal(|ui| {
                let name = v.look.finish.map_or("As it is", finish_name);
                egui::ComboBox::from_id_salt("finish").selected_text(name).show_ui(ui, |ui| {
                    ui.selectable_value(&mut v.look.finish, None, "As it is");
                    for (f, name) in FINISHES {
                        ui.selectable_value(&mut v.look.finish, Some(f), name);
                    }
                });
            });
            ui.end_row();
            ui.label("Trim").on_hover_text("Grilles, handles and frames");
            coat_row(ui, "trim_finish", &mut v.look.trim, Coat { color: [24, 24, 26], finish: Finish::Satin });
            ui.end_row();
            ui.label("Wheels");
            let mut w = v.look.wheels.clone().unwrap_or_default();
            model_field(ui, &mut w.model, &own, "its own");
            ui.end_row();
            ui.label("");
            coat_row(ui, "wheel_finish", &mut w.coat, Coat { color: [172, 174, 178], finish: Finish::Metallic });
            ui.end_row();
            ui.label("Wheel size");
            let mut percent = w.size * 100.0;
            let range = look::WHEEL_SIZE.start() * 100.0..=look::WHEEL_SIZE.end() * 100.0;
            if ui.add(egui::Slider::new(&mut percent, range).suffix(" %").fixed_decimals(0)).changed() {
                w.size = percent.round() / 100.0;
            }
            ui.end_row();
            v.look.wheels = Some(w).filter(|w| *w != Wheels::default());
        });

        ui.add_space(6.0);
        let mut gone = None;
        for k in 0..v.look.parts.len() {
            let slot = v.look.parts[k].slot;
            ui.push_id(("part", k), |ui| {
                ui.separator();
                let p = &mut v.look.parts[k];
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(slot.name()).strong());
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let r = ui.small_button("Remove");
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Remove {}", slot.name())));
                        if r.clicked() {
                            gone = Some(k);
                        }
                        ui.checkbox(&mut p.painted, "Body paint").on_hover_text("In the paint of the body instead of its own colours");
                    });
                });
                model_field(ui, &mut p.model, &own, "model name");
                if p.model.is_empty() {
                    ui.label(egui::RichText::new("Name its model: until then it is not saved").color(AMBER).small());
                } else if self.models.unknown(&p.model) {
                    ui.label(egui::RichText::new("There is no model by this name").color(RED).small());
                }
                ui.horizontal(|ui| {
                    for (a, name) in ["right", "front", "up"].into_iter().enumerate() {
                        let r = ui.add(egui::DragValue::new(&mut p.offset[a]).speed(0.005).range(-20.0..=20.0).max_decimals(3).suffix(" m"));
                        r.on_hover_text(format!("How far to the {name} of the vehicle's origin").replace("to the up of", "above"));
                    }
                    ui.add(egui::DragValue::new(&mut p.heading).speed(1.0).range(-360.0..=360.0).max_decimals(1).suffix("°"))
                        .on_hover_text("Turned to the left");
                });
            });
        }
        if let Some(k) = gone {
            v.look.parts.remove(k);
        }
        ui.add_space(4.0);
        let room = v.look.parts.len() < look::MAX_PARTS;
        ui.add_enabled_ui(room, |ui| {
            ui.menu_button("Add a part", |ui| {
                for slot in Slot::ALL {
                    let taken = slot != Slot::Other && v.look.parts.iter().any(|p| p.slot == slot);
                    if ui.add_enabled(!taken, egui::Button::new(slot.name())).clicked() {
                        let offset = self.mount_of(v.model.trim(), slot);
                        v.look.parts.push(Part { slot, model: String::new(), offset, heading: 0.0, painted: slot != Slot::Exhaust });
                    }
                }
            });
        });
        self.tuning_list(ui, v);
    }

    /// The tunings of the folder, to be put on the vehicle.
    fn tuning_list(&mut self, ui: &mut Ui, v: &mut Vehicle) {
        let Some(folder) = self.store.as_ref().map(|s| s.folder.clone()) else { return };
        let t = &mut self.showroom.tunings;
        if t.folder.as_ref() != Some(&folder) {
            *t = Tunings { shelf: Shelf::load(&folder), folder: Some(folder), ..Default::default() };
        }
        ui.add_space(10.0);
        section(ui, "Tunings", Some("tuning\\"));
        let mut open = None;
        for (_, one) in &t.shelf.all {
            ui.horizontal(|ui| {
                let fits = one.fits(v.model.trim());
                let tip = if fits { "Puts it on this vehicle. What it does not say stays as it is." } else { "It is made for other vehicles" };
                let r = ui.add_enabled(fits, egui::Button::new("Put on")).on_hover_text(tip).on_disabled_hover_text(tip);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, fits, format!("Put {} on", one.name)));
                if r.clicked() {
                    v.paint = one.paint.or(v.paint);
                    v.look = one.look.over(&v.look);
                }
                let r = ui.button("Edit");
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Edit {}", one.name)));
                if r.clicked() {
                    open = Some(one.clone());
                }
                ui.add(egui::Label::new(&one.name).truncate()).on_hover_text(format!("{}\n{}", one.id, one.changes().join(", ")));
                if one.for_sale {
                    ui.label(egui::RichText::new(format!("${}", one.price)).color(GREEN));
                }
            });
        }
        for (path, why) in &t.shelf.broken {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.label(egui::RichText::new(format!("{name}: {why}")).color(RED).small());
        }
        let some = v.paint.is_some() || !v.look.is_empty();
        if ui.add_enabled(some, egui::Button::new("Save this look as a tuning")).on_disabled_hover_text("Nothing of this vehicle was changed yet").clicked() {
            let ids: Vec<&str> = t.shelf.all.iter().map(|(_, t)| t.id.as_str()).collect();
            let fits = if v.look.parts.is_empty() || v.model.trim().is_empty() { Vec::new() } else { vec![v.model.trim().to_owned()] };
            open = Some(Tuning {
                id: model::unique_id("tuning.new", &ids),
                name: "New tuning".into(),
                fits,
                paint: v.paint,
                look: v.look.clone(),
                ..Default::default()
            });
        }
        if open.is_some() {
            (t.open, t.sure) = (open, false);
        }
    }

    /// The window in which a tuning gets its name and price.
    pub(super) fn tuning_window(&mut self, ctx: &egui::Context) {
        let Some(mut one) = self.showroom.tunings.open.take() else { return };
        let wears =
            self.cur_vehicle.and_then(|i| self.store.as_ref()?.vehicles.get(i)).map(|d| (d.data.model.trim().to_owned(), d.data.paint, d.data.look.clone()));
        let kept = self.showroom.tunings.shelf.find(&one.id).is_some();
        let (mut open, mut save, mut delete) = (true, false, false);
        egui::Window::new("Tuning").id(egui::Id::unique("tuning")).default_width(380.0).resizable(false).collapsible(false).open(&mut open).show(ctx, |ui| {
            egui::Grid::new("tuning_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                let name = ui.label("Name").id;
                ui.add(egui::TextEdit::singleline(&mut one.name).desired_width(260.0)).labelled_by(name);
                ui.end_row();
                let id = ui.label("ID").on_hover_text("One that is there already is replaced").id;
                ui.add(egui::TextEdit::singleline(&mut one.id).desired_width(260.0).font(egui::TextStyle::Monospace)).labelled_by(id);
                ui.end_row();
                let about = ui.label("Description").id;
                ui.add(egui::TextEdit::multiline(&mut one.description).desired_rows(2).desired_width(260.0)).labelled_by(about);
                ui.end_row();
                let fits = ui.label("Fits").on_hover_text("Vehicle models, separated by commas. Empty: every vehicle.").id;
                let mut text = one.fits.join(", ");
                let key = ui.scope_id().with("fits");
                // As it is typed, also with a comma at its end.
                if let Some(typed) = ui.data(|d| d.get_temp::<String>(key)).filter(|t| split(t) == one.fits) {
                    text = typed;
                }
                let r = ui
                    .add(egui::TextEdit::singleline(&mut text).desired_width(260.0).hint_text("every vehicle").font(egui::TextStyle::Monospace))
                    .labelled_by(fits);
                if r.changed() {
                    one.fits = split(&text);
                    ui.data_mut(|d| d.insert_temp(key, text));
                }
                ui.end_row();
                ui.label("For sale");
                toggle(ui, &mut one.for_sale, "For sale");
                ui.end_row();
                let price = ui.label("Price").id;
                ui.add(egui::DragValue::new(&mut one.price).range(0..=POCKET_LIMIT).speed(10.0).prefix("$ ")).labelled_by(price);
                ui.end_row();
                ui.label("Changes");
                ui.add(egui::Label::new(egui::RichText::new(one.changes().join(", ")).color(WEAK)).wrap());
                ui.end_row();
            });
            if let Some((model, paint, look)) = wears.filter(|(_, p, l)| p.is_some() || !l.is_empty()) {
                if (paint, &look) != (one.paint, &one.look) && ui.button("Take the look of the open vehicle").clicked() {
                    if !look.parts.is_empty() && !model.is_empty() && !one.fits.iter().any(|f| model_key(f) == model_key(&model)) {
                        one.fits.push(model);
                    }
                    (one.paint, one.look) = (paint, look);
                }
            }
            if one.for_sale {
                ui.label(egui::RichText::new("The mod sells it as soon as it can change vehicles; today it cannot.").color(WEAK).small());
            }
            let why = one.wrong();
            if let Some(why) = &why {
                ui.label(egui::RichText::new(why).color(RED).small());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                save = ui.add_enabled(why.is_none(), egui::Button::new(if kept { "Save tuning" } else { "Create tuning" })).clicked();
                if kept {
                    if self.showroom.tunings.sure {
                        delete = ui.button(egui::RichText::new("Delete for good").color(RED)).on_hover_text("The file is deleted from the disk").clicked();
                    } else if ui.button("Delete…").clicked() {
                        self.showroom.tunings.sure = true;
                    }
                }
            });
        });
        let Some(folder) = self.showroom.tunings.folder.clone() else { return };
        let done = if save {
            self.showroom.tunings.shelf.save(&folder, &one).map(|()| format!("Tuning \"{}\" saved", one.name))
        } else if delete {
            self.showroom.tunings.shelf.delete(&folder, &one.id).map(|()| format!("Tuning \"{}\" deleted", one.name))
        } else {
            if open {
                self.showroom.tunings.open = Some(one);
            }
            return;
        };
        match done {
            Ok(text) => self.say(text),
            Err(e) => {
                self.say_error(format!("The tuning was not changed: {e}"));
                self.showroom.tunings.open = Some(one);
            }
        }
    }
}

fn split(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect()
}

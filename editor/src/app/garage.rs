//! The vehicles screen: the file's fields on the right, the vehicle as the
//! game's own model in the middle, all of the game's vehicles below it.

use super::*;
use crate::brakes::{self, shape};
use crate::photo;
use crate::vehicles::{self, Garage};
use std::sync::Arc;
use vodka_view3d::{MeshInstance, Scene, Style};

/// What the middle of the screen shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Shown {
    Vehicle,
    /// The brakes of one wheel, the front or the rear.
    Brakes { front: bool },
}

/// What the screen remembers between frames.
pub struct Showroom {
    pub garage: Garage,
    pub view: View3d,
    /// Chosen among the game's vehicles to look at, not (yet) in the file.
    pub look_at: Option<String>,
    /// The model the camera was set up for.
    framed: Option<String>,
    kind: Option<usize>,
    search: String,
    pub shown: Shown,
    /// The rim the brakes are shown in, inches.
    pub rim: f32,
    spin: bool,
    with_rim: bool,
    /// The brakes on the screen, and what they were made for.
    made: Option<((String, bool, u32), Arc<[MeshInstance]>, u64)>,
}

impl Showroom {
    pub fn new(game: bool) -> Showroom {
        Showroom { garage: Garage::new(game), view: View3d::new(), look_at: None, framed: None, kind: None, search: String::new(), shown: Shown::Vehicle, rim: 19.0, spin: false, with_rim: true, made: None }
    }
}

/// The parts of a model so that its middle is above the origin and it stands
/// on the ground, its body in `paint`.
fn on_the_floor(model: &crate::propmodels::PropModel, shape: crate::propmodels::Shape, paint: [u8; 3]) -> Vec<MeshInstance> {
    let [x, y, z] = shape.middle;
    let mut parts: Vec<MeshInstance> = model.placed([-x, -y, shape.size[2] * 0.5 - z], 0.0).collect();
    vehicles::paint(&mut parts, &model.pieces, paint);
    parts
}

impl EditorApp {
    pub(super) fn vehicles_screen(&mut self, ui: &mut Ui) {
        let file = self.cur_vehicle.and_then(|i| self.store.as_ref()?.vehicles.get(i)).map(|d| d.data.model.trim().to_owned()).filter(|m| !m.is_empty());
        let shown = self.showroom.look_at.clone().or(file.clone());
        // A name being typed is not asked for letter by letter.
        let typed = self.showroom.look_at.is_none() && ui.ctx().text_edit_focused();
        self.showroom.garage.update(shown.as_deref().filter(|_| !typed), &ui.ctx().clone());

        egui::Panel::right("vehicle_form").resizable(true).default_size(390.0).size_range(320.0..=560.0).show(ui, |ui| self.vehicle_form(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            egui::Panel::bottom("vehicle_list").resizable(true).default_size(250.0).size_range(120.0..=520.0).show(ui, |ui| self.vehicle_browser(ui, file.as_deref()));
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| match self.showroom.shown {
                Shown::Vehicle => self.vehicle_view(ui, shown.as_deref(), file.as_deref()),
                Shown::Brakes { front } => self.brakes_view(ui, front),
            });
        });
    }

    /// The brakes of the vehicle in the file, in a plain rim.
    fn brakes_view(&mut self, ui: &mut Ui, front: bool) {
        let id = self.cur_vehicle.and_then(|i| self.store.as_ref()?.vehicles.get(i)).map(|d| d.data.brakes.clone()).unwrap_or_default();
        let room = &mut self.showroom;
        let (table, kit) = (brakes::table(), brakes::table().find(&id));
        let mut fit = false;
        egui::Panel::top("brakes_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Back to the vehicle").clicked() {
                    room.shown = Shown::Vehicle;
                    room.framed = None;
                }
                for (text, f) in [("Front", true), ("Rear", false)] {
                    if ui.selectable_label(front == f, text).clicked() {
                        room.shown = Shown::Brakes { front: f };
                        fit = true;
                    }
                }
                ui.separator();
                ui.add(egui::DragValue::new(&mut room.rim).range(13.0..=24.0).speed(0.1).fixed_decimals(0).suffix(" in rim"))
                    .on_hover_text("What fits depends on the wheel. The game's own wheel sizes are not known here.");
                ui.checkbox(&mut room.with_rim, "Rim").on_hover_text("A plain rim of ours, to see the brakes in their place");
                ui.checkbox(&mut room.spin, "Turn");
                match (kit, kit.and_then(|k| table.fit(k, brakes::rim_radius(room.rim)))) {
                    (None, _) => ui.label(egui::RichText::new("There are no brakes by this name").color(RED)),
                    (Some(_), None) => ui.label(egui::RichText::new("Too large for this rim").color(RED)),
                    (Some(_), Some(s)) if s < 0.995 => ui.label(egui::RichText::new(format!("Discs at {:.0} % to fit", s * 100.0)).color(AMBER)),
                    (Some(k), _) => ui.label(egui::RichText::new(&k.name).color(WEAK)),
                };
            });
        });
        let mut scene = Scene { hide_grid: true, ..Default::default() };
        let scale = kit.and_then(|k| table.fit(k, brakes::rim_radius(room.rim)));
        if let (Some(k), Some(scale)) = (kit, scale) {
            let want = (k.id.clone(), front, (scale * 1000.0) as u32);
            if room.made.as_ref().is_none_or(|m| m.0 != want) {
                // The view keeps a mesh until its version changes.
                let version = room.made.as_ref().map_or(1, |m| m.2 + 1);
                let mut parts = shape::instances(k, front, scale, 0, 0.0, 0.0);
                parts.iter_mut().for_each(|p| p.version = version);
                room.made = Some((want, parts.into(), version));
            }
            let angle = if room.spin { (ui.input(|i| i.time) * 1.6 % std::f64::consts::TAU) as f32 } else { 0.0 };
            if let Some((_, parts, version)) = &room.made {
                scene.meshes = parts.to_vec();
                for (m, spins) in scene.meshes.iter_mut().zip(shape::spins(parts)) {
                    shape::turn(m, if spins { angle } else { 0.0 }, 0.0);
                }
                if room.with_rim {
                    let mut w = shape::wheel(k, front, brakes::rim_radius(room.rim));
                    w.version = version << 16 | (room.rim * 10.0) as u64;
                    shape::turn(&mut w, angle, 0.0);
                    scene.meshes.push(w);
                }
            }
            if room.spin {
                ui.ctx().request_repaint();
            }
            if fit || room.framed.as_deref() != Some("brakes") {
                let aspect = ui.available_width().max(1.0) / ui.available_height().max(1.0);
                let c = &mut room.view.camera;
                (c.heading, c.pitch, c.fov_y) = (64.0, -10.0, 30.0);
                c.fit_points(photo::corners(&scene.meshes), aspect, 0.86);
                room.framed = Some("brakes".into());
            }
            room.view.pivot = Some([0.0; 3]);
        }
        room.view.show(ui, &scene);
    }

    /// The vehicle in three dimensions, with what is known of it.
    fn vehicle_view(&mut self, ui: &mut Ui, shown: Option<&str>, file: Option<&str>) {
        let own = |a: &str, b: &str| vehicles::model_key(a) == vehicles::model_key(b);
        let same = shown.zip(file).is_some_and(|(a, b)| own(a, b));
        let paint = self.cur_vehicle.filter(|_| same).and_then(|i| self.store.as_ref()?.vehicles.get(i)?.data.paint).unwrap_or(vehicles::WHITE);
        let room = &mut self.showroom;
        let model = shown.and_then(|n| Some((room.garage.models.get(n)?.clone(), room.garage.models.shape(n)?)));
        let listed = shown.and_then(|n| room.garage.of.list.as_ref().and_then(|l| l.find(n).map(|i| (l.kinds[l.all[i].kind].clone(), l.all[i].size))));
        let (mut fit, mut take, mut adopt) = (false, false, false);
        egui::Panel::top("vehicle_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let Some(n) = shown else {
                    ui.label(egui::RichText::new("Choose a vehicle below to look at it").color(WEAK));
                    return;
                };
                ui.label(egui::RichText::new(n).monospace());
                if let Some((kind, _)) = &listed {
                    ui.label(egui::RichText::new(kind).color(WEAK));
                }
                if let Some([w, l, h]) = model.as_ref().map(|m| m.1.size).or(listed.as_ref().map(|l| l.1)) {
                    ui.label(format!("{l:.2} x {w:.2} x {h:.2} m")).on_hover_text("Length, width and height");
                }
                let state = if let Some(e) = room.garage.of.error.as_deref().or(room.garage.models.error()) {
                    Some((RED, "No models", e.to_owned()))
                } else if room.garage.of.list.is_some() && listed.is_none() {
                    Some((RED, "Not a vehicle of the game", "The installed game has no vehicle by this name".into()))
                } else if model.is_none() && room.garage.busy() {
                    Some((AMBER, "Loading…", "The model is read from the installed game".into()))
                } else {
                    None
                };
                if let Some((c, text, tip)) = state {
                    ui.label(egui::RichText::new(text).color(c)).on_hover_text(tip);
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(same && model.is_some(), egui::Button::new("Take picture"))
                        .on_hover_text("Photographs the vehicle from this side for the shop, 512 x 512, in the paint chosen on the right. Tyres and trim are in our own greys: the game does not keep their colours in the model. Made of the game's own model: keep it for yourself.")
                        .on_disabled_hover_text("Only of the vehicle in the file, once its model is here")
                        .clicked()
                    {
                        take = true;
                    }
                    if ui.add_enabled(model.is_some(), egui::Button::new("Fit")).on_hover_text("The whole vehicle, from the front").clicked() {
                        fit = true;
                    }
                    if !same && ui.button("Use this vehicle").on_hover_text("Puts it into the file on the right, or into a new one").clicked() {
                        adopt = true;
                    }
                });
            });
        });
        let mut scene = Scene::default();
        if let Some((m, shape)) = &model {
            scene.meshes = on_the_floor(m, *shape, paint);
            let aspect = ui.available_width().max(1.0) / ui.available_height().max(1.0);
            if fit || room.framed.as_deref() != shown {
                let c = &mut room.view.camera;
                (c.heading, c.pitch, c.fov_y) = (photo::FRONT_QUARTER.heading, photo::FRONT_QUARTER.pitch, 35.0);
                c.fit_points(photo::corners(&scene.meshes), aspect, 0.86);
                room.framed = shown.map(str::to_owned);
            }
            room.view.pivot = Some([0.0, 0.0, shape.size[2] * 0.5]);
        }
        room.view.show(ui, &scene);
        if let (true, Some((m, shape))) = (take, &model) {
            self.photograph_vehicle(on_the_floor(m, *shape, paint));
        }
        if adopt {
            if let Some(n) = shown {
                self.use_vehicle(n, listed.map(|l| l.0));
            }
        }
    }

    /// Put a vehicle of the game into the open file, or a new one.
    fn use_vehicle(&mut self, model: &str, kind: Option<String>) {
        if self.cur_vehicle.is_none() {
            self.new_vehicle();
        }
        let Some(doc) = self.cur_vehicle_doc() else { return };
        doc.data.model = model.to_owned();
        if let (Some(k), true) = (kind, doc.data.category.trim().is_empty()) {
            doc.data.category = k.to_lowercase();
        }
        self.showroom.look_at = None;
    }

    /// A square picture for the shop from the side the view shows.
    fn photograph_vehicle(&mut self, meshes: Vec<MeshInstance>) {
        const SIDE: u32 = 512;
        let Some((i, dir)) = self.cur_vehicle.zip(self.store.as_ref().map(|s| s.vehicles_dir())) else { return };
        let mut camera = self.showroom.view.camera;
        camera.fov_y = photo::LENS;
        camera.fit_points(photo::corners(&meshes), 1.0, 0.86);
        let scene = Scene { meshes, hide_grid: true, ..Default::default() };
        let taken = photo::picture(&scene, &camera, &Style::default(), [SIDE; 2]).and_then(|img| {
            let id = self.store.as_ref().map_or(String::new(), |s| s.vehicles[i].data.id.clone());
            crate::store::save_picture(&img, &dir, &id)
        });
        match taken {
            Ok(name) => {
                self.pictures.remove(&dir.join(&name));
                if let Some(d) = self.cur_vehicle_doc() {
                    d.data.picture = name.clone();
                }
                self.say(format!("Picture {name} taken"));
            }
            Err(e) => self.say_error(format!("No picture: {e}")),
        }
    }

    /// All of the game's vehicles, in pictures.
    fn vehicle_browser(&mut self, ui: &mut Ui, file: Option<&str>) {
        let room = &mut self.showroom;
        // The panel keeps its height while there is little in it.
        ui.set_min_height(ui.available_height());
        ui.add_space(4.0);
        let Some(list) = &room.garage.of.list else {
            let (c, text) = match &room.garage.of.error {
                Some(e) => (RED, e.as_str()),
                None if room.garage.busy() => (AMBER, "Reading the list of the game's vehicles…"),
                None => (WEAK, "The list of the game's vehicles needs the installed game. It is off while the world is not loaded from it."),
            };
            ui.label(egui::RichText::new(text).color(c));
            return;
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("The game's vehicles").strong());
            let name = |k: Option<usize>| k.map_or("All kinds", |k| list.kinds[k].as_str());
            egui::ComboBox::from_id_salt("vehicle_kind").selected_text(name(room.kind)).height(420.0).show_ui(ui, |ui| {
                for k in std::iter::once(None).chain((0..list.kinds.len()).map(Some)) {
                    ui.selectable_value(&mut room.kind, k, name(k));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut room.search).hint_text("Model name or 0x number").desired_width(190.0))
                .on_hover_text("The game's files do not say what its vehicles are called. The whole name finds the one it belongs to.");
            if let Some(e) = &room.garage.of.sheet_error {
                ui.label(egui::RichText::new("No pictures").color(AMBER)).on_hover_text(e);
            }
        });
        let needle = room.search.trim().to_lowercase();
        let named = list.find(&needle);
        let rows: Vec<usize> = (0..list.all.len())
            .filter(|&i| room.kind.is_none_or(|k| list.all[i].kind == k))
            .filter(|&i| needle.is_empty() || named == Some(i) || list.all[i].name().contains(&needle))
            .collect();
        if rows.is_empty() {
            ui.label(egui::RichText::new("None. Only a whole model name, or a part of a number, finds something.").color(WEAK));
            return;
        }
        let [cw, ch] = vehicles::CELL.map(|v| v as f32 * 0.75);
        let in_file = file.and_then(|f| list.find(f));
        let looking = room.look_at.as_deref().and_then(|f| list.find(f));
        let mut pick = None;
        let gap = 6.0;
        let columns = (((ui.available_width() - 14.0 + gap) / (cw + gap)) as usize).max(1);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ch + gap, rows.len().div_ceil(columns), |ui, lines| {
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            for line in lines {
                ui.horizontal(|ui| {
                    for &i in rows.iter().skip(line * columns).take(columns) {
                        let v = &list.all[i];
                        let (rect, r) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click());
                        let p = ui.painter();
                        match room.garage.of.picture(i, list.all.len()) {
                            Some((t, part)) => {
                                p.image(t, rect, part, Color32::WHITE);
                            }
                            None => {
                                p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(44, 50, 58));
                            }
                        }
                        let [w, l, h] = v.size;
                        p.text(rect.left_bottom() + Vec2::new(5.0, -3.0), Align2::LEFT_BOTTOM, format!("{l:.1} m"), FontId::proportional(10.5), Color32::from_white_alpha(190));
                        let edge = if looking == Some(i) {
                            Some((2.0, ACCENT))
                        } else if in_file == Some(i) {
                            Some((2.0, GREEN))
                        } else {
                            r.hovered().then_some((1.0, Color32::WHITE))
                        };
                        if let Some((w, c)) = edge {
                            p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(w, c), StrokeKind::Inside);
                        }
                        let r = r.on_hover_text(format!("{}\n{}\n{l:.2} x {w:.2} x {h:.2} m", list.kinds[v.kind], v.name()));
                        if r.clicked() {
                            pick = Some(v.name());
                        }
                    }
                });
            }
        });
        if pick.is_some() {
            room.look_at = pick;
        }
    }

    fn vehicle_form(&mut self, ui: &mut Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(58, 47, 28))
            .stroke(Stroke::new(1.0, AMBER))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new("Saved for later: the mod does not deliver vehicles yet.").color(AMBER).strong());
                ui.label(egui::RichText::new("You can prepare the cars for the shop now; they are stored in vehicles\\ and will be used once the mod can deliver them.").small());
            });
        ui.add_space(8.0);
        let Some(i) = self.cur_vehicle else {
            ui.label(egui::RichText::new("No vehicle yet. Press New on the left, or choose one of the game below.").color(WEAK));
            return;
        };
        let ctx = ui.ctx().clone();
        let Some(dir) = self.store.as_ref().map(|s| s.vehicles_dir()) else { return };
        let Some(v) = self.store.as_ref().and_then(|s| s.vehicles.get(i)).map(|d| d.data.clone()) else { return };
        let file_name = self.store.as_ref().map(|s| s.vehicles[i].file_name()).unwrap_or_default();
        let pic_state = self.picture(&dir, &v.picture);
        let tex = if v.picture.trim().is_empty() { None } else { self.picture_texture(&ctx, &dir, &v.picture) };
        let mut v2 = v.clone();
        let mut pick = false;
        let issues = self.vehicle_issues(i);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Beside the labels.
            let wide = (ui.available_width() - 92.0).max(120.0);
            section(ui, "Vehicle", Some(&file_name));
            egui::Grid::new("veh_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut v2.name).desired_width(wide));
                ui.end_row();
                ui.label("ID").on_hover_text("Unique among the vehicle files. Letters, digits, '.', '_' and '-'.");
                ui.add(egui::TextEdit::singleline(&mut v2.id).desired_width(wide).font(egui::TextStyle::Monospace));
                ui.end_row();
                ui.label("Model").on_hover_text("The name of the game's vehicle model, or 0x and its number when the name is not known");
                ui.add(egui::TextEdit::singleline(&mut v2.model).desired_width(wide).font(egui::TextStyle::Monospace));
                ui.end_row();
                ui.label("Category");
                ui.add(egui::TextEdit::singleline(&mut v2.category).desired_width(wide).hint_text("e.g. compact, sports, van"));
                ui.end_row();
                ui.label("Paint").on_hover_text("Of the bodywork, here and in the picture. The mod will use it once it delivers vehicles.");
                ui.horizontal(|ui| {
                    let mut c = v2.paint.unwrap_or(vehicles::WHITE);
                    if ui.color_edit_button_srgb(&mut c).changed() {
                        v2.paint = Some(c);
                    }
                    match v2.paint {
                        Some([r, g, b]) => {
                            ui.label(egui::RichText::new(format!("#{r:02x}{g:02x}{b:02x}")).monospace());
                            if ui.small_button("Reset").on_hover_text("Leave the paint to the game").clicked() {
                                v2.paint = None;
                            }
                        }
                        None => {
                            ui.label(egui::RichText::new("The game's choice").color(WEAK));
                        }
                    }
                });
                ui.end_row();
                ui.label("Brakes").on_hover_text("The brakes it comes with. The mod cannot give them to a vehicle in the game yet.");
                ui.vertical(|ui| {
                    let table = brakes::table();
                    let now = table.find(&v2.brakes);
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("veh_brakes").width(wide - 70.0).selected_text(now.map_or(v2.brakes.clone(), |k| k.name.clone())).show_ui(ui, |ui| {
                            for k in &table.kits {
                                let text = if k.price > 0 { format!("{}   ${}", k.name, k.price) } else { k.name.clone() };
                                if ui.selectable_label(now.is_some_and(|n| n.id == k.id), text).clicked() {
                                    v2.brakes = if k.id == brakes::STOCK { String::new() } else { k.id.clone() };
                                }
                            }
                        });
                        if ui.button("Look").on_hover_text("Shows them in the middle").clicked() {
                            self.showroom.shown = Shown::Brakes { front: true };
                        }
                    });
                    if let Some(k) = now {
                        ui.label(egui::RichText::new(&k.description).color(WEAK).small());
                        let first: Vec<_> = k.needs.iter().filter_map(|n| table.find(n)).map(|n| n.name.as_str()).collect();
                        if !first.is_empty() {
                            ui.label(egui::RichText::new(format!("Needs: {}", first.join(", "))).color(WEAK).small());
                        }
                    }
                });
                ui.end_row();
                ui.label("For sale");
                toggle(ui, &mut v2.for_sale);
                ui.end_row();
                ui.label("Price");
                ui.vertical(|ui| {
                    ui.add(egui::DragValue::new(&mut v2.price).range(0..=10_000_000).speed(10.0).prefix("$ "));
                    if v2.price > POCKET_LIMIT {
                        ui.label(egui::RichText::new("Over the pocket limit: the pocket holds at most $20,000 and must hold more than the price.").color(RED).small());
                    }
                });
                ui.end_row();
                ui.label("Description");
                ui.add(egui::TextEdit::multiline(&mut v2.description).desired_rows(2).desired_width(wide));
                ui.end_row();
                ui.label("Picture");
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut v2.picture).desired_width(wide - 80.0).hint_text("file beside the json"));
                        if ui.button("Choose...").clicked() {
                            pick = true;
                        }
                    });
                    picture_preview(ui, tex.as_ref(), pic_state, &v2.picture);
                });
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Checks").strong());
            if issues.is_empty() {
                ui.label(egui::RichText::new("No problems found").color(GREEN));
            } else {
                issues_list(ui, &issues);
            }
        });
        if pick {
            if let Some(src) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_file() {
                match import_picture(&src, &dir) {
                    Ok(name) => {
                        v2.picture = name.clone();
                        self.pictures.remove(&dir.join(&name));
                    }
                    Err(e) => self.say_error(format!("Picture not added: {e}")),
                }
            }
        }
        if v2 != v {
            if let Some(s) = self.store.as_mut() {
                s.vehicles[i].data = v2;
            }
        }
    }
}

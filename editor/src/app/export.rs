//! "Export...": a package of one or more properties, its version, and what it
//! needs. What went out is remembered in [`crate::made`].

use super::*;
use crate::made::{self, Made};
use crate::package::v2::Meta;

#[derive(Default)]
pub(super) struct Export {
    pub open: bool,
    /// The project's folder that `all` was read from.
    folder: PathBuf,
    all: Vec<Made>,
    /// Why `all` could not be read: then nothing is written over it.
    unreadable: Option<String>,
    pub draft: Made,
    /// Only the ticked properties, as a change to the version that went out last.
    change: bool,
    pub need: (String, String),
    clash: String,
    /// What came of it (true: nothing).
    said: Option<(String, bool)>,
    notes: Vec<String>,
    written: Option<PathBuf>,
}

impl Export {
    /// The package as it would go out.
    fn ready(&self) -> Made {
        let mut m = self.draft.clone();
        m.meta.base = self.draft.last.clone().filter(|_| self.change).map(|v| (m.meta.id.clone(), v));
        m
    }

    fn take(&mut self, mut made: Made) {
        if made.last.as_ref() == Some(&made.meta.version) {
            made.meta.version = made::next(&made.meta.version);
        }
        (self.draft, self.change, self.said, self.written) = (made, false, None, None);
        self.notes.clear();
    }
}

impl EditorApp {
    /// Opens the window with the package the open property is in, else a new one.
    pub(super) fn open_export(&mut self) {
        let (Some(store), Some(doc)) = (self.store.as_ref(), self.cur.and_then(|c| self.store.as_ref()?.premises.get(c))) else { return };
        let e = &mut self.export;
        (e.open, e.folder) = (true, store.folder.clone());
        (e.all, e.unreadable) = match made::load(&store.folder) {
            Ok(all) => (all, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let known = e.all.iter().find(|m| m.has(&doc.data.id)).cloned();
        let new = || Made { meta: Meta::for_property(&doc.data, &self.creator), properties: vec![doc.data.id.clone()], last: None };
        e.take(known.unwrap_or_else(new));
    }

    /// Writes the package and remembers it.
    pub(super) fn export_to(&mut self, path: &Path) {
        let Some(store) = self.store.as_ref() else { return };
        let e = &mut self.export;
        let made = e.ready();
        e.notes.clear();
        let place =
            |id: &String| store.premises.iter().position(|d| d.data.id.eq_ignore_ascii_case(id)).ok_or_else(|| format!("{id} is not in this project any more"));
        let done = made
            .wrong()
            .map_or(Ok(()), Err)
            .and_then(|()| made.properties.iter().map(place).collect::<Result<Vec<_>, _>>())
            .and_then(|at| crate::package::export(store, &at, path, &made.meta, &self.lib, &self.caps));
        let sum = match done {
            Ok(s) => s,
            Err(why) => {
                e.said = Some((why, true));
                return;
            }
        };
        let many = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let parts = [(sum.pictures, "picture"), (sum.doors, "door plan"), (sum.transitions, "entrance")];
        let parts: String = parts.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!(", {}", many(*n, what))).collect();
        let what = if sum.properties == 1 { "1 property".into() } else { format!("{} properties", sum.properties) };
        let text = format!("{} {} is written: {what}{parts}, {} KB", made.meta.id, made.meta.version, sum.bytes.div_ceil(1024));
        e.notes = sum.notes;
        e.written = Some(path.to_path_buf());
        e.said = Some((text.clone(), false));
        if e.unreadable.is_none() {
            made::went_out(&mut e.all, &made);
            e.draft.last = Some(made.meta.version.clone());
            e.change = false;
            if let Err(why) = made::save(&e.folder, &e.all) {
                e.said = Some((format!("The package is written, but its version could not be remembered: {why}"), true));
            }
        }
        self.creator = made.meta.creator;
        self.say(text);
    }

    pub(super) fn export_window(&mut self, ctx: &egui::Context) {
        if !self.export.open {
            return;
        }
        let Some(store) = self.store.as_ref().filter(|s| s.folder == self.export.folder) else {
            self.export.open = false;
            return;
        };
        let properties: Vec<(String, String)> = store.premises.iter().map(|d| (d.data.id.clone(), d.data.name.clone())).collect();
        let open_one = self.cur.and_then(|c| store.premises.get(c)).map(|d| &d.data);
        let installed = self.packages.known();
        let creator = &self.creator;
        let e = &mut self.export;
        let (mut open, mut write, mut put_in) = (true, false, false);
        egui::Window::new("Export a package")
            .id(egui::Id::unique("export"))
            .default_pos([270.0, 90.0])
            .default_width(430.0)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(why) = &e.unreadable {
                    ui.label(egui::RichText::new(format!("What went out before is not known, and this will not be remembered: {why}")).color(AMBER).small());
                }
                if !e.all.is_empty() {
                    let mut take = None;
                    ui.horizontal(|ui| {
                        ui.label("Package");
                        let now = if e.draft.last.is_some() { e.draft.meta.id.as_str() } else { "a new one" };
                        egui::ComboBox::from_id_salt("made").width(250.0).selected_text(now).show_ui(ui, |ui| {
                            for m in &e.all {
                                if ui
                                    .selectable_label(e.draft.meta.id == m.meta.id, format!("{}  {}", m.meta.id, m.last.as_deref().unwrap_or_default()))
                                    .clicked()
                                {
                                    take = Some(m.clone());
                                }
                            }
                            if let Some(p) = open_one {
                                if ui.selectable_label(e.draft.last.is_none(), "a new one").clicked() {
                                    take = Some(Made { meta: Meta::for_property(p, creator), properties: vec![p.id.clone()], last: None });
                                }
                            }
                        });
                    });
                    take.into_iter().for_each(|m| e.take(m));
                }
                let wide = |text| egui::TextEdit::singleline(text).desired_width(300.0);
                egui::Grid::new("package").num_columns(2).show(ui, |ui| {
                    let m = &mut e.draft.meta;
                    ui.label("Name");
                    ui.add(wide(&mut m.name));
                    ui.end_row();
                    ui.label("ID").on_hover_text("Stays the same in every version: by it the mod knows what to update");
                    ui.add_enabled(e.draft.last.is_none(), wide(&mut m.id))
                        .on_disabled_hover_text("It went out under this ID. Another ID is another package: choose \"a new one\"");
                    ui.end_row();
                    ui.label("Version");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut m.version).desired_width(80.0));
                        if let Some(last) = &e.draft.last {
                            ui.label(egui::RichText::new(format!("{last} went out last")).color(WEAK).small());
                        }
                    });
                    ui.end_row();
                    ui.label("Creator");
                    ui.add(wide(&mut m.creator));
                    ui.end_row();
                    ui.label("Description");
                    ui.add(egui::TextEdit::multiline(&mut m.description).desired_rows(2).desired_width(300.0));
                    ui.end_row();
                });
                ui.separator();
                ui.label("Properties in it");
                egui::ScrollArea::vertical().id_salt("package properties").max_height(120.0).show(ui, |ui| {
                    for (id, name) in &properties {
                        let mut on = e.draft.has(id);
                        if ui.checkbox(&mut on, format!("{name}  ({id})")).changed() {
                            e.draft.properties.retain(|p| !p.eq_ignore_ascii_case(id));
                            if on {
                                e.draft.properties.push(id.clone());
                            }
                        }
                    }
                    let gone = |p: &String| !properties.iter().any(|(id, _)| id.eq_ignore_ascii_case(p));
                    let mut drop = None;
                    for p in e.draft.properties.iter().filter(|p| gone(p)) {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("{p} is not in this project any more")).color(RED));
                            if ui.small_button("Leave it out").clicked() {
                                drop = Some(p.clone());
                            }
                        });
                    }
                    if let Some(d) = drop {
                        e.draft.properties.retain(|p| *p != d);
                    }
                });
                if let Some(last) = &e.draft.last {
                    ui.checkbox(&mut e.change, format!("Only these, as a change to {last}"))
                        .on_hover_text("A smaller file for those who have that version. Everything else of it stays as it is. Put in through \"Packages\"");
                }
                ui.separator();
                let m = &mut e.draft.meta;
                let mut known: Vec<(String, String)> = e
                    .all
                    .iter()
                    .filter_map(|o| Some((o.meta.id.clone(), o.last.clone()?)))
                    .chain(installed)
                    .filter(|(id, _)| !id.eq_ignore_ascii_case(&m.id))
                    .collect();
                known.sort();
                known.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
                let pick = |ui: &mut Ui, salt: &str| {
                    let mut got = None;
                    ui.add_enabled_ui(!known.is_empty(), |ui| {
                        egui::ComboBox::from_id_salt(salt)
                            .width(24.0)
                            .selected_text("")
                            .show_ui(ui, |ui| {
                                for k in &known {
                                    if ui.selectable_label(false, format!("{}  {}", k.0, k.1)).clicked() {
                                        got = Some(k.clone());
                                    }
                                }
                            })
                            .response
                            .on_hover_text("Packages of this project and those in the mod's folder");
                    });
                    got
                };
                ui.label("Needs these packages").on_hover_text("Without them, or with an older version, the mod does not take this one and says why");
                let mut out = None;
                for (n, (id, v)) in m.dependencies.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(if v.is_empty() { id.clone() } else { format!("{id}, {v} or newer") });
                        out = ui.small_button("Remove").clicked().then_some(n).or(out);
                    });
                }
                out.into_iter().for_each(|n| drop(m.dependencies.remove(n)));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.need.0).desired_width(190.0).hint_text("package ID"));
                    ui.add(egui::TextEdit::singleline(&mut e.need.1).desired_width(70.0).hint_text("any version"));
                    if let Some(k) = pick(ui, "known needs") {
                        e.need = k;
                    }
                    let fine = crate::package::v2::package_id_is_valid(&e.need.0) && (e.need.1.is_empty() || made::version_is_valid(&e.need.1));
                    if ui.add_enabled(fine, egui::Button::new("Needs it")).clicked() {
                        m.dependencies.retain(|(id, _)| !id.eq_ignore_ascii_case(&e.need.0));
                        m.dependencies.push(std::mem::take(&mut e.need));
                    }
                });
                ui.label("Does not go with").on_hover_text("The mod takes only one of the two");
                let mut out = None;
                for (n, id) in m.conflicts.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(id);
                        out = ui.small_button("Remove").clicked().then_some(n).or(out);
                    });
                }
                out.into_iter().for_each(|n| drop(m.conflicts.remove(n)));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.clash).desired_width(190.0).hint_text("package ID"));
                    if let Some(k) = pick(ui, "known clashes") {
                        e.clash = k.0;
                    }
                    if ui.add_enabled(crate::package::v2::package_id_is_valid(&e.clash), egui::Button::new("Refuses it")).clicked() {
                        m.conflicts.retain(|id| !id.eq_ignore_ascii_case(&e.clash));
                        m.conflicts.push(std::mem::take(&mut e.clash));
                    }
                });
                ui.separator();
                let ready = e.ready();
                // Right after it went out the same version is no mistake yet.
                let just_out = e.written.is_some() && ready.last.as_ref() == Some(&ready.meta.version);
                let wrong = ready.wrong();
                if !just_out {
                    for n in ready.notes(&e.all) {
                        ui.label(egui::RichText::new(n).color(AMBER).small());
                    }
                    if let Some(w) = &wrong {
                        ui.label(egui::RichText::new(w).color(RED).small());
                    }
                }
                ui.horizontal(|ui| {
                    write = ui.add_enabled(wrong.is_none(), egui::Button::new("Write the file...")).clicked();
                    if e.written.is_some() {
                        put_in = ui.button("Look at it in \"Packages\"").on_hover_text("From there it can be put into the mod's folder").clicked();
                    }
                });
                if let Some((text, bad)) = &e.said {
                    ui.label(egui::RichText::new(text).color(if *bad { RED } else { GREEN }));
                }
                for n in &e.notes {
                    ui.label(egui::RichText::new(n).color(AMBER).small());
                }
            });
        self.export.open = open;
        if write {
            let name = format!("{}-{}.mmgta", self.export.draft.meta.id, self.export.draft.meta.version);
            if let Some(path) = rfd::FileDialog::new().add_filter("MapMaster package", &["mmgta", "vodka"]).set_file_name(name).save_file() {
                self.export_to(&path);
            }
        }
        if let Some(file) = self.export.written.clone().filter(|_| put_in) {
            if !self.packages.open {
                self.toggle_packages(ctx);
            }
            self.packages.look_at(&file);
            self.export.open = false;
        }
    }
}

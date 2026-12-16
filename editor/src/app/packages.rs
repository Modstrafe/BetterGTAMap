//! "Packages": what is in the folder the mod reads, and putting packages in,
//! off, on, back and out. What is done is in [`crate::installed`].

use super::*;
use crate::installed::{Contents, Kind, Manager, Offer, Overview, Package, State, Why};
use crate::places;
use std::sync::mpsc;

#[derive(Default)]
pub(super) struct Screen {
    pub open: bool,
    manager: Option<Manager>,
    all: Overview,
    /// The file that is chosen in the list.
    chosen: Option<String>,
    /// A package from a file, looked at before it is put in.
    offer: Option<Offer>,
    /// What was done last, or why it was not (true).
    said: Option<(String, bool)>,
    /// Folders of the mod being looked for, and those found.
    search: Option<mpsc::Receiver<Vec<PathBuf>>>,
    found: Option<Vec<PathBuf>>,
    folder_text: String,
    /// "Remove" was pressed once, for this file.
    sure: Option<String>,
    /// Names, sizes and times of the files that are shown.
    seen: u64,
    looked: Option<Instant>,
}

enum Do {
    Switch(String, bool),
    Remove(String),
    Back(usize),
    Discard(usize),
    Install { on: bool },
    Pick,
    Folder(PathBuf),
}

/// Changes when a file in the folder does.
fn signature(dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut sum = 0u64;
    for d in [dir.to_path_buf(), dir.join("disabled"), dir.join(".manager").join("kept")] {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let mut h = std::hash::DefaultHasher::new();
            e.path().hash(&mut h);
            if let Ok(m) = e.metadata().as_ref().map(|m| (m.is_file(), m.len(), m.modified().ok())) {
                if m.0 {
                    m.hash(&mut h);
                    sum = sum.wrapping_add(h.finish());
                }
            }
        }
    }
    sum
}

fn color(state: State) -> Color32 {
    match state {
        State::On => GREEN,
        State::Off | State::Older => WEAK,
        State::Damaged | State::BadContent | State::IdTaken | State::Incompatible => RED,
        _ => AMBER,
    }
}

impl Screen {
    /// Opens a folder of the mod and reads what is in it.
    pub fn open_folder(&mut self, folder: &Path) -> bool {
        self.offer = None;
        self.chosen = None;
        match Manager::open(folder) {
            Ok((m, said)) => {
                self.said = said.map(|s| (s, false));
                self.folder_text = folder.display().to_string();
                self.manager = Some(m);
                self.refresh();
                true
            }
            Err(e) => {
                self.manager = None;
                self.all = Overview::default();
                self.said = Some((e, true));
                false
            }
        }
    }

    fn refresh(&mut self) {
        let Some(m) = &self.manager else { return };
        self.seen = signature(&m.packages());
        self.looked = Some(Instant::now());
        self.all = m.overview();
        let there = |f: &String| self.all.packages.iter().any(|p| p.file == *f);
        if !self.chosen.as_ref().is_some_and(there) {
            self.chosen = self.all.packages.first().map(|p| p.file.clone());
        }
    }

    /// The packages in the mod's folder that can be read, with their versions.
    pub fn known(&self) -> Vec<(String, String)> {
        self.all.packages.iter().filter(|p| p.contents.is_some() && !p.id().is_empty()).map(|p| (p.id().to_string(), p.version().to_string())).collect()
    }

    /// Looks at a package before it is put in.
    pub fn look_at(&mut self, file: &Path) {
        let Some(m) = &self.manager else { return };
        self.sure = None;
        match m.offer(file) {
            Ok(o) => {
                self.said = None;
                self.offer = Some(o);
            }
            Err(e) => {
                self.offer = None;
                self.said = Some((format!("Not put in: {e}."), true));
            }
        }
    }

    fn look_for_the_mod(&mut self, ctx: &egui::Context) {
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        self.found = None;
        self.search = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(places::mod_folders(&places::search_roots()));
            ctx.request_repaint();
        });
    }

    /// True while the folder of the mod is being looked for.
    pub fn busy(&self) -> bool {
        self.search.is_some()
    }

    fn act(&mut self, what: Do) {
        let Some(m) = &self.manager else { return };
        self.sure = None;
        let done = match what {
            Do::Switch(file, on) => m.switch(&file, on).map(|to| {
                let now = if on { "on" } else { "off" };
                self.chosen = Some(to);
                format!("Switched {now}. The mod reads this {}.", self.all.switches.when())
            }),
            Do::Remove(file) => m.remove(&file).map(|_| format!("{file} is out. It is kept under \"Removed\" and can be put back.")),
            Do::Back(i) => match self.all.kept.get(i) {
                Some(k) => m.put_back(k),
                None => return,
            },
            Do::Discard(i) => match self.all.kept.get(i) {
                Some(k) => m.discard(k).map(|_| format!("{} is deleted for good.", k.file)),
                None => return,
            },
            Do::Install { on } => match self.offer.take() {
                Some(o) => match m.install(&o, on) {
                    Ok(said) => {
                        let id = o.contents.manifest.id;
                        self.refresh();
                        self.chosen = self.all.packages.iter().find(|p| p.id() == id && p.on == on).map(|p| p.file.clone());
                        Ok(format!("{said} The mod reads it {}.", self.all.switches.when()))
                    }
                    Err(e) => Err(e),
                },
                None => return,
            },
            Do::Pick | Do::Folder(_) => return,
        };
        self.said = Some(match done {
            Ok(s) => (s, false),
            Err(e) => (e, true),
        });
        self.refresh();
    }
}

impl EditorApp {
    /// "Packages" in the bar at the top.
    pub(super) fn toggle_packages(&mut self, ctx: &egui::Context) {
        self.packages.open = !self.packages.open;
        if !self.packages.open || self.packages.manager.is_some() {
            return;
        }
        // The folder used last; the open one when it is the mod's; or any that
        // can be found.
        let open = self.store.as_ref().map(|s| s.folder.clone()).filter(|f| f.join("shop.json").is_file() || f.join("packages").is_dir());
        match self.settings.packages_folder.clone().filter(|f| f.is_dir()).or(open) {
            Some(f) => {
                self.packages.open_folder(&f);
            }
            None => self.packages.look_for_the_mod(ctx),
        }
    }

    pub(super) fn packages_screen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let s = &mut self.packages;
        if let Some(found) = s.search.as_ref().and_then(|r| r.try_recv().ok()) {
            s.search = None;
            if let [one] = &found[..] {
                s.open_folder(&one.clone());
            }
            s.found = Some(found);
        }
        // Changed by something else, the folder is read again.
        if let Some(m) = s.manager.as_ref().filter(|_| s.looked.is_none_or(|t| t.elapsed() > Duration::from_secs(2))) {
            if signature(&m.packages()) != s.seen {
                s.refresh();
            }
            s.looked = Some(Instant::now());
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        if let Some(file) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            s.look_at(&file);
        }

        let mut what: Option<Do> = None;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading("Packages");
            ui.label(egui::RichText::new(format!("what the mod reads {}", s.all.switches.when())).color(WEAK));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Back to the editor").clicked() {
                    s.open = false;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label("Folder of the mod");
            let wide = (ui.available_width() - 290.0).max(160.0);
            let r = ui.add(egui::TextEdit::singleline(&mut s.folder_text).desired_width(wide).hint_text("...\\mods\\VodkaShop"));
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                what = Some(Do::Folder(PathBuf::from(s.folder_text.trim())));
            }
            if ui.button("Choose...").on_hover_text("The folder of the mod, the mods folder, or the folder with vodka.exe").clicked() {
                if let Some(f) = rfd::FileDialog::new().pick_folder() {
                    what = Some(Do::Folder(f));
                }
            }
            if ui.add_enabled(!s.busy(), egui::Button::new("Find")).on_hover_text("Looks for vodka.exe and larp.exe on the drives of this computer").clicked() {
                s.look_for_the_mod(&ctx);
            }
            if ui
                .add_enabled(s.manager.is_some(), egui::Button::new("Install..."))
                .on_hover_text("Choose a .mmgta or .vodka file. You see what is in it first.")
                .clicked()
            {
                what = Some(Do::Pick);
            }
        });
        if let Some((text, error)) = &s.said {
            ui.label(egui::RichText::new(text).color(if *error { RED } else { GREEN }));
        }
        for w in &s.all.warnings {
            ui.label(egui::RichText::new(w).color(AMBER).small());
        }
        ui.separator();
        if s.manager.is_none() {
            no_folder(ui, s, &mut what);
        } else {
            let gap = ui.spacing().item_spacing.x;
            let (left, right) = {
                let r = ui.available_rect_before_wrap();
                let w = (r.width() * 0.42).clamp(280.0, 520.0);
                (Rect::from_min_size(r.min, Vec2::new(w, r.height())), Rect::from_min_max(Pos2::new(r.min.x + w + 2.0 * gap, r.min.y), r.max))
            };
            ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| list(ui, s, &mut what));
            ui.painter().vline(left.right() + gap, left.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
                egui::ScrollArea::vertical().id_salt("package").auto_shrink([false, false]).show(ui, |ui| {
                    if s.offer.is_some() {
                        offer(ui, s, &mut what);
                    } else {
                        details(ui, s, &mut what);
                    }
                });
            });
        }
        match what {
            None => {}
            Some(Do::Pick) => {
                if let Some(f) = rfd::FileDialog::new().add_filter("MapMaster package", &["mmgta", "vodka"]).pick_file() {
                    self.packages.look_at(&f);
                }
            }
            Some(Do::Folder(f)) => {
                let f = places::mod_folder_of(&f);
                if self.packages.open_folder(&f) {
                    self.settings.packages_folder = Some(f);
                    if let Err(e) = self.settings.save() {
                        self.say_error(format!("Could not save the settings: {e}"));
                    }
                }
            }
            Some(w) => self.packages.act(w),
        }
    }
}

/// No folder is open: what was found, or what to do.
fn no_folder(ui: &mut Ui, s: &Screen, what: &mut Option<Do>) {
    ui.add_space(20.0);
    if s.busy() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Looking for the mod on this computer...");
        });
        return;
    }
    match s.found.as_deref() {
        Some([]) => {
            ui.label("The mod was not found on this computer.");
            ui.label(egui::RichText::new("Press \"Choose...\" and show the folder with vodka.exe or larp.exe, or the mod's own folder in mods\\. If the Runtime is not installed yet, MapMasterSetup.exe does it.").color(WEAK));
        }
        Some(many) => {
            ui.label("The mod is there more than once. Which one?");
            for f in many {
                if ui.button(f.display().to_string()).clicked() {
                    *what = Some(Do::Folder(f.clone()));
                }
            }
        }
        None => {
            ui.label("Choose the folder of the mod, or press \"Find\".");
        }
    }
}

fn row(ui: &mut Ui, selected: bool, title: &str, sub: &str, state: &str, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, title));
    let p = ui.painter();
    let bg = if selected {
        Color32::from_rgb(40, 74, 71)
    } else if resp.hovered() {
        Color32::from_rgb(40, 44, 52)
    } else {
        Color32::TRANSPARENT
    };
    p.rect_filled(rect, CornerRadius::same(5), bg);
    let text = p.layout_no_wrap(state.to_owned(), FontId::proportional(11.5), color);
    let pill = Rect::from_min_size(Pos2::new(rect.right() - text.size().x - 22.0, rect.center().y - 10.0), Vec2::new(text.size().x + 14.0, 20.0));
    p.rect_filled(pill, CornerRadius::same(10), color.gamma_multiply(0.22));
    p.galley(pill.center() - text.size() / 2.0, text, color);
    let tp = p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(pill.left() - 8.0, rect.bottom())));
    tp.text(Pos2::new(rect.left() + 10.0, rect.top() + 4.0), Align2::LEFT_TOP, title, FontId::proportional(14.0), Color32::from_rgb(228, 232, 238));
    tp.text(Pos2::new(rect.left() + 10.0, rect.top() + 23.0), Align2::LEFT_TOP, sub, FontId::proportional(11.5), WEAK);
    resp
}

fn list(ui: &mut Ui, s: &mut Screen, what: &mut Option<Do>) {
    egui::ScrollArea::vertical().id_salt("packages").auto_shrink([false, false]).show(ui, |ui| {
        if s.all.packages.is_empty() {
            ui.add_space(8.0);
            ui.label("No packages yet.");
            ui.label(egui::RichText::new("\"Install...\" puts one in. You can also drop a file on this window.").color(WEAK));
        }
        let mut choose = None;
        for p in &s.all.packages {
            let sub = match &p.contents {
                Some(c) => format!("{}  by {}", c.manifest.version, c.manifest.creator),
                None => p.file.clone(),
            };
            let on = s.offer.is_none() && s.chosen.as_deref() == Some(&p.file);
            let r = row(ui, on, p.name(), &sub, p.state.label(), color(p.state));
            let r = if p.reason.is_empty() { r } else { r.on_hover_text(&p.reason) };
            if r.clicked() {
                choose = Some(p.file.clone());
            }
        }
        if let Some(f) = choose {
            (s.chosen, s.offer, s.sure) = (Some(f), None, None);
        }
        if s.all.removed().next().is_none() {
            return;
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new("Removed").strong());
        ui.label(egui::RichText::new("Kept on this computer; the mod does not see them.").color(WEAK).small());
        for (i, k) in s.all.kept.iter().enumerate().filter(|(_, k)| k.why != Why::Replaced) {
            ui.horizontal(|ui| {
                if ui.button("Put back").clicked() {
                    *what = Some(Do::Back(i));
                }
                if ui.button("Delete").on_hover_text("For good").clicked() {
                    *what = Some(Do::Discard(i));
                }
                let name = if k.id().is_empty() { k.file.clone() } else { format!("{} {}", k.id(), k.version()) };
                ui.add(egui::Label::new(name).truncate()).on_hover_text(&k.file);
            });
        }
    });
}

/// What is in a package, the same before and after it is put in.
fn contents(ui: &mut Ui, c: &Contents) {
    let m = &c.manifest;
    if !m.description.is_empty() {
        ui.label(&m.description);
    }
    egui::Grid::new("contents").num_columns(2).spacing([12.0, 5.0]).show(ui, |ui| {
        let mut line = |what: &str, value: String| {
            ui.label(egui::RichText::new(what).color(WEAK));
            ui.add(egui::Label::new(value).wrap());
            ui.end_row();
        };
        line("Version", m.version.clone());
        line("Creator", m.creator.clone());
        line("ID", m.id.clone());
        if !m.dependencies.is_empty() {
            let list: Vec<String> = m.dependencies.iter().map(|(id, v)| format!("{id} {v}").trim_end().to_string()).collect();
            line("Needs", list.join(", "));
        }
        line(
            "Holds",
            format!("{} propert{}, {} picture(s), {} door plan(s)", c.properties.len(), if c.properties.len() == 1 { "y" } else { "ies" }, c.pictures, c.doors),
        );
    });
    for p in &c.properties {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(&p.name);
            ui.label(egui::RichText::new(&p.id).color(WEAK).small());
            if !p.for_sale {
                ui.label(egui::RichText::new("not for sale").color(WEAK).small());
            }
        });
    }
    for n in &c.notes {
        ui.label(egui::RichText::new(n).color(AMBER).small());
    }
}

fn verdict(ui: &mut Ui, state: State, text: &str) {
    let color = color(state);
    egui::Frame::new().fill(color.gamma_multiply(0.12)).stroke(Stroke::new(1.0, color)).corner_radius(CornerRadius::same(6)).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(text).color(color));
    });
}

/// The package that is about to be put in.
fn offer(ui: &mut Ui, s: &mut Screen, what: &mut Option<Do>) {
    let Some(o) = &s.offer else { return };
    let m = &o.contents.manifest;
    ui.heading(if m.name.is_empty() { &m.id } else { &m.name });
    ui.label(egui::RichText::new(o.file.display().to_string()).color(WEAK).small());
    ui.add_space(4.0);
    let (button, about) = match &o.kind {
        Kind::New => ("Install", "It is not installed yet.".to_string()),
        Kind::Newer { from } => ("Update", format!("It is newer than the installed version {from}, which will be kept.")),
        Kind::Older { from } => ("Go back to it", format!("It is OLDER than the installed version {from}, which will be kept.")),
        Kind::SameVersion => ("Replace", "The same version is installed with other content. It will be kept.".to_string()),
        Kind::TheSame => ("Installed", "This very file is installed already.".to_string()),
    };
    ui.label(about);
    if let Some(v) = &o.change_to {
        ui.label(format!("The file holds only changes; they are put into the installed version {v}."));
    }
    match o.state {
        State::On => verdict(ui, o.state, "Checked: nothing in it is damaged, and the mod will take it."),
        _ => verdict(ui, o.state, &format!("{}. {}", o.state.label(), o.reason)),
    }
    for other in &o.others {
        ui.label(egui::RichText::new(other).color(AMBER));
    }
    ui.add_space(4.0);
    let mut cancel = false;
    ui.horizontal(|ui| {
        let fresh = o.kind != Kind::TheSame;
        if ui.add_enabled(fresh && o.state == State::On, egui::Button::new(button)).clicked() {
            *what = Some(Do::Install { on: true });
        }
        if ui.add_enabled(fresh, egui::Button::new("Install switched off")).on_hover_text("It lies in the disabled folder until you switch it on").clicked() {
            *what = Some(Do::Install { on: false });
        }
        cancel = ui.button("Cancel").clicked();
    });
    ui.separator();
    contents(ui, &o.contents);
    if cancel {
        s.offer = None;
    }
}

fn details(ui: &mut Ui, s: &mut Screen, what: &mut Option<Do>) {
    let Some(p) = s.chosen.as_ref().and_then(|f| s.all.packages.iter().find(|p| p.file == *f)) else { return };
    ui.heading(p.name());
    ui.label(egui::RichText::new(format!("{}  ·  {} KB", p.file.replace('/', "\\"), p.size.div_ceil(1024))).color(WEAK).small());
    ui.add_space(4.0);
    verdict(ui, p.state, &standing(p));
    ui.add_space(4.0);
    let mut sure = s.sure.clone();
    ui.horizontal(|ui| {
        if ui.button(if p.on { "Switch off" } else { "Switch on" }).clicked() {
            *what = Some(Do::Switch(p.file.clone(), !p.on));
        }
        if ui.button("Remove").clicked() {
            sure = Some(p.file.clone());
        }
    });
    if s.sure.as_deref() == Some(&p.file) {
        let others = s.manager.as_ref().map(|m| m.without(&p.file)).unwrap_or_default();
        ui.label("Take it out of the mod's folder? What the player bought from it stays in the ownership record, so putting it back gives it back.");
        others.iter().for_each(|o| {
            ui.label(egui::RichText::new(o).color(AMBER));
        });
        ui.horizontal(|ui| {
            if ui.button("Yes, take it out").clicked() {
                *what = Some(Do::Remove(p.file.clone()));
            }
            if ui.button("No").clicked() {
                sure = None;
            }
        });
    }
    ui.separator();
    if let Some(c) = &p.contents {
        contents(ui, c);
    }
    if let Some(told) = &p.last_run {
        let when = if s.all.last_run.is_empty() { String::new() } else { format!(" ({})", s.all.last_run) };
        ui.label(egui::RichText::new(format!("When it read them last{when} the mod said: {told}")).color(WEAK).small());
    }
    if s.all.older(p.id()).next().is_some() {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Other versions that are kept").strong());
        for (i, k) in s.all.kept.iter().enumerate().filter(|(_, k)| !p.id().is_empty() && k.why == Why::Replaced && k.id() == p.id()) {
            ui.horizontal(|ui| {
                if ui.button(format!("Roll back to {}", k.version())).clicked() {
                    *what = Some(Do::Back(i));
                }
                if ui.button("Delete").on_hover_text("For good").clicked() {
                    *what = Some(Do::Discard(i));
                }
            });
        }
    }
    s.sure = sure;
}

/// What the mod will do with it, in a sentence.
fn standing(p: &Package) -> String {
    match p.state {
        State::On => "The mod takes it.".into(),
        State::Off if p.reason.is_empty() => "Switched off: the mod leaves it alone.".into(),
        State::Off => format!("Switched off. Switched on, the mod would not take it either. {}", p.reason),
        State::LastCopy | State::Older => format!("{}. {}", p.state.label(), p.reason),
        s => format!("{}: the mod refuses it. {}", s.label(), p.reason),
    }
}

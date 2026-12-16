//! The window of the setup. What it does is in [`crate::setup`].

use crate::{
    offscreen::Stage,
    places,
    release::{self, Release, SETUP, STUDIO},
    setup::{self, Changed, Computer, Installed, Kind, Plan, Runtime, Wish},
    theme::{apply_theme, ACCENT, AMBER, GREEN, RED, WEAK},
    txn::RealDisk,
};
use eframe::egui::{self, Color32, CornerRadius, RichText, ScrollArea, Stroke, Ui};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

const SIZE: [f32; 2] = [720.0, 640.0];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Choose,
    Remove,
    Done,
}

#[derive(Clone, Copy, PartialEq)]
enum Todo {
    Install,
    Remove,
}

struct Face {
    c: Computer,
    /// `None`: this is an installed copy that has no release beside it.
    release: Option<Release>,
    wish: Wish,
    installed: Option<Installed>,
    page: Page,
    /// What the wish comes to; `None`: has to be looked at again.
    plan: Option<Result<Plan, String>>,
    changed: Changed,
    app: String,
    game: String,
    mods: String,
    /// Asked for; done in the frame after the one that says so.
    todo: Option<(Todo, u8)>,
    lines: Vec<String>,
    failed: bool,
    close: bool,
    /// `--root` and its folder, for the setup that takes over the removal.
    root: Vec<OsString>,
}

fn text(p: Option<&Path>) -> String {
    p.map(|p| p.display().to_string()).unwrap_or_default()
}

impl Face {
    fn new(c: Computer, release: Option<Release>, wish: Wish, remove: bool) -> Face {
        let mut f = Face {
            app: String::new(),
            game: text(wish.game.as_deref()),
            mods: text(wish.mods.as_deref()),
            c,
            release,
            wish,
            installed: None,
            page: if remove { Page::Remove } else { Page::Choose },
            plan: None,
            changed: Changed::Keep,
            todo: None,
            lines: Vec::new(),
            failed: false,
            close: false,
            root: Vec::new(),
        };
        // What an earlier setup left is put right before anything is shown.
        match setup::lock(&f.c).and_then(|_lock| setup::recover(&f.c, &RealDisk)) {
            Ok(said) => f.lines.extend(said),
            Err(e) => f.finish(Err(e)),
        }
        f.look();
        f
    }

    fn finish(&mut self, done: Result<Vec<String>, String>) {
        self.page = Page::Done;
        self.failed = done.is_err();
        self.lines = done.unwrap_or_else(|e| vec![e]);
    }

    /// Looks at what is installed, and makes the plan anew.
    fn look(&mut self) {
        match setup::installed(&self.c, self.wish.app.as_deref()) {
            Ok(i) => self.installed = i,
            Err(e) => {
                self.plan = Some(Err(e));
                return;
            }
        }
        let plan = match (self.page, &self.installed, &self.release) {
            (Page::Done, ..) => return,
            (Page::Remove, Some(i), _) => setup::plan_removal(&self.c, i, self.changed),
            (Page::Remove, None, _) => Err("MapMaster is not installed.".into()),
            (_, _, Some(r)) => setup::plan(&self.c, r, &self.wish),
            (_, _, None) => Err(format!("There is nothing to install beside this program. Start {SETUP} from the folder that comes out of the zip.")),
        };
        self.app = match (&plan, &self.installed) {
            (Ok(p), _) => p.app.display().to_string(),
            (_, Some(i)) => i.app.display().to_string(),
            _ => self.wish.app.clone().unwrap_or_else(|| self.c.default_folder()).display().to_string(),
        };
        if let Ok(p) = &plan {
            if self.wish.game.is_none() {
                self.game = text(p.game.as_deref());
            }
            if let (None, Runtime::Into(m)) = (&self.wish.mods, &p.runtime) {
                self.mods = m.display().to_string();
            }
        }
        self.plan = Some(plan);
    }

    fn act(&mut self, todo: Todo) {
        let done = (|| {
            let _lock = setup::lock(&self.c)?;
            setup::recover(&self.c, &RealDisk)?;
            let plan = match (todo, &self.release) {
                (Todo::Remove, _) => {
                    let i = setup::installed(&self.c, self.wish.app.as_deref())?.ok_or("MapMaster is not installed.")?;
                    setup::plan_removal(&self.c, &i, self.changed)?
                }
                (Todo::Install, Some(r)) => setup::plan(&self.c, r, &self.wish)?,
                (Todo::Install, None) => return Err("There is nothing to install.".into()),
            };
            setup::carry_out(&self.c, plan, &RealDisk)
        })();
        self.finish(done);
        self.look();
    }

    /// Opens the removal. When this is the installed setup itself, a new one
    /// takes over, because a program cannot remove itself.
    fn open_removal(&mut self) {
        let exe = std::env::current_exe().ok();
        let own = self.installed.as_ref().zip(exe.as_ref()).is_some_and(|(i, e)| e.parent() == Some(&i.app));
        if let (true, Some(exe)) = (own, exe) {
            match std::process::Command::new(exe).args(["--uninstall", "--window"]).args(&self.root).spawn() {
                Ok(_) => self.close = true,
                Err(e) => self.finish(Err(format!("The removal could not be started: {e}"))),
            }
            return;
        }
        self.page = Page::Remove;
        self.look();
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some((todo, frames)) = &mut self.todo {
            if *frames == 0 {
                let todo = *todo;
                self.todo = None;
                self.act(todo);
            } else {
                *frames -= 1;
                ui.ctx().request_repaint();
            }
        }
        egui::Panel::bottom("buttons").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| self.buttons(ui));
            ui.add_space(6.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading(RichText::new("MapMaster").color(ACCENT));
                if let Some(r) = &self.release {
                    ui.heading(&r.manifest.version);
                }
            });
            let shown = match (&self.installed, self.page) {
                (Some(i), _) => format!("Version {} is installed in {}", i.record.version, i.app.display()),
                (None, Page::Done) => String::new(),
                (None, _) => "Not installed yet. It is set up for you only and needs no administrator's rights.".into(),
            };
            ui.label(RichText::new(shown).color(WEAK));
            ui.separator();
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.page {
                Page::Choose => self.choose(ui),
                Page::Remove => self.remove(ui),
                Page::Done => self.done(ui),
            });
        });
    }

    fn choose(&mut self, ui: &mut Ui) {
        for l in &self.lines {
            note(ui, AMBER, l);
        }
        let mut again = false;
        ui.label(RichText::new("Program").strong());
        let fixed = self.installed.is_some();
        if let Some(p) = folder_row(ui, "Folder", &mut self.app, !fixed) {
            self.wish.app = p;
            again = true;
        }
        let mut link = self.shortcut();
        if ui.checkbox(&mut link, "Entry in the start menu").changed() {
            self.wish.shortcut = Some(link);
            again = true;
        }
        ui.add_space(10.0);

        let mut runtime = self.wants_runtime();
        if ui.checkbox(&mut runtime, RichText::new("Runtime").strong()).changed() {
            self.wish.runtime = Some(runtime);
            again = true;
        }
        ui.label(RichText::new("The mod that shows your places in the game. The Studio works without it.").small().color(WEAK));
        if runtime {
            if let Some(p) = folder_row(ui, "Game", &mut self.game, true) {
                self.wish.game = p;
                again = true;
            }
            if let Some(p) = folder_row(ui, "Mods", &mut self.mods, true) {
                self.wish.mods = p;
                again = true;
            }
            ui.label(RichText::new(format!("\"Mods\" is the folder with {}, or the mods folder in it.", places::LAYERS.join(" or "))).small().color(WEAK));
        }
        ui.add_space(10.0);

        let older = self.installed.as_ref().zip(self.release.as_ref()).is_some_and(|(i, r)| release::compare(&r.manifest.version, &i.record.version).is_lt());
        if older && ui.checkbox(&mut self.wish.older, "Put this older version in place of the newer one").changed() {
            again = true;
        }
        match &self.plan {
            Some(Ok(p)) => {
                match &p.runtime {
                    Runtime::Into(m) => note(ui, GREEN, &format!("The Runtime goes into {}", m.display())),
                    Runtime::Without(why) if runtime => note(ui, AMBER, &format!("The Studio will be installed, the Runtime will not. {why}")),
                    Runtime::Without(_) => {}
                    Runtime::Stays(why) => note(ui, AMBER, &format!("The Runtime that is installed stays as it is. {why}")),
                }
                for n in &p.notes {
                    note(ui, AMBER, n);
                }
                ui.label(RichText::new(format!("{} file(s) will be written.", p.files())).small().color(WEAK));
            }
            Some(Err(e)) => note(ui, RED, e),
            None => {}
        }
        ui.add_space(6.0);
        ui.label(RichText::new(format!("The licence of MapMaster is not decided yet: see {}.", release::LICENCE)).small().color(WEAK));
        if again {
            self.look();
        }
    }

    fn wants_runtime(&self) -> bool {
        self.wish.runtime.or(self.installed.as_ref().and_then(|i| i.record.wants_runtime)).unwrap_or(true)
    }

    fn shortcut(&self) -> bool {
        self.wish.shortcut.or(self.installed.as_ref().and_then(|i| i.record.wants_shortcut)).unwrap_or(true)
    }

    fn remove(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Remove MapMaster from this computer").strong());
        let mut again = false;
        match &self.plan {
            Some(Ok(p)) => {
                ui.label(format!("{} file(s) that the setup installed will be removed.", p.files()));
                if !p.changed.is_empty() {
                    ui.add_space(6.0);
                    ui.label("These were changed since they were installed:");
                    for f in &p.changed {
                        ui.label(RichText::new(f.display().to_string()).monospace());
                    }
                    again |= ui.radio_value(&mut self.changed, Changed::Keep, "Keep them").changed();
                    again |= ui.radio_value(&mut self.changed, Changed::Remove, "Remove them too").changed();
                }
                ui.add_space(6.0);
                for n in &p.notes {
                    ui.label(RichText::new(n).color(WEAK));
                }
            }
            Some(Err(e)) => note(ui, RED, e),
            None => {}
        }
        if again {
            self.look();
        }
    }

    fn done(&mut self, ui: &mut Ui) {
        for (n, l) in self.lines.iter().enumerate() {
            let color = match (self.failed, n) {
                (true, _) => RED,
                (_, 0) => GREEN,
                _ => WEAK,
            };
            note(ui, color, l);
        }
    }

    fn buttons(&mut self, ui: &mut Ui) {
        if self.todo.is_some() {
            ui.spinner();
            ui.label("Working...");
            return;
        }
        match self.page {
            Page::Choose => {
                let say = match &self.plan {
                    Some(Ok(p)) => match &p.kind {
                        Kind::Update { .. } => "Update",
                        Kind::Repair => "Repair",
                        Kind::Older { .. } => "Go back to this version",
                        _ => "Install",
                    },
                    _ => "Install",
                };
                if ui.add_enabled(matches!(self.plan, Some(Ok(_))), egui::Button::new(say)).clicked() {
                    self.todo = Some((Todo::Install, 1));
                    ui.ctx().request_repaint();
                }
                if self.installed.is_some() && ui.button("Remove MapMaster...").clicked() {
                    self.open_removal();
                }
                self.close |= ui.button("Close").clicked();
            }
            Page::Remove => {
                if ui.add_enabled(matches!(self.plan, Some(Ok(_))), egui::Button::new("Remove")).clicked() {
                    self.todo = Some((Todo::Remove, 1));
                    ui.ctx().request_repaint();
                }
                if self.release.is_some() && ui.button("Back").clicked() {
                    self.page = Page::Choose;
                    self.look();
                }
                self.close |= ui.button("Close").clicked();
            }
            Page::Done => {
                let studio = self.installed.as_ref().map(|i| i.app.join(STUDIO)).filter(|p| p.is_file());
                if let Some(studio) = studio.filter(|_| !self.failed) {
                    if ui.button("Open MapMaster Studio").clicked() {
                        match std::process::Command::new(&studio).current_dir(studio.parent().unwrap_or(Path::new("."))).spawn() {
                            Ok(_) => self.close = true,
                            Err(e) => self.finish(Err(format!("{}: {e}", studio.display()))),
                        }
                    }
                }
                if self.failed && ui.button("Back").clicked() {
                    self.page = Page::Choose;
                    self.failed = false;
                    self.lines.clear();
                    self.look();
                }
                self.close |= ui.button("Close").clicked();
            }
        }
    }
}

fn note(ui: &mut Ui, color: Color32, text: &str) {
    egui::Frame::new().fill(color.gamma_multiply(0.12)).stroke(Stroke::new(1.0, color)).corner_radius(CornerRadius::same(6)).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    });
}

/// A folder to type or to choose. `Some`: it was changed; empty means "find it".
fn folder_row(ui: &mut Ui, name: &str, text: &mut String, on: bool) -> Option<Option<PathBuf>> {
    ui.horizontal(|ui| {
        ui.add_sized([52.0, 20.0], egui::Label::new(RichText::new(name).color(WEAK)));
        let edit = egui::TextEdit::singleline(text).desired_width(ui.available_width() - 90.0);
        let typed = ui.add_enabled(on, edit).lost_focus();
        if ui.add_enabled(on, egui::Button::new("Choose...")).clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title(name).pick_folder() {
                *text = p.display().to_string();
                return Some(Some(p));
            }
        }
        typed.then(|| Some(text.trim()).filter(|t| !t.is_empty()).map(PathBuf::from))
    })
    .inner
}

impl eframe::App for Face {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        Face::ui(self, ui);
        if self.close {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Opens the window. `remove`: at the removal.
pub fn run(c: Computer, release: Option<Release>, wish: Wish, remove: bool, root: Option<&Path>) -> Result<(), String> {
    let root = root.map(|r| vec!["--root".into(), r.into()]).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("MapMaster Setup").with_inner_size(SIZE).with_min_inner_size([560.0, 420.0]),
        // Nothing of the window is written to the user's folders.
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "MapMasterSetup",
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(Face { root, ..Face::new(c, release, wish, remove) }))
        }),
    )
    .map_err(|e| e.to_string())
}

/// Clicks through the window off screen, on a made-up computer and release.
pub fn check(out: Option<&Path>) -> Result<(Vec<String>, bool), String> {
    let err = |e: std::io::Error| e.to_string();
    if let Some(dir) = out {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    let dir = tempfile::tempdir().map_err(err)?;
    let computer = || Computer::inside(&dir.path().join("computer"));
    let drive = dir.path().join("computer").join("Drive");
    let put = |p: &Path, b: &[u8]| p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(p, b)).map_err(err);
    let game = drive.join("Grand Theft Auto VI").join("game");
    put(&game.join("game_scarlett_master.exe"), b"0123456789")?;
    put(&game.join("levels.rpf"), b"made up")?;
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    let first = release::testing::release(&one, "first", "0.1.0", 10);
    let second = release::testing::release(&two, "second", "0.2.0", 10);

    let done = crate::headless::with_gl(SIZE[0] as u32, SIZE[1] as u32, |gl| {
        let mut s = Stage::new(gl, [SIZE[0] as u32, SIZE[1] as u32])?;
        let mut said = Vec::new();

        // No layer yet: the Studio alone, with the reason.
        let mut f = Face::new(computer()?, Some(first.clone()), Wish::default(), false);
        s.settle(&mut |ui| f.ui(ui));
        s.must_see("the Runtime will not")?;
        s.save(out, "setup-1-no-layer.png")?;

        // A folder that will not do is said where it was typed.
        f.wish.app = Some(r"\\server\share".into());
        f.look();
        s.settle(&mut |ui| f.ui(ui));
        s.must_see("has to be a folder on a drive")?;
        f.wish.app = None;

        // The layer is put there and picked by hand.
        let layer = drive.join("A layer");
        put(&layer.join("vodka.exe"), b"not a program")?;
        f.wish.mods = Some(layer.clone());
        f.mods = layer.display().to_string();
        f.look();
        s.settle(&mut |ui| f.ui(ui));
        s.must_see("The Runtime goes into")?;
        s.save(out, "setup-2-ready.png")?;
        s.click("Install", &mut |ui| f.ui(ui))?;
        s.must_see("MapMaster 0.1.0 is installed")?;
        s.must_see("Open MapMaster Studio")?;
        s.save(out, "setup-3-done.png")?;
        let shop = layer.join("mods").join("VodkaShop").join("shop.json");
        if !shop.is_file() || !f.c.default_folder().join(STUDIO).is_file() {
            return Err("the files are not there".into());
        }
        said.push("ok  installed with the Runtime, the layer picked by hand".to_string());

        // A newer release finds it by itself and keeps what the player changed.
        put(&shop, b"mine")?;
        let mut f = Face::new(computer()?, Some(second.clone()), Wish::default(), false);
        s.settle(&mut |ui| f.ui(ui));
        s.must_see("Version 0.1.0 is installed")?;
        s.must_see("has your changes")?;
        s.save(out, "setup-4-update.png")?;
        s.click("Update", &mut |ui| f.ui(ui))?;
        s.must_see("updated from 0.1.0 to 0.2.0")?;
        if std::fs::read(&shop).map_err(err)? != b"mine" {
            return Err("the player's settings were replaced".into());
        }
        said.push("ok  updated, with the player's settings kept".into());

        // The older one is refused until it is allowed.
        let mut f = Face::new(computer()?, Some(first.clone()), Wish::default(), false);
        s.settle(&mut |ui| f.ui(ui));
        s.must_see("which is newer than this one")?;
        s.click("Put this older version in place of the newer one", &mut |ui| f.ui(ui))?;
        s.must_see("Go back to this version")?;
        said.push("ok  an older version goes in only when it is allowed".into());

        // Nothing happens while the game runs.
        let running = dir.path().join("computer").join("running.txt");
        put(&running, b"explorer.exe\nvodka.exe\n")?;
        s.click("Remove MapMaster...", &mut |ui| f.ui(ui))?;
        s.must_see("These were changed since they were installed")?;
        s.save(out, "setup-5-remove.png")?;
        s.click("Remove", &mut |ui| f.ui(ui))?;
        s.must_see("vodka.exe is running")?;
        s.save(out, "setup-6-game-runs.png")?;
        std::fs::remove_file(&running).map_err(err)?;
        s.click("Back", &mut |ui| f.ui(ui))?;
        s.click("Remove MapMaster...", &mut |ui| f.ui(ui))?;
        s.click("Remove", &mut |ui| f.ui(ui))?;
        s.must_see("MapMaster is removed")?;
        s.save(out, "setup-7-removed.png")?;
        if !shop.is_file() || f.c.default_folder().exists() || layer.join("mods").join("VodkaShop.dll").exists() {
            return Err("not exactly what was installed is gone".into());
        }
        said.push("ok  refused while the game runs, then removed, with the changed file kept".into());
        s.destroy();
        Ok(said)
    });
    done.map(|mut said| {
        said.push("The window did what it should.".into());
        (said, true)
    })
}

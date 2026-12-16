//! `MapMasterSetup.exe`: installs, updates, repairs and removes MapMaster, with
//! a window or from a command line. What it does is in [`setup`].
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The modules are shared with the Studio, which uses more of them.
#![allow(dead_code)]

mod console;
mod folder;
mod gamedetect;
mod headless;
mod offscreen;
mod places;
mod registry;
mod release;
mod setup;
mod setup_window;
mod shortcut;
mod theme;
mod txn;

/// The setup asks the game for no models; `gamedetect` checks their names.
mod library {
    pub fn model_name_is_valid(_: &str) -> bool {
        false
    }
}

use release::Release;
use setup::{Changed, Computer, Runtime, Wish};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use txn::{Disk, RealDisk};

const USAGE: &str = "\
MapMasterSetup                      open the window
MapMasterSetup --install            install, or bring an installed copy up to date
MapMasterSetup --repair             put every file of an installed copy back
MapMasterSetup --uninstall          remove it; your projects, settings and what you bought stay
MapMasterSetup --status             what is installed, and whether it is as it was installed
MapMasterSetup --check-release      whether the downloaded files are whole
MapMasterSetup --pack <folder> <zip> <commit>
                                    write release.json and the zip (for tools\\release.ps1)
MapMasterSetup --ui-check [folder]  click through the window off screen, and take pictures of it

  --app <folder>                    where the Studio goes
  --game <folder>                   where the game is, when it is not found
  --mods <folder>                   the layer (vodka.exe) or its mods folder, when it is not found
  --runtime | --no-runtime          with the Runtime, or without it
  --shortcut | --no-shortcut        with an entry in the start menu, or without it
  --older                           an older version may replace a newer one
  --changed keep|remove             with --uninstall: what happens to files you changed
  --dry-run                         only say what would be done
  --window                          open the window with these choices
  --from <folder>                   the unpacked release (else the folder of this program)
  --root <folder>                   use this folder as if it were the whole computer (for tests)";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verb {
    Window,
    Install,
    Repair,
    Uninstall,
    Status,
    CheckRelease,
}

struct Asked {
    verb: Verb,
    wish: Wish,
    changed: Changed,
    window: bool,
    dry: bool,
    from: Option<PathBuf>,
    root: Option<PathBuf>,
}

fn read(args: &[String]) -> Result<Asked, String> {
    let mut a = Asked { verb: Verb::Window, wish: Wish::default(), changed: Changed::Keep, window: false, dry: false, from: None, root: None };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut folder = || it.next().filter(|v| !v.starts_with("--")).map(PathBuf::from).ok_or(format!("{arg} needs a folder"));
        let verb = match arg.as_str() {
            "--install" => Verb::Install,
            "--repair" => Verb::Repair,
            "--uninstall" => Verb::Uninstall,
            "--status" => Verb::Status,
            "--check-release" => Verb::CheckRelease,
            other => {
                match other {
                    "--app" => a.wish.app = Some(folder()?),
                    "--game" => a.wish.game = Some(folder()?),
                    "--mods" => a.wish.mods = Some(folder()?),
                    "--from" => a.from = Some(folder()?),
                    "--root" => a.root = Some(folder()?),
                    "--runtime" | "--no-runtime" => a.wish.runtime = Some(other == "--runtime"),
                    "--shortcut" | "--no-shortcut" => a.wish.shortcut = Some(other == "--shortcut"),
                    "--older" => a.wish.older = true,
                    "--dry-run" => a.dry = true,
                    "--window" => a.window = true,
                    "--changed" => {
                        a.changed = match it.next().map(String::as_str) {
                            Some("keep") => Changed::Keep,
                            Some("remove") => Changed::Remove,
                            _ => return Err("--changed needs \"keep\" or \"remove\"".into()),
                        }
                    }
                    _ => return Err(format!("{other} is not known")),
                }
                continue;
            }
        };
        if a.verb != Verb::Window {
            return Err("Only one thing at a time".into());
        }
        a.verb = verb;
    }
    Ok(a)
}

/// For tests, with `--root` only: the program is gone in the middle of change
/// number `MAPMASTER_STOP_AT`, as if the power had been cut.
struct Stopper(std::cell::Cell<usize>);

impl Stopper {
    fn step(&self) -> bool {
        let n = self.0.get();
        self.0.set(n.wrapping_sub(1));
        n == 0
    }
}

impl Disk for Stopper {
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if self.step() {
            let _ = std::fs::write(path, &bytes[..bytes.len() / 2]);
            std::process::exit(99);
        }
        RealDisk.write(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        if self.step() {
            std::process::exit(99);
        }
        RealDisk.rename(from, to)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        if self.step() {
            std::process::exit(99);
        }
        RealDisk.remove(path)
    }
}

fn disk(a: &Asked) -> Box<dyn Disk> {
    match std::env::var("MAPMASTER_STOP_AT").ok().and_then(|n| n.parse().ok()) {
        Some(n) if a.root.is_some() => Box::new(Stopper(std::cell::Cell::new(n))),
        _ => Box::new(RealDisk),
    }
}

/// The release that is installed from: the folder of this program.
fn source(a: &Asked) -> Result<Release, String> {
    let dir = match &a.from {
        Some(d) => std::path::absolute(d).map_err(|e| format!("{}: {e}", d.display()))?,
        None => std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).ok_or("this program does not know where it is")?,
    };
    Release::open(&dir)
}

/// A program cannot remove itself: when this is the installed setup, a copy in
/// the folder for temporary files does the work. True: it was started.
fn handed_over(c: &Computer, a: &Asked, args: &[String]) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let Some(i) = setup::installed(c, a.wish.app.as_deref())? else { return Ok(false) };
    let same = |a: &Path, b: &Path| std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b);
    if !exe.parent().is_some_and(|d| same(d, &i.app)) {
        // This may be that copy: it waits until the first one has ended.
        for _ in 0..150 {
            if !setup::in_use(&i.app.join(release::SETUP)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        return Ok(false);
    }
    let copy = c.temp.join(format!("MapMasterSetup-{}.exe", std::process::id()));
    std::fs::copy(&exe, &copy).map_err(|e| format!("{}: {e}", copy.display()))?;
    let mut cmd = std::process::Command::new(&copy);
    cmd.args(args);
    if a.wish.app.is_none() {
        cmd.arg("--app").arg(&i.app);
    }
    cmd.current_dir(&c.temp).spawn().map_err(|e| format!("{}: {e}", copy.display()))?;
    Ok(true)
}

/// Copies of this program from earlier removals, when they no longer run.
fn sweep(c: &Computer) {
    for e in std::fs::read_dir(&c.temp).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.strip_prefix("mapmastersetup-").and_then(|n| n.strip_suffix(".exe")).is_some_and(|n| n.parse::<u32>().is_ok()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn status(c: &Computer, a: &Asked) -> Result<(Vec<String>, bool), String> {
    let Some(i) = setup::installed(c, a.wish.app.as_deref())? else {
        return Ok((vec!["MapMaster is not installed.".into()], false));
    };
    let mut out = vec![format!("MapMaster {} in {}", i.record.version, i.app.display())];
    out.push(match (&i.record.mods, &i.record.runtime_version) {
        (Some(m), Some(v)) => format!("Runtime {v} in {}", m.display()),
        _ => "The Runtime is not installed.".into(),
    });
    let (missing, changed) = i.differences(c)?;
    out.extend(missing.iter().map(|p| format!("missing: {}", p.display())));
    out.extend(changed.iter().map(|p| format!("changed: {}", p.display())));
    let whole = missing.is_empty() && changed.is_empty();
    if whole {
        out.push("Every file is as it was installed.".into());
    }
    Ok((out, whole))
}

/// Runs a command. The lines to print, and whether all is well.
fn run(a: &Asked, args: &[String]) -> Result<(Vec<String>, bool), String> {
    if a.verb == Verb::CheckRelease {
        let r = source(a)?;
        let bad = r.damaged();
        let mut out: Vec<String> = bad.iter().map(|p| format!("missing or damaged: {p}")).collect();
        out.push(format!("MapMaster {} of commit {}: {} files, {} not whole.", r.manifest.version, r.manifest.commit, r.manifest.files.len(), bad.len()));
        return Ok((out, bad.is_empty()));
    }
    let c = match &a.root {
        Some(r) => Computer::inside(r)?,
        None => Computer::this()?,
    };
    if a.verb == Verb::Status {
        return status(&c, a);
    }
    if a.verb == Verb::Uninstall && !a.dry && handed_over(&c, a, args)? {
        return Ok((Vec::new(), true));
    }
    if a.window || a.verb == Verb::Window {
        setup_window::run(c, source(a).ok(), a.wish.clone(), a.verb == Verb::Uninstall, a.root.as_deref())
            .map_err(|e| format!("The window could not be opened: {e}"))?;
        return Ok((Vec::new(), true));
    }
    let _lock = setup::lock(&c)?;
    sweep(&c);
    let disk = disk(a);
    let mut out: Vec<String> = setup::recover(&c, &*disk)?.into_iter().collect();
    let there = setup::installed(&c, a.wish.app.as_deref())?;
    let plan = match (a.verb, &there) {
        (Verb::Uninstall | Verb::Repair, None) => return Err("MapMaster is not installed.".into()),
        (Verb::Uninstall, Some(i)) => setup::plan_removal(&c, i, a.changed)?,
        (verb, i) => {
            let r = source(a)?;
            if let Some(i) = i.as_ref().filter(|i| verb == Verb::Repair && i.record.version != r.manifest.version) {
                return Err(format!("MapMaster {} is installed and this is {}. Use --install to change the version.", i.record.version, r.manifest.version));
            }
            setup::plan(&c, &r, &a.wish)?
        }
    };
    if a.dry {
        out.push(format!("{:?}: {} file(s) to change in {}", plan.kind, plan.files(), plan.app.display()));
        match &plan.runtime {
            _ if a.verb == Verb::Uninstall => {}
            Runtime::Into(m) => out.push(format!("The Runtime goes into {}", m.display())),
            Runtime::Stays(why) | Runtime::Without(why) => out.push(format!("The Runtime is left out. {why}")),
        }
        out.extend(plan.notes);
        return Ok((out, true));
    }
    out.extend(setup::carry_out(&c, plan, &*disk)?);
    Ok((out, true))
}

fn main() {
    console::attach_parent_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["--help" | "-h" | "/?"] => Ok((vec![USAGE.to_string()], true)),
        ["--pack", folder, zip, commit] => release::pack(Path::new(folder), Path::new(zip), commit).map(|m| {
            let bytes: u64 = m.files.iter().map(|f| f.bytes).sum();
            (vec![format!("{zip}: {} files, {bytes} bytes before packing", m.files.len() + 1)], true)
        }),
        ["--ui-check"] => setup_window::check(None),
        ["--ui-check", folder] => setup_window::check(Some(Path::new(folder))),
        _ => match read(&args) {
            Ok(a) => run(&a, &args),
            Err(e) => {
                eprintln!("{e}\n\n{USAGE}");
                std::process::exit(2);
            }
        },
    };
    match done {
        Ok((lines, well)) => {
            lines.iter().for_each(|l| println!("{l}"));
            std::process::exit(if well { 0 } else { 1 });
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

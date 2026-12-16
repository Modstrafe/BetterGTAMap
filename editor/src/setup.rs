//! Puts a [release](crate::release) on this computer, brings it up to date,
//! repairs it and takes it away again.
//!
//! For this user only, without administrator's rights: the Studio with
//! everything of the release goes into a folder of its own, a shortcut into the
//! start menu, an entry into Windows' list of programs and, when the game is
//! one it was made for, the Runtime into the `mods` folder of the layer.
//!
//! The folder of the Studio holds `install.json`: every file that was put
//! somewhere, with its hash. What is not in it, or no longer as it was put
//! there, is the user's and is never removed without a question. All of it
//! happens in one [change](crate::txn) that is taken back when a step fails.

use crate::{
    gamedetect::{self, GameInstall},
    places,
    registry::{Entry, Registry},
    release::{self, Release, RUNTIME, SETUP, STUDIO},
    shortcut,
    txn::{self, at, is_inside, Change, Disk, Recovered, Txn},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
};

/// The work folder of a change, in every folder that is changed.
const WORK: &str = "MapMaster.setup";
const LINK: &str = "MapMaster Studio.lnk";
/// What a player writes into; a newer one is put beside it.
const THEIRS: [&str; 3] = ["VodkaShop/shop.json", "VodkaShop/catalog.json", "VodkaShop/theme.json"];

/// What is running.
pub enum Running {
    Computer,
    /// The names of programs in a file, one a line. For tests.
    File(PathBuf),
}

/// Where things are for this user.
pub struct Computer {
    /// `%LOCALAPPDATA%`
    pub local: PathBuf,
    /// The programs in the user's start menu.
    pub menu: PathBuf,
    pub temp: PathBuf,
    pub registry: Registry,
    /// Where the layer is looked for, and the game.
    pub layers: Vec<PathBuf>,
    pub games: Vec<PathBuf>,
    pub running: Running,
}

impl Computer {
    pub fn this() -> Result<Computer, String> {
        let local = dirs::data_local_dir().ok_or("Windows names no folder for this user's programs")?;
        let roaming = dirs::config_dir().ok_or("Windows names no folder for this user's settings")?;
        Ok(Computer {
            local,
            menu: roaming.join("Microsoft").join("Windows").join("Start Menu").join("Programs"),
            temp: std::env::temp_dir(),
            registry: Registry::User,
            layers: places::search_roots(),
            games: gamedetect::candidate_roots(),
            running: Running::Computer,
        })
    }

    /// Everything inside one folder, as if it were the computer. The folder
    /// `Drive` in it is searched for the layer and the game.
    pub fn inside(root: &Path) -> Result<Computer, String> {
        let root = std::path::absolute(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let c = Computer {
            local: root.join("LocalAppData"),
            menu: root.join("AppData").join("Start Menu").join("Programs"),
            temp: root.join("Temp"),
            registry: Registry::File(root.join("registry.dat")),
            layers: vec![root.join("Drive")],
            games: vec![root.join("Drive").join("Grand Theft Auto VI").join("game")],
            running: Running::File(root.join("running.txt")),
        };
        for d in [&c.local, &c.menu, &c.temp] {
            fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        Ok(c)
    }

    pub fn default_folder(&self) -> PathBuf {
        self.local.join("Programs").join("MapMaster")
    }

    /// The game or a layer, when one of them runs.
    pub fn game_running(&self) -> Option<String> {
        let names = match &self.running {
            Running::Computer => programs(),
            Running::File(f) => fs::read_to_string(f).unwrap_or_default().lines().map(|l| l.trim().to_string()).collect(),
        };
        names.into_iter().find(|n| places::LAYERS.iter().chain([&gamedetect::GAME_EXE]).any(|g| g.eq_ignore_ascii_case(n)))
    }
}

/// The names of the programs that run now.
#[cfg(windows)]
fn programs() -> Vec<String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Diagnostics::ToolHelp::*};
    let mut out = Vec::new();
    // SAFETY: the structure says its own size, and the handle is closed once.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == -1 {
            return out;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(all, &mut p);
        while more != 0 {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            out.push(String::from_utf16_lossy(&p.szExeFile[..n]));
            more = Process32NextW(all, &mut p);
        }
        CloseHandle(all);
    }
    out
}

#[cfg(not(windows))]
fn programs() -> Vec<String> {
    Vec::new()
}

/// A file that was put somewhere.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Held {
    pub path: String,
    pub sha256: String,
}

/// `install.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    format: u32,
    pub version: String,
    pub commit: String,
    /// In the folder of the Studio.
    files: Vec<Held>,
    /// The layer's `mods` folder the Runtime went into, and what went there.
    /// The Studio finds the mod by this.
    pub mods: Option<PathBuf>,
    pub runtime_version: Option<String>,
    runtime_files: Vec<Held>,
    /// The hash of the shortcut.
    shortcut: Option<String>,
    /// Folders that were not there before.
    folders: Vec<PathBuf>,
    /// What was chosen, for the next update.
    pub wants_runtime: Option<bool>,
    pub wants_shortcut: Option<bool>,
    pub game: Option<PathBuf>,
}

/// An installed copy.
#[derive(Clone, Debug)]
pub struct Installed {
    pub app: PathBuf,
    pub record: Record,
}

impl Installed {
    /// `None`: no copy is installed in this folder.
    pub fn in_folder(app: &Path) -> Result<Option<Installed>, String> {
        let path = app.join(places::RECORD);
        let text = match fs::read(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let record: Record = serde_json::from_slice(&text).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        if record.format != 1 {
            return Err(format!("{} was written by another kind of setup", path.display()));
        }
        if let Some(h) = record.files.iter().chain(&record.runtime_files).find(|h| !is_inside(&h.path)) {
            return Err(format!("{} names a file outside its folder: {}", path.display(), h.path));
        }
        Ok(Some(Installed { app: app.to_path_buf(), record }))
    }

    /// Files that are no longer as they were put there: missing, changed.
    pub fn differences(&self, c: &Computer) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
        let (mut missing, mut changed) = (Vec::new(), Vec::new());
        let app = self.record.files.iter().map(|h| (at(&self.app, &h.path), &h.sha256));
        let mods = self.record.mods.iter().flat_map(|m| self.record.runtime_files.iter().map(move |h| (at(m, &h.path), &h.sha256)));
        let link = self.record.shortcut.iter().map(|h| (c.menu.join(LINK), h));
        for (path, was) in app.chain(mods).chain(link) {
            match txn::hash_of(&path)? {
                None => missing.push(path),
                Some(h) if h != *was => changed.push(path),
                _ => {}
            }
        }
        Ok((missing, changed))
    }
}

/// What is asked for. What is left open is as it was last time, or found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    pub app: Option<PathBuf>,
    pub game: Option<PathBuf>,
    /// The layer's folder, its `mods` folder or the mod's.
    pub mods: Option<PathBuf>,
    pub runtime: Option<bool>,
    pub shortcut: Option<bool>,
    /// An older version may replace a newer one.
    pub older: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    New,
    Update {
        from: String,
    },
    /// The same version again.
    Repair,
    Older {
        from: String,
    },
    Uninstall,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Runtime {
    /// Goes into this `mods` folder.
    Into(PathBuf),
    /// An installed one stays as it is, because it cannot be brought up to date.
    Stays(String),
    /// None, and why.
    Without(String),
}

/// Files that were changed since they were installed, when all is taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    Keep,
    Remove,
}

/// What will be done, looked at before it is.
pub struct Plan {
    pub kind: Kind,
    pub app: PathBuf,
    pub runtime: Runtime,
    pub game: Option<PathBuf>,
    pub shortcut: bool,
    /// What the user should know: files that are kept, and what stays.
    pub notes: Vec<String>,
    /// The changed files an uninstall asks about.
    pub changed: Vec<PathBuf>,
    changes: Vec<(PathBuf, Change)>,
    entry: Option<Entry>,
    /// Folders to be removed when nothing is left in them.
    folders: Vec<PathBuf>,
}

impl Plan {
    /// Files that will be written, replaced or removed.
    pub fn files(&self) -> usize {
        self.changes.len()
    }
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folders and files of a change while it is put together.
#[derive(Default)]
struct Draft {
    changes: Vec<(PathBuf, Change)>,
    notes: Vec<String>,
    changed: Vec<PathBuf>,
}

impl Draft {
    fn put(&mut self, root: &Path, path: &str, before: Option<String>, after: Option<Vec<u8>>) {
        self.changes.push((root.to_path_buf(), Change { root: 0, path: path.into(), before, after }));
    }

    /// One file that is to have this content. `was`: the hash of what was put
    /// there. Returns what to write down about it.
    fn want(&mut self, root: &Path, path: &str, was: Option<&str>, new: Vec<u8>, theirs: bool) -> Result<Vec<Held>, String> {
        let file = at(root, path);
        let hash = txn::sha256(&new);
        let mut held = vec![Held { path: path.into(), sha256: hash.clone() }];
        match txn::hash_of(&file)? {
            Some(there) if there == hash => {}
            Some(there) if was != Some(there.as_str()) && theirs => {
                let beside = format!("{path}.new");
                let is = txn::hash_of(&at(root, &beside))?;
                // Only when the release has something new for it.
                if was == Some(hash.as_str()) && is.as_ref() != Some(&hash) {
                    self.notes.push(format!("{} has your changes and stays as it is.", file.display()));
                } else {
                    self.notes.push(format!("{} has your changes and stays as it is. The new one is beside it as {}.", file.display(), name(&beside)));
                    held.push(Held { path: beside.clone(), sha256: hash.clone() });
                    if is.as_ref() != Some(&hash) {
                        self.put(root, &beside, is, Some(new));
                    }
                }
            }
            there => {
                if let Some(there) = there.as_ref().filter(|t| was != Some(t.as_str())) {
                    let aside = (1..).map(|n| if n == 1 { format!("{path}.changed") } else { format!("{path}.changed-{n}") });
                    for aside in aside {
                        let is = txn::hash_of(&at(root, &aside))?;
                        if is.is_none() {
                            let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                            self.notes.push(format!(
                                "{} is not as it was installed. It is replaced; what was there is kept as {}.",
                                file.display(),
                                name(&aside)
                            ));
                            self.put(root, &aside, None, Some(bytes));
                            break;
                        }
                        if is.as_ref() == Some(there) {
                            break;
                        }
                    }
                }
                self.put(root, path, there, Some(new));
            }
        }
        Ok(held)
    }

    /// One file that was put there and is no longer wanted.
    fn unwant(&mut self, root: &Path, path: &str, was: &str, changed: Changed) -> Result<(), String> {
        let file = at(root, path);
        match txn::hash_of(&file)? {
            None => {}
            Some(there) if there == was || changed == Changed::Remove => {
                if there != was {
                    self.changed.push(file);
                }
                self.put(root, path, Some(there), None);
            }
            Some(_) => {
                self.notes.push(format!("{} was changed since it was installed and stays.", file.display()));
                self.changed.push(file);
            }
        }
        Ok(())
    }
}

/// The installed copy there is: in `app`, where Windows' list of programs says,
/// or in the usual place.
pub fn installed(c: &Computer, app: Option<&Path>) -> Result<Option<Installed>, String> {
    if let Some(app) = app {
        return Installed::in_folder(&place(app)?);
    }
    let listed = c.registry.read()?.and_then(|e| e.get("InstallLocation").and_then(Value::as_str).map(PathBuf::from));
    for dir in listed.into_iter().chain([c.default_folder()]) {
        if let Some(i) = Installed::in_folder(&dir)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// The game in a folder that was picked: the one with the program, or the one
/// above it.
pub fn game_in(picked: &Path) -> Result<GameInstall, String> {
    [picked.to_path_buf(), picked.join("game")]
        .iter()
        .find_map(|p| gamedetect::validate_install(p))
        .ok_or_else(|| format!("The game is not in {}: there is no {} with {} beside it.", picked.display(), gamedetect::GAME_EXE, gamedetect::GAME_LEVELS))
}

/// Whether the Runtime can go in, where, and beside which game. An error: a
/// folder that was chosen by hand is not what it should be.
fn runtime(c: &Computer, r: &Release, wish: &Wish, old: &Record) -> Result<(Runtime, Option<PathBuf>), String> {
    let game = match &wish.game {
        Some(p) => Some(game_in(p)?),
        None => old.game.as_deref().and_then(gamedetect::validate_install).or_else(|| c.games.iter().find_map(|g| gamedetect::validate_install(g))),
    };
    let game_folder = game.as_ref().map(|g| g.root.clone());
    let chosen = match &wish.mods {
        Some(p) => Some(
            places::mods_of(p)
                .ok_or_else(|| format!("{} is neither the folder of the layer ({}) nor its mods folder.", p.display(), places::LAYERS.join(" or ")))?,
        ),
        None => None,
    };
    if !wish.runtime.or(old.wants_runtime).unwrap_or(true) {
        return Ok((Runtime::Without("It was chosen to leave the Runtime out.".into()), game_folder));
    }
    let why = (|| {
        let Some(game) = &game else {
            return Err("The game was not found on this computer. Choose its folder to install the Runtime.".into());
        };
        if !r.manifest.game_builds.iter().any(|b| b.program_bytes == game.build.exe_len) {
            let known: Vec<String> = r.manifest.game_builds.iter().map(|b| format!("{} ({} bytes)", b.name, b.program_bytes)).collect();
            return Err(format!(
                "The game in {} is of a build this version does not know: its program has {} bytes. Known: {}. The Runtime writes into the running game and must not be used with another build.",
                game.root.display(),
                game.build.exe_len,
                known.join(", ")
            ));
        }
        if let Some(m) = chosen {
            return Ok(m);
        }
        if let Some(m) = old.mods.clone().filter(|m| m.is_dir() && !old.runtime_files.is_empty()) {
            return Ok(m);
        }
        match &places::layers(&c.layers)[..] {
            [one] => Ok(one.join("mods")),
            [] => Err(format!("The program that loads the mods ({}) was not found. Choose its folder to install the Runtime.", places::LAYERS.join(" or "))),
            many => Err(format!(
                "There is more than one folder the Runtime could go into; choose one: {}",
                many.iter().map(|m| m.display().to_string()).collect::<Vec<_>>().join(", ")
            )),
        }
    })();
    Ok((
        match why {
            Ok(mods) => Runtime::Into(mods),
            Err(why) if !old.runtime_files.is_empty() => Runtime::Stays(why),
            Err(why) => Runtime::Without(why),
        },
        game_folder,
    ))
}

/// The whole path of a folder the Studio can be in. Nothing is looked at: a
/// computer in the network that does not answer would hold the setup up.
fn place(app: &Path) -> Result<PathBuf, String> {
    let app = std::path::absolute(app).map_err(|e| format!("{}: {e}", app.display()))?;
    let why = if app.to_string_lossy().starts_with(r"\\") {
        "it has to be a folder on a drive of this computer."
    } else if app.parent().is_none() {
        "it is a whole drive."
    } else {
        return Ok(app);
    };
    Err(format!("MapMaster cannot be installed into {}: {why}", app.display()))
}

/// Whether the Studio may go into this folder.
fn fits(app: &Path, r: &Release, game: Option<&Path>, mods: Option<&Path>) -> Result<(), String> {
    let no = |why: &str| Err(format!("MapMaster cannot be installed into {}: {why}", app.display()));
    let within = |a: &Path, b: &Path| {
        let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        low(a).starts_with(low(b))
    };
    if within(app, &r.dir) {
        return no("the files to be installed are in it.");
    }
    if game.is_some_and(|g| within(app, g)) || mods.is_some_and(|m| within(app, m)) {
        return no("it belongs to the game.");
    }
    if app.exists() && !app.is_dir() {
        return no("it is a file.");
    }
    let foreign = fs::read_dir(app).into_iter().flatten().flatten().any(|e| e.file_name() != WORK);
    if foreign {
        return no("there is something else in it. Choose an empty folder or a new one.");
    }
    Ok(())
}

/// What installing `r` as wished would do.
pub fn plan(c: &Computer, r: &Release, wish: &Wish) -> Result<Plan, String> {
    let there = installed(c, wish.app.as_deref())?;
    let app = match (&there, &wish.app) {
        (Some(i), _) => i.app.clone(),
        (None, Some(p)) => place(p)?,
        (None, None) => c.default_folder(),
    };
    let old = there.as_ref().map(|i| i.record.clone()).unwrap_or_default();
    let new = &r.manifest.version;
    let kind = match &there {
        None => Kind::New,
        Some(_) => match release::compare(new, &old.version) {
            Ordering::Greater => Kind::Update { from: old.version.clone() },
            Ordering::Equal => Kind::Repair,
            Ordering::Less if wish.older => Kind::Older { from: old.version.clone() },
            Ordering::Less => {
                return Err(format!(
                    "MapMaster {} is installed, which is newer than this one ({new}). An older version goes in only when you say so.",
                    old.version
                ))
            }
        },
    };
    let damaged = r.damaged();
    if !damaged.is_empty() {
        let list = damaged.join(", ");
        return Err(if r.dir == app {
            format!(
                "These files of the installed program are damaged, so it cannot be repaired from itself: {list}. Start {SETUP} from the folder you downloaded."
            )
        } else {
            format!("These files of the release are missing or damaged: {list}. Unpack the zip again.")
        });
    }
    let (runtime, game) = runtime(c, r, wish, &old)?;
    let mods = match &runtime {
        Runtime::Into(m) => Some(m.clone()),
        _ => None,
    };
    if there.is_none() {
        fits(&app, r, game.as_deref(), mods.as_deref())?;
    }

    let mut d = Draft::default();
    let mut record = Record {
        format: 1,
        version: new.clone(),
        commit: r.manifest.commit.clone(),
        folders: old.folders.clone(),
        wants_runtime: wish.runtime.or(old.wants_runtime),
        wants_shortcut: wish.shortcut.or(old.wants_shortcut),
        game: game.clone().or(old.game.clone()),
        ..Default::default()
    };
    let was = |list: &[Held], path: &str| list.iter().find(|h| h.path.eq_ignore_ascii_case(path)).map(|h| h.sha256.clone());

    // The Studio and all of the release, also what the Runtime is repaired from.
    for f in &r.manifest.files {
        record.files.extend(d.want(&app, &f.path, was(&old.files, &f.path).as_deref(), r.read(f)?, false)?);
    }
    let manifest = fs::read(r.dir.join(release::MANIFEST)).map_err(|e| format!("{}: {e}", release::MANIFEST))?;
    record.files.extend(d.want(&app, release::MANIFEST, was(&old.files, release::MANIFEST).as_deref(), manifest, false)?);
    for h in old.files.iter().filter(|h| was(&record.files, &h.path).is_none()) {
        d.unwant(&app, &h.path, &h.sha256, Changed::Keep)?;
    }

    // The Runtime.
    let moved = old.mods.is_some() && old.mods != mods;
    match &runtime {
        Runtime::Into(m) => {
            for f in &r.manifest.files {
                let Some(path) = f.path.strip_prefix(RUNTIME) else { continue };
                let before = if moved { None } else { was(&old.runtime_files, path) };
                record.runtime_files.extend(d.want(m, path, before.as_deref(), r.read(f)?, THEIRS.contains(&path))?);
            }
            record.mods = Some(m.clone());
            record.runtime_version = Some(r.manifest.parts.runtime.clone());
        }
        Runtime::Stays(_) => {
            record.mods = old.mods.clone();
            record.runtime_version = old.runtime_version.clone();
            record.runtime_files = old.runtime_files.clone();
        }
        Runtime::Without(_) => {}
    }
    if let Some(m) = old.mods.as_ref().filter(|_| !matches!(runtime, Runtime::Stays(_))) {
        for h in old.runtime_files.iter().filter(|h| moved || was(&record.runtime_files, &h.path).is_none()) {
            d.unwant(m, &h.path, &h.sha256, Changed::Keep)?;
        }
    }

    // The shortcut.
    let shortcut = record.wants_shortcut.unwrap_or(true);
    if shortcut {
        let link = shortcut::bytes(&app.join(STUDIO), &app, "Premises and rooms for GTA VI");
        record.shortcut = d.want(&c.menu, LINK, old.shortcut.as_deref(), link, false)?.first().map(|h| h.sha256.clone());
    } else if let Some(h) = &old.shortcut {
        d.unwant(&c.menu, LINK, h, Changed::Keep)?;
    }

    // Folders that this will make, to be removed with the rest one day.
    for (root, ch) in d.changes.iter().filter(|(_, ch)| ch.after.is_some()) {
        for p in at(root, &ch.path).parent().into_iter().flat_map(Path::ancestors).take_while(|p| !p.is_dir()) {
            if !record.folders.iter().any(|f| f == p) {
                record.folders.push(p.to_path_buf());
            }
        }
    }
    record.folders.sort();
    let text = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
    let before = txn::hash_of(&app.join(places::RECORD))?;
    if before.as_deref() != Some(&txn::sha256(&text)) {
        d.put(&app, places::RECORD, before, Some(text));
    }

    let setup = format!("\"{}\"", app.join(SETUP).display());
    let size = r.manifest.files.iter().map(|f| f.bytes).sum::<u64>() / 1024;
    let entry = Entry::from([
        ("DisplayName".to_string(), Value::from("MapMaster Studio")),
        ("DisplayVersion".into(), new.clone().into()),
        ("DisplayIcon".into(), app.join(STUDIO).to_string_lossy().into()),
        ("InstallLocation".into(), app.to_string_lossy().into()),
        ("ModifyPath".into(), setup.clone().into()),
        ("UninstallString".into(), format!("{setup} --uninstall --window").into()),
        ("QuietUninstallString".into(), format!("{setup} --uninstall").into()),
        ("EstimatedSize".into(), size.into()),
        ("NoRepair".into(), 1.into()),
    ]);
    Ok(Plan { kind, app, runtime, game, shortcut, notes: d.notes, changed: d.changed, changes: d.changes, entry: Some(entry), folders: Vec::new() })
}

/// What taking the installed copy away would do.
pub fn plan_removal(c: &Computer, i: &Installed, changed: Changed) -> Result<Plan, String> {
    let mut d = Draft::default();
    let r = &i.record;
    for h in &r.files {
        d.unwant(&i.app, &h.path, &h.sha256, changed)?;
    }
    if let Some(m) = &r.mods {
        for h in &r.runtime_files {
            d.unwant(m, &h.path, &h.sha256, changed)?;
        }
    }
    if let Some(h) = &r.shortcut {
        d.unwant(&c.menu, LINK, h, changed)?;
    }
    let before = txn::hash_of(&i.app.join(places::RECORD))?;
    d.put(&i.app, places::RECORD, before, None);
    let mut notes = d.notes;
    if let Some(m) = r.mods.as_ref().filter(|_| !r.runtime_files.is_empty()) {
        notes.push(format!(
            "What you bought and made stays in {}: the ownership records, your packages, premises, backups and logs.",
            m.join(places::MOD_FOLDER).display()
        ));
    }
    notes.push("Your projects and the settings of the Studio stay.".into());
    let mut folders = r.folders.clone();
    folders.sort();
    folders.reverse();
    Ok(Plan {
        kind: Kind::Uninstall,
        app: i.app.clone(),
        runtime: Runtime::Without(String::new()),
        game: None,
        shortcut: false,
        notes,
        changed: d.changed,
        changes: d.changes,
        entry: None,
        folders,
    })
}

/// Whether a program or a library of this name is loaded: Windows lets nobody
/// write to it then.
pub fn in_use(path: &Path) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    fs::File::options().write(true).open(path).is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
}

/// Held while something is changed: one setup at a time.
pub fn lock(c: &Computer) -> Result<fs::File, String> {
    let path = c.temp.join("MapMasterSetup.lock");
    let f = fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(fs::TryLockError::WouldBlock) => Err("Another setup of MapMaster is at work. Wait for it to finish.".into()),
        Err(fs::TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
    }
}

/// Puts the entry of the programs' list back to what the note says it was.
fn undo<'a>(c: &'a Computer) -> impl FnMut(&Value) -> Result<(), String> + 'a {
    |note| {
        let was: Option<Entry> = serde_json::from_value(note["entry"].clone()).map_err(|e| e.to_string())?;
        c.registry.set(was.as_ref())
    }
}

/// Removes those of the folders that have nothing in them.
fn remove_empty(folders: &[PathBuf]) {
    for f in folders {
        let _ = fs::remove_dir(f);
    }
}

/// Repairs what an interrupted setup left. Returns what to say about it.
pub fn recover(c: &Computer, disk: &dyn Disk) -> Result<Option<String>, String> {
    if !c.local.join(WORK).is_dir() {
        return Ok(None);
    }
    if let Some(p) = c.game_running() {
        return Err(format!("An earlier setup was cut short and has to be repaired, but {p} is running. Close the game first."));
    }
    let t = Txn { disk, roots: vec![c.local.clone()], work: WORK };
    // The folders a complete removal was to take away once they are empty.
    let folders = fs::read(c.local.join(WORK).join("journal.json"))
        .ok()
        .and_then(|t| serde_json::from_slice::<Value>(&t).ok())
        .and_then(|j| serde_json::from_value::<Vec<PathBuf>>(j["note"]["folders"].clone()).ok())
        .unwrap_or_default();
    let done = t.recover(&mut undo(c))?;
    if done == Recovered::TidiedUp {
        remove_empty(&folders);
    }
    Ok((done == Recovered::TakenBack).then(|| "An earlier setup had been cut short. It was taken back: everything is as it was before it.".into()))
}

/// Does what was planned, all of it or nothing. Returns what happened. The
/// [lock] has to be held since before the plan was made.
pub fn carry_out(c: &Computer, plan: Plan, disk: &dyn Disk) -> Result<Vec<String>, String> {
    if let Some(p) = c.game_running() {
        return Err(format!("{p} is running. Close the game and try again."));
    }
    let used = plan.changes.iter().filter(|(_, ch)| ch.before.is_some()).map(|(root, ch)| at(root, &ch.path)).find(|p| in_use(p));
    if let Some(p) = used {
        return Err(format!("{} is in use. Close MapMaster Studio and try again.", p.display()));
    }
    // The first root holds the journal, where every setup finds it.
    let mut roots = vec![c.local.clone()];
    let changes = plan
        .changes
        .into_iter()
        .map(|(root, mut ch)| {
            ch.root = roots.iter().position(|r| *r == root).unwrap_or_else(|| {
                roots.push(root);
                roots.len() - 1
            });
            ch
        })
        .collect();
    let was = c.registry.read()?;
    let t = Txn { disk, roots, work: WORK };
    let mut finish = || if was == plan.entry { Ok(()) } else { c.registry.set(plan.entry.as_ref()) };
    t.commit(changes, json!({"entry": was, "folders": plan.folders}), &mut finish, &mut undo(c))?;
    remove_empty(&plan.folders);

    let app = plan.app.display();
    let mut said = vec![match &plan.kind {
        Kind::New => format!("MapMaster {} is installed in {app}.", version(&plan.entry)),
        Kind::Update { from } => format!("MapMaster in {app} is updated from {from} to {}.", version(&plan.entry)),
        Kind::Older { from } => format!("MapMaster in {app} went back from {from} to {}.", version(&plan.entry)),
        Kind::Repair => format!("MapMaster {} in {app} is as it should be.", version(&plan.entry)),
        Kind::Uninstall if plan.app.is_dir() => format!("MapMaster is removed. Files that are not its own are still in {app}."),
        Kind::Uninstall => "MapMaster is removed.".into(),
    }];
    if plan.kind != Kind::Uninstall {
        said.push(match &plan.runtime {
            Runtime::Into(m) => format!("The Runtime is in {}. The game reads it when it starts.", m.display()),
            Runtime::Stays(why) => format!("The Runtime was left as it is. {why}"),
            Runtime::Without(why) => format!("The Runtime is not installed. {why}"),
        });
    }
    said.extend(plan.notes);
    Ok(said)
}

fn version(entry: &Option<Entry>) -> &str {
    entry.as_ref().and_then(|e| e["DisplayVersion"].as_str()).unwrap_or("")
}

#[cfg(all(test, windows))]
#[path = "setup_tests.rs"]
mod tests;

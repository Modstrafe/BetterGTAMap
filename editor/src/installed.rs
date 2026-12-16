//! The packages in the mod's folder: what is there, what the mod will do with
//! each at the next start of the game, and putting them in, switching them off
//! and on, updating, rolling back and taking them out.
//!
//! The mod decides for itself (`mods/shop/src/package.cpp`, `add_folder`). The
//! same rules are followed here step by step, so that the answer is known before
//! the mod reads the folder; `tests/property_contract.cpp --mod-folder` lets the
//! mod's own code judge the same folders (see the tests).
//!
//! ```text
//! packages\*.mmgta, *.vodka     read by the mod
//! packages\disabled\            switched off: named by the mod and left alone
//! packages\.cache\              the mod's: unpacked pictures
//! packages\.previous\           the mod's: the last copy of each that worked
//! packages\.manager\kept\       ours: replaced versions and removed packages
//! packages\.manager\work\       ours: a change under way (see `txn`)
//! ```
//!
//! Only `packages\` is ever written to. What the player bought is in `saves\`
//! and stays there whatever happens to a package.

use crate::{
    capability::Table,
    package::v2::{self, Manifest, Opened},
    txn::{self, Change, Disk, Recovered, Txn},
};
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

const WORK: &str = ".manager/work";
const KEPT: &str = ".manager/kept";
const LOCK: &str = ".manager/lock";
const OFF: &str = "disabled/";
/// How many replaced versions of one package are kept.
pub const KEEP: usize = 5;
/// The game's app shows at most this many of the mod's listings.
pub const LISTINGS: usize = 16;

/// What the mod does with a package at the next start of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Taken.
    On,
    /// In the `disabled` folder.
    Off,
    /// Not a package, cut short or changed after it was made.
    Damaged,
    /// Only the changes to another version; the mod takes whole packages.
    PartOnly,
    NewerModNeeded,
    OtherGameBuild,
    /// It requires something this version of the mod cannot do.
    CannotDo,
    /// Not itself: the mod uses the last copy of it that worked.
    LastCopy,
    /// Another file holds a higher version of the same package.
    Older,
    /// Another file holds the same package.
    Twice,
    PackageMissing,
    /// It and another package say they cannot be used together.
    Incompatible,
    /// One of its property ids is taken.
    IdTaken,
    /// A property in it is not as the mod needs it.
    BadContent,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::On => "On",
            State::Off => "Off",
            State::Damaged => "Damaged",
            State::PartOnly => "Only a change",
            State::NewerModNeeded => "Newer mod needed",
            State::OtherGameBuild => "Wrong game build",
            State::CannotDo => "Not supported",
            State::LastCopy => "Last copy used",
            State::Older => "Older version",
            State::Twice => "There twice",
            State::PackageMissing => "Package missing",
            State::Incompatible => "Incompatible",
            State::IdTaken => "ID conflict",
            State::BadContent => "Unusable content",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub for_sale: bool,
}

/// What can be said of a package without looking at others.
#[derive(Clone, Debug, PartialEq)]
pub struct Contents {
    pub manifest: Manifest,
    pub properties: Vec<Listed>,
    pub pictures: usize,
    pub doors: usize,
    /// Why the mod would not take what is in it.
    pub problem: Option<String>,
    /// What the mod leaves out.
    pub notes: Vec<String>,
}

/// One file of the `packages` folder.
#[derive(Clone, Debug)]
pub struct Package {
    /// As the mod names it: `name.mmgta` or `disabled/name.mmgta`.
    pub file: String,
    pub on: bool,
    pub contents: Option<Contents>,
    pub state: State,
    /// Why it is not taken; for one that is off, why it would not be.
    pub reason: String,
    pub size: u64,
    /// What the mod said of it when the game was started last.
    pub last_run: Option<String>,
}

impl Package {
    pub fn id(&self) -> &str {
        self.contents.as_ref().map_or("", |c| &c.manifest.id)
    }
    pub fn version(&self) -> &str {
        self.contents.as_ref().map_or("", |c| &c.manifest.version)
    }
    pub fn name(&self) -> &str {
        self.contents.as_ref().map(|c| c.manifest.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(&self.file)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another version took its place.
    Replaced,
    Removed {
        was_on: bool,
    },
}

/// A file that was replaced or removed and can be put back.
#[derive(Clone, Debug)]
pub struct Kept {
    /// Its place under `packages`.
    pub path: String,
    /// The name it had.
    pub file: String,
    pub why: Why,
    number: u32,
    pub contents: Option<Contents>,
    sha256: String,
}

impl Kept {
    pub fn id(&self) -> &str {
        self.contents.as_ref().map_or("", |c| &c.manifest.id)
    }
    pub fn version(&self) -> &str {
        self.contents.as_ref().map_or("", |c| &c.manifest.version)
    }
}

/// Everything there is to show.
#[derive(Clone, Debug, Default)]
pub struct Overview {
    pub packages: Vec<Package>,
    /// The newest first.
    pub kept: Vec<Kept>,
    pub warnings: Vec<String>,
    pub switches: Switches,
    /// When the mod last read the folder, as it wrote it down.
    pub last_run: String,
}

impl Overview {
    pub fn older<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Kept> {
        self.kept.iter().filter(move |k| !id.is_empty() && k.why == Why::Replaced && k.id() == id)
    }
    pub fn removed(&self) -> impl Iterator<Item = &Kept> {
        self.kept.iter().filter(|k| k.why != Why::Replaced)
    }
}

/// How a package from a file compares with what is there.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    New,
    Newer { from: String },
    Older { from: String },
    SameVersion,
    TheSame,
}

/// A package to be put in, looked at first.
#[derive(Clone, Debug)]
pub struct Offer {
    bytes: Vec<u8>,
    pub file: PathBuf,
    pub contents: Contents,
    pub kind: Kind,
    /// It was only the changes to this version; they were put into it.
    pub change_to: Option<String>,
    /// What the mod would do with it.
    pub state: State,
    pub reason: String,
    /// What becomes of the other packages.
    pub others: Vec<String>,
}

// ---- reading, as the mod reads ----------------------------------------------------------

/// JSON as the mod's own reader takes it: with comments and a comma too many.
fn lenient(text: &[u8]) -> Result<Value, String> {
    let text = String::from_utf8_lossy(text);
    let text = text.trim_start_matches('\u{feff}');
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match (c, rest.peek()) {
            ('"', _) => {
                out.push(c);
                while let Some(c) = rest.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(rest.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            ('/', Some('/')) => while rest.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) => {
                rest.next();
                let mut last = ' ';
                for c in rest.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            (']' | '}', _) => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    serde_json::from_str(&out).map_err(|e| format!("not JSON: {e}"))
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn given<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|x| !x.is_null())
}

fn within(v: &Value, limit: f64) -> bool {
    v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= limit)
}

fn point(v: &Value, limit: f64) -> bool {
    v.as_array().is_some_and(|a| a.len() == 3 && a.iter().all(|x| within(x, limit)))
}

/// `add_premises_file` of the mod's catalog: a property, or why it is none.
fn premises(p: &Value) -> Result<Listed, String> {
    if p.get("format").and_then(Value::as_f64) != Some(1.0) {
        return Err("a property's \"format\" is not 1".into());
    }
    let (id, name) = (str_of(p, "id"), str_of(p, "name"));
    if !crate::model::id_is_valid(id) {
        return Err("a property without a usable \"id\"".into());
    }
    if name.is_empty() {
        return Err(format!("{id}: no \"name\""));
    }
    let for_sale = match given(p, "for_sale") {
        None => true,
        Some(v) => v.as_bool().ok_or_else(|| format!("{id}: \"for_sale\" is not true or false"))?,
    };
    match given(p, "price") {
        None if !for_sale => {}
        Some(v) if v.as_f64().is_some_and(|x| x >= 0.0) => {}
        _ => return Err(format!("{id}: \"price\" is not a number of 0 or more")),
    }
    let props = p.get("props").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    if given(p, "position").is_some_and(|v| !point(v, f64::MAX))
        || props.iter().any(|x| str_of(x, "model").is_empty() || given(x, "offset").is_some_and(|v| !point(v, f64::MAX)))
    {
        return Err(format!("{id}: its position or one of its props is not usable"));
    }
    Ok(Listed { id: id.into(), name: name.into(), for_sale })
}

/// `property_problem` of the mod's package reader: stricter than the catalog.
fn property_of_package(p: &Value, pkg: &Opened) -> Result<Listed, String> {
    if !p.is_object() {
        return Err("a property is not a JSON object".into());
    }
    let id = str_of(p, "id");
    if !v2::package_id_is_valid(id) {
        return Err("a property's \"id\" is empty, too long or holds other than letters, digits, '.', '_', '-'".into());
    }
    let fail = |why: &str| Err(format!("{id}: {why}"));
    let name = str_of(p, "name");
    if name.is_empty() || name.len() > 95 || str_of(p, "place").len() > 95 {
        return fail("its name (required) and area may be at most 95 bytes");
    }
    if given(p, "price").is_some_and(|v| !within(v, 1e12)) {
        return fail("\"price\" is not a usable number");
    }
    if given(p, "position").is_some_and(|v| !point(v, 100_000.0)) || given(p, "heading").is_some_and(|v| !within(v, 100_000.0)) {
        return fail("its position or heading is not usable");
    }
    if let Some(props) = given(p, "props") {
        let Some(props) = props.as_array() else { return fail("\"props\" is not a list") };
        if props.len() > v2::MAX_PROPS {
            return fail(&format!("more than {} props", v2::MAX_PROPS));
        }
        for x in props {
            let model = str_of(x, "model");
            if model.is_empty() || model.len() > 64 || !model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return fail(&format!("\"{model}\" is not a model name"));
            }
            if given(x, "offset").is_some_and(|v| !point(v, 10_000.0)) || given(x, "heading").is_some_and(|v| !within(v, 100_000.0)) {
                return fail(&format!("the place of {model} is not usable"));
            }
        }
    }
    let picture = str_of(p, "picture");
    if !picture.is_empty() {
        match pkg.find(picture).filter(|_| picture.starts_with("photography/")) {
            None => return fail(&format!("its picture \"{picture}\" is not a photography/ entry of the package")),
            Some(e) if e.data.len() <= 8 || !e.data.starts_with(b"\x89PNG\r\n\x1a\n") => return fail(&format!("{picture} is not a PNG picture")),
            _ => {}
        }
    }
    premises(p)
}

/// The parts of a package that this version of the mod names and leaves out.
const NOT_APPLIED: [(&str, &str, &str); 3] = [
    ("doors/definitions.json", "door.access", "door plan(s)"),
    ("vehicles/presets.json", "vehicle.customize", "vehicle preset(s)"),
    ("commerce/tuning.json", "tuning.listing", "tuning package(s)"),
];

fn contents_of(pkg: &Opened, caps: &Table) -> Contents {
    let mut c = Contents { manifest: pkg.manifest.clone(), properties: Vec::new(), pictures: 0, doors: 0, problem: None, notes: Vec::new() };
    c.pictures = pkg.entries.iter().filter(|e| e.path.starts_with("photography/")).count();
    if let Some(e) = pkg.find("doors/definitions.json") {
        c.doors = lenient(&e.data).ok().and_then(|v| v.get("doors")?.as_array().map(Vec::len)).unwrap_or(0);
    }
    for (path, need, what) in NOT_APPLIED {
        if pkg.find(path).is_some() {
            let why = caps.why_not(need).unwrap_or_else(|| format!("{need} is not implemented in this version of the mod"));
            c.notes.push(format!("The {what} in it are not applied: {why}"));
        }
    }
    for e in &pkg.entries {
        if e.path != "commerce/properties.json" && !e.path.starts_with("photography/") && NOT_APPLIED.iter().all(|(p, ..)| *p != e.path) {
            c.notes.push(format!("{} is not known to this version of the mod", e.path));
        }
    }
    if pkg.manifest.game_builds.is_empty() {
        c.notes.push("Its creator did not check it against any build of the game.".into());
    }
    let Some(e) = pkg.find("commerce/properties.json") else { return c };
    let list = lenient(&e.data).and_then(|v| v.get("properties").and_then(Value::as_array).cloned().ok_or_else(|| "it has no \"properties\" list".into()));
    match list {
        Err(e) => c.problem = Some(format!("commerce/properties.json: {e}")),
        Ok(list) if list.len() > v2::MAX_PROPERTIES => c.problem = Some(format!("more than {} properties in one package", v2::MAX_PROPERTIES)),
        Ok(list) => {
            for p in &list {
                match property_of_package(p, pkg) {
                    Ok(l) => c.properties.push(l),
                    Err(e) => {
                        c.problem = Some(e);
                        break;
                    }
                }
            }
        }
    }
    c
}

/// The ids the mod knows before it reads any package, and who has them.
#[derive(Default)]
struct Base {
    ids: HashMap<String, String>,
    listings: usize,
    warnings: Vec<String>,
    switches: Switches,
    /// The mod's own copies of what worked.
    copies: Vec<Found>,
}

fn base_of(folder: &Path) -> Base {
    let mut base = Base::default();
    let mut doc = Value::Null;
    if let Ok(text) = fs::read(folder.join("catalog.json")) {
        match lenient(&text) {
            Ok(v) => doc = v,
            Err(e) => base.warnings.push(format!("catalog.json could not be read ({e}); the mod then sells nothing of it.")),
        }
    }
    let list = |v: &Value, key: &str| v.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut items = Vec::new();
    for app in list(&doc, "apps") {
        list(&app, "categories").iter().for_each(|c| items.extend(list(c, "items")));
        items.extend(list(&app, "items"));
    }
    list(&doc, "categories").iter().for_each(|c| items.extend(list(c, "items")));
    for i in items {
        let kind = i.get("type").and_then(Value::as_str).unwrap_or("vehicle");
        let usable = i.get("price").and_then(Value::as_f64).is_some_and(|p| p >= 0.0)
            && match kind {
                "vehicle" => given(&i, "model").is_some() || given(&i, "model_hash").is_some(),
                "property" => true,
                _ => !str_of(&i, "proc").is_empty(),
            };
        let id = str_of(&i, "id");
        if usable && !id.is_empty() && !base.ids.contains_key(id) {
            base.listings += usize::from(kind == "property");
            base.ids.insert(id.into(), "catalog.json".into());
        }
    }
    let mut files: Vec<PathBuf> = fs::read_dir(folder.join("premises"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
        .collect();
    files.sort();
    for path in files {
        let Some(p) = fs::read(&path).ok().and_then(|t| premises(&lenient(&t).ok()?).ok()) else { continue };
        if !base.ids.contains_key(&p.id) {
            base.listings += usize::from(p.for_sale);
            base.ids.insert(p.id, format!("premises\\{}", path.file_name().unwrap_or_default().to_string_lossy()));
        }
    }
    base
}

/// What the mod's `shop.json` says about packages. Left out means no, as in
/// `features.cpp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// The folder is looked at while the game runs.
    pub live: bool,
    /// The higher version wins, and the last copy that worked stands in.
    pub updates: bool,
}

impl Switches {
    fn of(folder: &Path) -> Switches {
        let doc = fs::read(folder.join("shop.json")).ok().and_then(|t| lenient(&t).ok()).unwrap_or_default();
        let on = |key: &str| doc.get(key).and_then(|v| v.as_bool().or_else(|| v.get("on")?.as_bool())).unwrap_or(false);
        Switches { live: on("package_live_reload"), updates: on("package_updates") }
    }

    /// When the mod reads a change.
    pub fn when(self) -> &'static str {
        if self.live {
            "within seconds while the game runs, else at its next start"
        } else {
            "at the next start of the game"
        }
    }
}

/// A file as [`judge`] sees it.
#[derive(Clone, Copy)]
struct Candidate<'a> {
    file: &'a str,
    contents: Result<&'a Contents, &'a str>,
    sha256: &'a str,
}

impl Candidate<'_> {
    fn id(&self) -> &str {
        self.contents.map_or("", |c| &c.manifest.id)
    }
    fn version(&self) -> &str {
        self.contents.map_or("", |c| &c.manifest.version)
    }
    fn is_at_least(&self, version: &str) -> bool {
        self.contents.is_ok_and(|c| version.is_empty() || v2::compare_versions(&c.manifest.version, version) != Ordering::Less)
    }
}

type Said = Option<(State, String)>;

fn is_on(said: &Said) -> bool {
    matches!(said, Some((State::On, _)))
}

/// Something of this package is used in the game.
fn is_used(state: State) -> bool {
    matches!(state, State::On | State::LastCopy)
}

/// What the mod decides about the files of the `packages` folder: `add_folder`
/// in `package.cpp`, in its order. `runtime` is the version of the mod there.
fn judge(files: &[Candidate], newest: bool, taken: &HashMap<String, String>, caps: &Table, runtime: &str) -> Vec<(State, String)> {
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by(|a, b| files[*a].file.encode_utf16().cmp(files[*b].file.encode_utf16()));
    let mut said: Vec<Said> = files.iter().map(|f| alone(f, caps, runtime)).collect();

    // Of two files with one package the first by name, or the higher version.
    let sound: Vec<usize> = order.iter().copied().filter(|i| said[*i].is_none()).collect();
    for &i in &sound {
        let higher = |a: usize, b: usize| newest && v2::compare_versions(files[a].version(), files[b].version()) == Ordering::Greater;
        let same = sound.iter().copied().filter(|o| files[*o].id() == files[i].id());
        let best = same.reduce(|best, o| if higher(o, best) { o } else { best }).unwrap_or(i);
        if best == i {
            continue;
        }
        said[i] = Some(if higher(best, i) {
            (State::Older, format!("{} holds version {} of this package ({}), which is used.", files[best].file, files[best].version(), files[i].id()))
        } else {
            (State::Twice, format!("{} holds the same package ({}); one file is enough.", files[best].file, files[i].id()))
        });
    }
    // In rounds: a package after those it depends on.
    let mut taken = taken.clone();
    let there = |said: &[Said], want: &(String, String)| files.iter().zip(said).any(|(f, s)| is_on(s) && f.id() == want.0 && f.is_at_least(&want.1));
    loop {
        let mut progress = false;
        for &i in &order {
            let (None, Ok(c)) = (&said[i], files[i].contents) else { continue };
            if !c.manifest.dependencies.iter().all(|d| there(&said, d)) {
                continue;
            }
            progress = true;
            let m = &c.manifest;
            let clash = order
                .iter()
                .rev()
                .find(|o| is_on(&said[**o]) && files[**o].contents.is_ok_and(|t| m.conflicts.contains(&t.manifest.id) || t.manifest.conflicts.contains(&m.id)));
            let mut own: Vec<&str> = Vec::new();
            let double = c.properties.iter().find_map(|p| {
                let who = taken.get(&p.id).cloned().or_else(|| own.contains(&p.id.as_str()).then(|| "another property of this package".into()));
                own.push(&p.id);
                who.map(|w| (&p.id, w))
            });
            said[i] = Some(if let Some(&o) = clash {
                let other = format!("{} ({})", files[o].file, files[o].id());
                (State::Incompatible, format!("It and {other} say they cannot be used together; the one that comes first by file name stays."))
            } else if let Some(why) = &c.problem {
                (State::BadContent, format!("{why}."))
            } else if let Some((id, who)) = double {
                (State::IdTaken, format!("The property ID {id} is taken by {who}. An ID may be used once."))
            } else {
                for p in &c.properties {
                    taken.insert(p.id.clone(), format!("the package {} ({})", m.id, files[i].file));
                }
                (State::On, String::new())
            });
        }
        if !progress {
            break;
        }
    }
    let missing = |c: &Contents| -> Vec<String> {
        let open = c.manifest.dependencies.iter().filter(|d| !there(&said, d));
        open.map(|(id, version)| if version.is_empty() { id.clone() } else { format!("{id} {version} or newer") }).collect()
    };
    files
        .iter()
        .zip(&said)
        .map(|(f, s)| match (s, f.contents) {
            (Some(s), _) => s.clone(),
            (None, Ok(c)) => (State::PackageMissing, format!("It needs a package that is not there, is off or is not taken: {}.", missing(c).join(", "))),
            (None, Err(e)) => (State::Damaged, e.to_string()),
        })
        .collect()
}

/// [`judge`] with what stands in for a file that cannot be used: another file of
/// the package, or its copy among `copies`. The loop at the end of `add_folder`.
fn settle(files: &[Candidate], copies: &[Candidate], newest: bool, taken: &HashMap<String, String>, caps: &Table, runtime: &str) -> Vec<(State, String)> {
    struct Row<'a> {
        of: usize,
        copy: bool,
        it: Candidate<'a>,
        struck: bool,
        said: (State, String),
    }
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by(|a, b| files[*a].file.encode_utf16().cmp(files[*b].file.encode_utf16()));
    let row = |of: usize, copy: bool, it| Row { of, copy, it, struck: false, said: (State::Damaged, String::new()) };
    let mut all: Vec<Row> = order.iter().map(|i| row(*i, false, files[*i])).collect();
    let second = |s: State| matches!(s, State::Twice | State::Older);
    let for_others = |s: State| matches!(s, State::PackageMissing | State::Incompatible | State::IdTaken);
    let copy_for = |r: &Row| -> Option<Candidate> {
        if r.copy {
            return None;
        }
        let usable = |c: &&Candidate| c.sha256 != r.it.sha256 && c.contents.is_ok() && (r.it.contents.is_err() || c.id() == r.it.id());
        if let Some(same) = copies.iter().find(|c| c.file == r.it.file) {
            return Some(same).filter(usable).copied();
        }
        // A file with a new name: the copy of the same package whose file is gone.
        r.it.contents.ok()?;
        copies.iter().filter(|c| files.iter().all(|f| f.file != c.file)).find(usable).copied()
    };
    loop {
        let on: Vec<usize> = (0..all.len()).filter(|k| !all[*k].struck).collect();
        let now: Vec<Candidate> = on.iter().map(|k| all[*k].it).collect();
        for (k, said) in on.iter().zip(judge(&now, newest, taken, caps, runtime)) {
            all[*k].said = said;
        }
        // What is wrong in a package itself comes first: those that need it may
        // be content with what takes its place.
        let next = [false, true].into_iter().flat_map(|others| on.iter().map(move |k| (others, *k))).find_map(|(others, k)| {
            let r = &all[k];
            if r.said.0 == State::On || second(r.said.0) || for_others(r.said.0) != others {
                return None;
            }
            let copy = copy_for(r);
            let another = newest && r.it.contents.is_ok() && on.iter().any(|o| second(all[*o].said.0) && all[*o].it.id() == r.it.id());
            (copy.is_some() || another).then_some((k, copy))
        });
        let Some((k, copy)) = next else { break };
        all[k].struck = true;
        if let Some(c) = copy {
            let of = all[k].of;
            all.insert(k + 1, row(of, true, c));
        }
    }
    let one = |i: usize, copy: bool| all.iter().find(|r| r.of == i && r.copy == copy);
    (0..files.len())
        .map(|i| {
            let said = one(i, false).map(|r| r.said.clone()).unwrap_or((State::Damaged, String::new()));
            match one(i, true) {
                Some(c) if c.said.0 == State::On => {
                    (State::LastCopy, format!("{} The last copy that worked, version {}, is used instead.", said.1, c.it.version()))
                }
                _ => said,
            }
        })
        .collect()
}

/// What can be told from one package alone; `None`: nothing against it.
fn alone(file: &Candidate, caps: &Table, runtime: &str) -> Said {
    let m = match file.contents {
        Ok(c) => &c.manifest,
        Err(e) => return Some((State::Damaged, e.to_string())),
    };
    if let Some((id, version)) = &m.base {
        return Some((State::PartOnly, format!("It holds only the changes to {id} {version}. \"Install...\" puts them into that package.")));
    }
    if !m.runtime.is_empty() && v2::compare_versions(runtime, &m.runtime) == Ordering::Less {
        return Some((State::NewerModNeeded, format!("It needs version {} of the mod or newer; this is {runtime}.", m.runtime)));
    }
    if !m.game_builds.is_empty() && !caps.builds.is_empty() && !caps.builds.iter().any(|b| m.game_builds.contains(&b.id)) {
        let ours: Vec<&str> = caps.builds.iter().map(|b| b.id.as_str()).collect();
        return Some((
            State::OtherGameBuild,
            format!("It was made for build {} of the game; the mod works with {}.", m.game_builds.join(", "), ours.join(", ")),
        ));
    }
    m.requires.iter().find_map(|need| caps.why_not(need)).map(|why| (State::CannotDo, format!("It requires something the mod cannot do: {why}")))
}

// ---- the folder -------------------------------------------------------------------------

struct Found {
    file: String,
    contents: Result<Contents, String>,
    size: u64,
    sha256: String,
}

impl Found {
    fn on(&self) -> bool {
        !self.file.starts_with(OFF)
    }
    fn id(&self) -> &str {
        self.contents.as_ref().map_or("", |c| &c.manifest.id)
    }
    fn version(&self) -> &str {
        self.contents.as_ref().map_or("", |c| &c.manifest.version)
    }
    /// The name without `disabled/`.
    fn name(&self) -> &str {
        self.file.strip_prefix(OFF).unwrap_or(&self.file)
    }
}

fn load(path: &Path, caps: &Table) -> (Result<Contents, String>, u64, String) {
    let size = path.metadata().map_or(0, |m| m.len());
    let hash = txn::hash_of(path).ok().flatten().unwrap_or_default();
    let contents = if size > v2::MAX_FILE {
        Err(format!("It is larger than {} MiB.", v2::MAX_FILE >> 20))
    } else {
        fs::read(path).map_err(|e| format!("It cannot be read: {e}")).and_then(|b| opened(&b)).map(|p| contents_of(&p, caps))
    };
    (contents, size, hash)
}

fn opened(bytes: &[u8]) -> Result<Opened, String> {
    v2::open(bytes).map_err(|e| format!("It cannot be opened: {e}."))
}

/// Names Windows keeps for devices, whatever follows the dot.
fn is_device(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.as_bytes()[3].is_ascii_digit())
}

/// A file name as its stem and its extension.
fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or((name, v2::EXT))
}

fn gone(path: &str, sha256: &str) -> Change {
    Change { root: 0, path: path.into(), before: Some(sha256.into()), after: None }
}

fn added(path: String, bytes: Vec<u8>) -> Change {
    Change { root: 0, path, before: None, after: Some(bytes) }
}

/// The packages of one copy of the mod.
pub struct Manager {
    /// The mod's folder (`...\mods\VodkaShop`).
    pub folder: PathBuf,
    caps: Table,
    /// The version of the mod there, as it last said.
    runtime: String,
    disk: Box<dyn Disk>,
}

impl Manager {
    /// Opens the folder. A change that was cut short is taken back first, and
    /// the second value says so.
    pub fn open(folder: &Path) -> Result<(Manager, Option<String>), String> {
        Manager::open_on(folder, Box::new(txn::RealDisk))
    }

    fn open_on(folder: &Path, disk: Box<dyn Disk>) -> Result<(Manager, Option<String>), String> {
        if !folder.is_dir() {
            return Err(format!("{} is not a folder", folder.display()));
        }
        // Packages are checked against the built-in table, as in the mod.
        let caps = Table::built_in();
        let report = fs::read(folder.join("capabilities.json")).ok().and_then(|t| lenient(&t).ok());
        let runtime = report.as_ref().map(|r| str_of(r, "runtime")).filter(|r| !r.is_empty()).unwrap_or(&caps.runtime).to_string();
        let m = Manager { folder: folder.to_path_buf(), caps, runtime, disk };
        let mut said = None;
        if txn::at(&m.packages(), WORK).is_dir() {
            let _lock = m.lock()?;
            if m.txn().recover(&mut txn::nothing)? == Recovered::TakenBack {
                said = Some("A change to the packages had been cut short. It was taken back: everything is as it was before it.".to_string());
            }
        }
        Ok((m, said))
    }

    /// The folder the mod reads.
    pub fn packages(&self) -> PathBuf {
        v2::packages_dir(&self.folder)
    }

    fn txn(&self) -> Txn<'_> {
        Txn { disk: &*self.disk, roots: vec![self.packages()], work: WORK }
    }

    fn commit(&self, changes: Vec<Change>) -> Result<(), String> {
        self.txn().commit(changes, Value::Null, &mut || Ok(()), &mut txn::nothing)
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        fs::read(txn::at(&self.packages(), path)).map_err(|e| format!("{path}: {e}"))
    }

    /// Held while the folder is changed: one program at a time.
    fn lock(&self) -> Result<fs::File, String> {
        let path = txn::at(&self.packages(), LOCK);
        let file = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::File::create(&path)).map_err(|e| format!("{}: {e}", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(fs::TryLockError::WouldBlock) => Err("Another MapMaster Studio is changing the packages. Try again in a moment.".into()),
            Err(fs::TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
        }
    }

    fn found(&self) -> Vec<Found> {
        let mut out = self.found_in(&self.packages(), "");
        out.extend(self.found_in(&self.packages().join("disabled"), OFF));
        out
    }

    fn found_in(&self, dir: &Path, prefix: &str) -> Vec<Found> {
        let mut files: Vec<PathBuf> =
            fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && v2::is_package_path(p)).collect();
        files.sort();
        let found = |path: PathBuf| {
            let (contents, size, sha256) = load(&path, &self.caps);
            Found { file: format!("{prefix}{}", path.file_name().unwrap_or_default().to_string_lossy()), contents, size, sha256 }
        };
        files.into_iter().map(found).collect()
    }

    fn kept(&self) -> Vec<Kept> {
        let mut out = Vec::new();
        for e in fs::read_dir(txn::at(&self.packages(), KEPT)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_suffix(".kept") else { continue };
            let mut parts = rest.splitn(3, '-');
            let (Some(number), Some(why), Some(file)) = (parts.next().and_then(|n| n.parse().ok()), parts.next(), parts.next()) else { continue };
            let why = match why {
                "replaced" => Why::Replaced,
                "removed" => Why::Removed { was_on: true },
                "removedoff" => Why::Removed { was_on: false },
                _ => continue,
            };
            let (contents, _, sha256) = load(&e.path(), &self.caps);
            out.push(Kept { path: format!("{KEPT}/{name}"), file: file.into(), why, number, contents: contents.ok(), sha256 });
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.number));
        // What `--package install-delta` kept before a change was put in.
        for e in fs::read_dir(self.packages().join(".rollback")).into_iter().flatten().flatten().filter(|e| v2::is_package_path(&e.path())) {
            let name = e.file_name().to_string_lossy().into_owned();
            let (contents, _, sha256) = load(&e.path(), &self.caps);
            out.push(Kept { path: format!(".rollback/{name}"), file: name, why: Why::Replaced, number: 0, contents: contents.ok(), sha256 });
        }
        out
    }

    /// What the mod would do with these files, each taken as switched on.
    fn judged(&self, files: &[&Found], base: &Base) -> Vec<(State, String)> {
        fn seen(f: &Found) -> Candidate<'_> {
            Candidate { file: f.name(), contents: f.contents.as_ref().map_err(String::as_str), sha256: &f.sha256 }
        }
        let c: Vec<Candidate> = files.iter().map(|f| seen(f)).collect();
        let copies: Vec<Candidate> = base.copies.iter().map(seen).collect();
        settle(&c, &copies, base.switches.updates, &base.ids, &self.caps, &self.runtime)
    }

    /// What the mod knows before it reads a package.
    fn base(&self) -> Base {
        let mut base = base_of(&self.folder);
        base.switches = Switches::of(&self.folder);
        if base.switches.updates {
            base.copies = self.found_in(&self.packages().join(".previous"), "");
        }
        base
    }

    pub fn overview(&self) -> Overview {
        let found = self.found();
        let base = self.base();
        let on: Vec<&Found> = found.iter().filter(|f| f.on()).collect();
        let mut said = self.judged(&on, &base).into_iter();
        let report = fs::read(self.folder.join("packages-state.json")).ok().and_then(|t| lenient(&t).ok()).unwrap_or_default();
        let told = |file: &str| {
            let entry = report.get("packages")?.as_array()?.iter().find(|p| str_of(p, "file") == file)?;
            Some(match str_of(entry, "state") {
                "active" => "taken".to_string(),
                "disabled" => "switched off".to_string(),
                _ => format!("refused: {}", str_of(entry, "reason")),
            })
        };
        let mut listings = base.listings;
        let switches = base.switches;
        let mut packages = Vec::new();
        for f in &found {
            let (state, reason) = if f.on() {
                said.next().unwrap_or((State::Damaged, String::new()))
            } else {
                // As if it were switched on.
                let with: Vec<&Found> = on.iter().copied().chain([f]).collect();
                let (state, reason) = self.judged(&with, &base).pop().unwrap_or((State::Damaged, String::new()));
                (State::Off, if is_used(state) { String::new() } else { reason })
            };
            let contents = f.contents.as_ref().ok().cloned();
            if is_used(state) {
                listings += contents.iter().flat_map(|c| &c.properties).filter(|p| p.for_sale).count();
            }
            packages.push(Package { file: f.file.clone(), on: f.on(), contents, state, reason, size: f.size, last_run: told(&f.file) });
        }
        let mut warnings = base.warnings.clone();
        if listings > LISTINGS {
            warnings.push(format!("There are {listings} properties for sale; the game's app shows at most {LISTINGS} of the mod's."));
        }
        if self.runtime != self.caps.runtime {
            warnings.push(format!(
                "The mod in this folder is version {}; this Studio was made for {}. What is said here may differ from what the mod does.",
                self.runtime, self.caps.runtime
            ));
        }
        Overview { packages, kept: self.kept(), warnings, switches, last_run: str_of(&report, "time").to_string() }
    }

    /// Packages that are taken now and would not be with `after` in the folder.
    fn lost(&self, now: &[Found], after: &[&Found], except: &str) -> Vec<String> {
        let base = self.base();
        let before: Vec<&Found> = now.iter().filter(|f| f.on()).collect();
        let was: Vec<&str> = before.iter().zip(self.judged(&before, &base)).filter(|(_, s)| is_used(s.0)).map(|(f, _)| f.id()).collect();
        let then = after.iter().zip(self.judged(after, &base));
        then.filter(|(f, s)| !is_used(s.0) && f.id() != except && was.contains(&f.id()))
            .map(|(f, s)| format!("{} would no longer be taken. {}", f.id(), s.1))
            .collect()
    }

    /// What switching this package off or taking it out does to the others.
    pub fn without(&self, file: &str) -> Vec<String> {
        let now = self.found();
        let Some(gone) = now.iter().find(|f| f.file == file && f.on()) else { return Vec::new() };
        let after: Vec<&Found> = now.iter().filter(|f| f.on() && f.file != file).collect();
        self.lost(&now, &after, gone.id())
    }

    // ---- changes ------------------------------------------------------------------------

    /// Looks at a file before it is put in. Nothing is changed.
    pub fn offer(&self, file: &Path) -> Result<Offer, String> {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let size = file.metadata().map_err(|e| format!("{}: {e}", file.display()))?.len();
        if size > v2::MAX_FILE {
            return Err(format!("{name} is larger than {} MiB; the mod takes no such package", v2::MAX_FILE >> 20));
        }
        let mut bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        if bytes.trim_ascii_start().starts_with(b"{") {
            return Err(format!("{name} is a package of the first format, which the mod does not read. Import it into a project and export it again."));
        }
        let mut pkg = v2::open(&bytes).map_err(|e| format!("{name} is damaged or not a package: {e}"))?;
        let now = self.found();
        let mut change_to = None;
        if let Some((id, version)) = pkg.manifest.base.clone() {
            let there = now.iter().filter(|f| f.id() == id).max_by_key(|f| f.on());
            let there = there.ok_or_else(|| format!("{name} holds only the changes to {id} {version}, and that package is not installed"))?;
            bytes = v2::apply_delta(&opened(&self.read(&there.file)?)?, &pkg)?;
            pkg = v2::open(&bytes)?;
            change_to = Some(version);
        }
        let contents = contents_of(&pkg, &self.caps);
        let m = &contents.manifest;
        let kind = match now.iter().filter(|f| f.id() == m.id).max_by_key(|f| f.on()) {
            None => Kind::New,
            Some(f) if f.sha256 == txn::sha256(&bytes) => Kind::TheSame,
            Some(f) => match v2::compare_versions(&m.version, f.version()) {
                Ordering::Greater => Kind::Newer { from: f.version().into() },
                Ordering::Less => Kind::Older { from: f.version().into() },
                Ordering::Equal => Kind::SameVersion,
            },
        };
        let new = Found { file: self.place_for(&m.id, true, &now), contents: Ok(contents.clone()), size: bytes.len() as u64, sha256: String::new() };
        let after: Vec<&Found> = now.iter().filter(|f| f.on() && f.id() != m.id).chain([&new]).collect();
        let (state, reason) = self.judged(&after, &self.base()).pop().ok_or("nothing was judged")?;
        let others = self.lost(&now, &after, &m.id);
        Ok(Offer { bytes, file: file.to_path_buf(), contents, kind, change_to, state, reason, others })
    }

    /// Where a package of this id goes: over the file it has there, or under a
    /// free name of its own.
    fn place_for(&self, id: &str, on: bool, now: &[Found]) -> String {
        if let Some(f) = now.iter().find(|f| f.on() == on && f.id() == id) {
            return f.file.clone();
        }
        let stem = if is_device(id) { format!("package-{id}") } else { id.to_string() };
        self.free_name(on, &stem, v2::EXT)
    }

    fn free_name(&self, on: bool, stem: &str, ext: &str) -> String {
        let prefix = if on { "" } else { OFF };
        (1..)
            .map(|n| if n == 1 { format!("{prefix}{stem}.{ext}") } else { format!("{prefix}{stem}-{n}.{ext}") })
            .find(|p| !txn::at(&self.packages(), p).exists())
            .unwrap_or_default()
    }

    /// The change that keeps a file which is about to be replaced or removed.
    fn keep(&self, f: &Found, why: Why, number: u32) -> Result<Change, String> {
        const LARGEST: u64 = 256 << 20;
        if f.size > LARGEST {
            return Err(format!("{} is too large to be kept; delete it by hand", f.file));
        }
        let why = match why {
            Why::Replaced => "replaced",
            Why::Removed { was_on: true } => "removed",
            Why::Removed { was_on: false } => "removedoff",
        };
        // The end of a long name: it has the extension.
        let cut = f.name().char_indices().rev().nth(119).map_or(0, |(i, _)| i);
        Ok(added(format!("{KEPT}/{number:04}-{why}-{}.kept", &f.name()[cut..]), self.read(&f.file)?))
    }

    /// Puts `bytes` in as the package `id`; every file that held it is kept.
    /// `from`: the kept file they come from, which goes.
    fn put(&self, id: &str, bytes: Vec<u8>, on: bool, from: Option<&Kept>) -> Result<(), String> {
        let (now, kept) = (self.found(), self.kept());
        let mut number = kept.iter().map(|k| k.number).max().unwrap_or(0);
        let path = self.place_for(id, on, &now);
        let mut changes: Vec<Change> = from.iter().map(|k| gone(&k.path, &k.sha256)).collect();
        let mut before = None;
        for f in now.iter().filter(|f| f.id() == id) {
            number += 1;
            changes.push(self.keep(f, Why::Replaced, number)?);
            if f.file == path {
                before = Some(f.sha256.clone());
            } else {
                changes.push(gone(&f.file, &f.sha256));
            }
        }
        changes.push(Change { root: 0, path, before, after: Some(bytes) });
        // Only so many versions are kept.
        let old = kept.iter().filter(|k| k.why == Why::Replaced && k.id() == id && from.is_none_or(|f| f.path != k.path));
        changes.extend(old.skip(KEEP - 1).map(|k| gone(&k.path, &k.sha256)));
        self.commit(changes)
    }

    /// Puts a package in, over the version that is there. `on`: as one the mod
    /// reads; otherwise switched off, which is also possible for a package the
    /// mod would not take yet.
    pub fn install(&self, offer: &Offer, on: bool) -> Result<String, String> {
        let m = &offer.contents.manifest;
        if on && offer.state != State::On {
            return Err(format!("The mod would not take this package. {}", offer.reason));
        }
        if offer.kind == Kind::TheSame {
            return Err(format!("This very file of {} {} is installed already.", m.id, m.version));
        }
        let _lock = self.lock()?;
        self.put(&m.id, offer.bytes.clone(), on, None)?;
        Ok(match &offer.kind {
            Kind::New => format!("{} {} is in.", m.id, m.version),
            Kind::Newer { from } => format!("{} is updated from {from} to {}. The old version is kept.", m.id, m.version),
            Kind::Older { from } => format!("{} went back from {from} to {}. The newer version is kept.", m.id, m.version),
            _ => format!("{} {} is replaced. The earlier file is kept.", m.id, m.version),
        })
    }

    fn find(&self, file: &str) -> Result<Found, String> {
        self.found().into_iter().find(|f| f.file == file).ok_or_else(|| format!("{file} is no longer in {}", self.packages().display()))
    }

    /// Moves a package out of the `disabled` folder or into it. Returns its
    /// place now.
    pub fn switch(&self, file: &str, on: bool) -> Result<String, String> {
        let _lock = self.lock()?;
        let f = self.find(file)?;
        if f.on() == on {
            return Ok(f.file);
        }
        let (stem, ext) = split(f.name());
        let to = self.free_name(on, stem, ext);
        self.commit(vec![gone(file, &f.sha256), added(to.clone(), self.read(file)?)])?;
        Ok(to)
    }

    /// Takes a package out of the folder. It can be put back.
    pub fn remove(&self, file: &str) -> Result<(), String> {
        let _lock = self.lock()?;
        let f = self.find(file)?;
        let number = self.kept().iter().map(|k| k.number).max().unwrap_or(0) + 1;
        self.commit(vec![self.keep(&f, Why::Removed { was_on: f.on() }, number)?, gone(file, &f.sha256)])
    }

    /// Puts a replaced version or a removed package back. A version that is
    /// there now is kept in its turn.
    pub fn put_back(&self, kept: &Kept) -> Result<String, String> {
        let _lock = self.lock()?;
        let bytes = self.read(&kept.path)?;
        let was_on = kept.why != Why::Removed { was_on: false };
        if kept.contents.is_none() {
            // Damaged: back as it was, under its own name.
            let (stem, ext) = split(&kept.file);
            self.commit(vec![gone(&kept.path, &kept.sha256), added(self.free_name(was_on, stem, ext), bytes)])?;
            return Ok(format!("{} is back.", kept.file));
        }
        let now = self.found();
        let there: Vec<&Found> = now.iter().filter(|f| f.id() == kept.id()).collect();
        // Whether it is on is as with the version that is there.
        let on = if there.is_empty() { was_on } else { there.iter().any(|f| f.on()) };
        self.put(kept.id(), bytes, on, Some(kept))?;
        Ok(match there.first() {
            Some(f) => format!("{} is back at version {}; {} is kept.", kept.id(), kept.version(), f.version()),
            None => format!("{} {} is back.", kept.id(), kept.version()),
        })
    }

    /// Deletes a kept file for good.
    pub fn discard(&self, kept: &Kept) -> Result<(), String> {
        let _lock = self.lock()?;
        self.commit(vec![gone(&kept.path, &kept.sha256)])
    }
}

// ---- without a window -------------------------------------------------------------------

pub const USAGE: &str = "\
VodkaEdit --packages <mod folder> [list]          the packages there, and what the mod will do with each
VodkaEdit --packages <mod folder> check <file>    what putting this package in would do
VodkaEdit --packages <mod folder> install <file> [off]
VodkaEdit --packages <mod folder> on | off | remove <id or file>
VodkaEdit --packages <mod folder> back <id>       the last replaced version, or the removed package";

/// `--packages`: what the Packages screen does, without a window.
pub fn command(args: &[String]) -> Result<Vec<String>, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (Some(folder), rest) = (words.first(), words.get(1..).unwrap_or_default()) else { return Err(USAGE.into()) };
    let (m, said) = Manager::open(&crate::places::mod_folder_of(Path::new(folder)))?;
    let mut out: Vec<String> = said.into_iter().collect();
    let all = m.overview();
    let file_of = |what: &str| {
        let hits: Vec<&Package> = all.packages.iter().filter(|p| p.file == what || p.id() == what).collect();
        match hits[..] {
            [one] => Ok(one.file.clone()),
            [] => Err(format!("{what} is not in {}", m.packages().display())),
            _ => Err(format!("{what} is there in several files; name the file")),
        }
    };
    match *rest {
        [] | ["list"] => {
            for p in &all.packages {
                let reason = if p.reason.is_empty() { String::new() } else { format!(". {}", p.reason) };
                out.push(format!("{:<17} {} {} - {}{reason}", p.state.label(), p.id(), p.version(), p.file));
            }
            if all.packages.is_empty() {
                out.push(format!("No packages in {}", m.packages().display()));
            }
            for k in &all.kept {
                let why = if k.why == Why::Replaced { "replaced" } else { "removed" };
                out.push(format!("kept ({why})  {} {} - {}", k.id(), k.version(), k.file));
            }
            out.extend(all.warnings);
        }
        ["check", file] => {
            let o = m.offer(Path::new(file))?;
            let (c, m) = (&o.contents, &o.contents.manifest);
            let n = c.properties.len();
            out.push(format!(
                "{} {} by {}: {n} propert{}, {} picture(s), {} door plan(s)",
                m.id,
                m.version,
                m.creator,
                if n == 1 { "y" } else { "ies" },
                c.pictures,
                c.doors
            ));
            out.push(if o.state == State::On { "The mod will take it.".into() } else { format!("{}: {}", o.state.label(), o.reason) });
            out.extend(c.notes.iter().chain(&o.others).cloned());
        }
        ["install", file] | ["install", file, "off"] => out.push(m.install(&m.offer(Path::new(file))?, rest.len() == 2)?),
        [verb @ ("on" | "off"), what] => {
            out.push(format!("{} is now {verb}. The mod reads this {}.", m.switch(&file_of(what)?, verb == "on")?, all.switches.when()))
        }
        ["remove", what] => {
            m.remove(&file_of(what)?)?;
            out.push(format!("{what} is out. It can be put back; what was bought from it stays in the ownership record."));
        }
        ["back", id] => out.push(m.put_back(all.kept.iter().find(|k| k.id() == id).ok_or_else(|| format!("Nothing of {id} is kept"))?)?),
        _ => return Err(USAGE.into()),
    }
    Ok(out)
}

#[cfg(test)]
#[path = "installed_tests.rs"]
mod tests;

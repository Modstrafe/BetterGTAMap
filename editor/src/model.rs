//! The document model: premises and vehicles, read from and written to JSON.
//!
//! Known keys are read into typed fields; every other key is kept in `extra`
//! and written back after the known keys, so a load/save round trip never
//! loses data the editor does not understand.

use serde_json::{Map, Number, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const FORMAT: i64 = 1;

/// The kinds of premises the mod knows.
pub const KINDS: [&str; 7] = [
    "house",
    "apartment",
    "garage",
    "workshop",
    "lounge",
    "shop",
    "other",
];

/// The pocket holds at most $20,000 and must hold more than the price.
pub const POCKET_LIMIT: i64 = 19_999;

/// A prop's height above the ground is `dz + 1.0`: position z is the middle of
/// a standing character, one metre above the ground.
pub const GROUND_BELOW_POSITION: f64 = 1.0;

static NEXT_PROP_KEY: AtomicU64 = AtomicU64::new(1);

/// A key no other prop of this editor session has.
pub fn fresh_prop_key() -> u64 {
    NEXT_PROP_KEY.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct Prop {
    pub model: String,
    pub offset: [f64; 3],
    pub heading: f64,
    pub label: String,
    /// It is a door of one's own; written only when it is. What this version
    /// cannot read stays in `extra` as it was.
    pub swing: Option<crate::swing::Swing>,
    pub extra: Map<String, Value>,
    /// Runtime only: names this prop for the live preview while the editor
    /// runs. Never read from or written to the premises file; a clone (undo
    /// snapshots) keeps it, a duplicate gets a fresh one.
    pub key: u64,
}

/// Two props are equal when their file content is equal; the runtime key is
/// not content.
impl PartialEq for Prop {
    fn eq(&self, o: &Self) -> bool {
        self.model == o.model
            && self.offset == o.offset
            && self.heading == o.heading
            && self.label == o.label
            && self.swing == o.swing
            && self.extra == o.extra
    }
}

impl Prop {
    pub fn new(model: &str, label: &str, offset: [f64; 3]) -> Self {
        Prop {
            model: model.to_string(),
            offset,
            heading: 0.0,
            label: label.to_string(),
            swing: None,
            extra: Map::new(),
            key: fresh_prop_key(),
        }
    }

    /// A copy with a fresh key (a new prop, not the same one).
    pub fn duplicate(&self) -> Self {
        Prop { key: fresh_prop_key(), ..self.clone() }
    }

    pub fn height_above_ground(&self) -> f64 {
        self.offset[2] + GROUND_BELOW_POSITION
    }

    pub fn set_height_above_ground(&mut self, h: f64) {
        self.offset[2] = h - GROUND_BELOW_POSITION;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Door {
    pub label: String,
    pub offset: [f64; 3],
    pub locked: bool,
    /// Direction out of the door, degrees as a place's heading; written only
    /// when it is known.
    pub heading: Option<f64>,
    /// What is to be done with it; written only when something is.
    pub plan: crate::doors::Plan,
    pub extra: Map<String, Value>,
}

impl Door {
    /// What was measured here ("survey" in the file), for a door of a place at
    /// `place`. `None` when nothing was, when this version cannot read it, and
    /// when the door or the place was moved since.
    pub fn survey(&self, place: [f64; 3]) -> Option<crate::doors::Record> {
        let at = [0, 1, 2].map(|k| place[k] + self.offset[k]);
        crate::doors::Record::from_json(self.extra.get("survey")?).filter(|r| r.is_of(at))
    }

    pub fn set_survey(&mut self, r: &crate::doors::Record) {
        self.extra.insert("survey".into(), r.to_json());
    }

    pub fn new(label: &str, offset: [f64; 3]) -> Self {
        Door {
            label: label.to_string(),
            offset,
            locked: false,
            heading: None,
            plan: Default::default(),
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Premises {
    pub format: i64,
    pub id: String,
    pub name: String,
    pub kind: String,
    pub for_sale: bool,
    pub price: i64,
    pub place: String,
    pub picture: String,
    pub description: String,
    pub position: [f64; 3],
    pub heading: f64,
    pub props: Vec<Prop>,
    pub doors: Vec<Door>,
    /// Entrances that move the player inside and back; written only when there
    /// are any. A list this version cannot read stays in `extra` as it was.
    pub transitions: Vec<crate::transitions::Transition>,
    pub notes: String,
    pub extra: Map<String, Value>,
}

impl Default for Premises {
    fn default() -> Self {
        Premises {
            format: FORMAT,
            id: String::new(),
            name: String::new(),
            kind: "house".into(),
            for_sale: true,
            price: 0,
            place: String::new(),
            picture: String::new(),
            description: String::new(),
            position: [0.0; 3],
            heading: 0.0,
            props: Vec::new(),
            doors: Vec::new(),
            transitions: Vec::new(),
            notes: String::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    pub format: i64,
    pub id: String,
    pub name: String,
    pub model: String,
    pub category: String,
    pub for_sale: bool,
    pub price: i64,
    pub picture: String,
    pub description: String,
    /// The paint of its body, "#rrggbb" in the file. `None`: the game's choice.
    pub paint: Option<[u8; 3]>,
    pub extra: Map<String, Value>,
}

impl Default for Vehicle {
    fn default() -> Self {
        Vehicle {
            format: FORMAT,
            id: String::new(),
            name: String::new(),
            model: String::new(),
            category: String::new(),
            for_sale: true,
            price: 0,
            picture: String::new(),
            description: String::new(),
            paint: None,
            extra: Map::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Reading

fn take_str(m: &mut Map<String, Value>, key: &str) -> String {
    match m.shift_remove(key) {
        Some(Value::String(s)) => s,
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn take_f64(m: &mut Map<String, Value>, key: &str, default: f64) -> f64 {
    match m.shift_remove(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(default),
        _ => default,
    }
}

fn take_i64(m: &mut Map<String, Value>, key: &str, default: i64) -> i64 {
    match m.shift_remove(key) {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f.round() as i64))
            .unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(default),
        _ => default,
    }
}

fn take_bool(m: &mut Map<String, Value>, key: &str, default: bool) -> bool {
    match m.shift_remove(key) {
        Some(Value::Bool(b)) => b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(default),
        _ => default,
    }
}

fn vec3_of(v: Option<Value>) -> [f64; 3] {
    let mut out = [0.0; 3];
    if let Some(Value::Array(a)) = v {
        for (i, item) in a.iter().take(3).enumerate() {
            out[i] = item.as_f64().unwrap_or(0.0);
        }
    }
    out
}

fn object_of(v: Value, what: &str) -> Result<Map<String, Value>, String> {
    match v {
        Value::Object(m) => Ok(m),
        _ => Err(format!("{what} is not a JSON object")),
    }
}

impl Prop {
    pub fn from_json(v: Value) -> Result<Self, String> {
        let mut m = object_of(v, "a prop")?;
        let swing = m.get("swing").and_then(|v| crate::swing::Swing::parse(v).ok());
        if swing.is_some() {
            m.shift_remove("swing");
        }
        Ok(Prop {
            swing,
            model: take_str(&mut m, "model"),
            offset: vec3_of(m.shift_remove("offset")),
            heading: take_f64(&mut m, "heading", 0.0),
            label: take_str(&mut m, "label"),
            extra: m,
            key: fresh_prop_key(),
        })
    }
}

impl Door {
    pub fn from_json(v: Value) -> Result<Self, String> {
        let mut m = object_of(v, "a door")?;
        // A plan this version does not know stays in `extra`, as it was.
        let plan = m.get("plan").and_then(Value::as_str).and_then(crate::doors::Plan::parse);
        if plan.is_some() {
            m.shift_remove("plan");
        }
        let heading = m.get("heading").and_then(Value::as_f64);
        if heading.is_some() {
            m.shift_remove("heading");
        }
        Ok(Door {
            heading,
            plan: plan.unwrap_or_default(),
            label: take_str(&mut m, "label"),
            offset: vec3_of(m.shift_remove("offset")),
            locked: take_bool(&mut m, "locked", false),
            extra: m,
        })
    }
}

fn list_of<T>(v: Option<Value>, f: fn(Value) -> Result<T, String>) -> Result<Vec<T>, String> {
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a.into_iter().map(f).collect(),
        Some(_) => Err("expected a list".into()),
    }
}

impl Premises {
    pub fn from_json(v: Value) -> Result<Self, String> {
        let mut m = object_of(v, "the file")?;
        let props = list_of(m.shift_remove("props"), Prop::from_json).map_err(|e| format!("props: {e}"))?;
        let doors = list_of(m.shift_remove("doors"), Door::from_json).map_err(|e| format!("doors: {e}"))?;
        let transitions = m.get("transitions").and_then(|v| crate::transitions::parse(v).ok());
        if transitions.is_some() {
            m.shift_remove("transitions");
        }
        Ok(Premises {
            format: take_i64(&mut m, "format", FORMAT),
            id: take_str(&mut m, "id"),
            name: take_str(&mut m, "name"),
            kind: {
                let k = take_str(&mut m, "kind");
                if k.is_empty() {
                    "other".into()
                } else {
                    k
                }
            },
            for_sale: take_bool(&mut m, "for_sale", true),
            price: take_i64(&mut m, "price", 0),
            place: take_str(&mut m, "place"),
            picture: take_str(&mut m, "picture"),
            description: take_str(&mut m, "description"),
            position: vec3_of(m.shift_remove("position")),
            heading: take_f64(&mut m, "heading", 0.0),
            props,
            doors,
            transitions: transitions.unwrap_or_default(),
            notes: take_str(&mut m, "notes"),
            extra: m,
        })
    }

    pub fn from_str(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
        Self::from_json(v)
    }
}

fn hex_color(text: &str) -> Option<[u8; 3]> {
    let n = text.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok())?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

impl Vehicle {
    pub fn from_json(v: Value) -> Result<Self, String> {
        let mut m = object_of(v, "the file")?;
        // What is not a colour stays in the file as it is.
        let paint = m.get("paint").and_then(Value::as_str).and_then(hex_color);
        if paint.is_some() {
            m.shift_remove("paint");
        }
        Ok(Vehicle {
            paint,
            format: take_i64(&mut m, "format", FORMAT),
            id: take_str(&mut m, "id"),
            name: take_str(&mut m, "name"),
            model: take_str(&mut m, "model"),
            category: take_str(&mut m, "category"),
            for_sale: take_bool(&mut m, "for_sale", true),
            price: take_i64(&mut m, "price", 0),
            picture: take_str(&mut m, "picture"),
            description: take_str(&mut m, "description"),
            extra: m,
        })
    }

    pub fn from_str(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
        Self::from_json(v)
    }
}

// ---------------------------------------------------------------------------
// Writing

/// Rounds to millimetres and writes whole numbers without a fraction.
pub fn num(x: f64) -> Value {
    let r = (x * 1000.0).round() / 1000.0;
    let r = if r == 0.0 { 0.0 } else { r }; // no "-0"
    if r.fract() == 0.0 && r.abs() < 1e15 {
        Value::Number(Number::from(r as i64))
    } else {
        Number::from_f64(r).map(Value::Number).unwrap_or(Value::Null)
    }
}

fn vec3(v: [f64; 3]) -> Value {
    Value::Array(v.iter().map(|x| num(*x)).collect())
}

fn append_extra(m: &mut Map<String, Value>, extra: &Map<String, Value>) {
    for (k, v) in extra {
        if !m.contains_key(k) {
            m.insert(k.clone(), v.clone());
        }
    }
}

impl Prop {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("model".into(), Value::String(self.model.clone()));
        m.insert("offset".into(), vec3(self.offset));
        m.insert("heading".into(), num(self.heading));
        m.insert("label".into(), Value::String(self.label.clone()));
        if let Some(s) = &self.swing {
            m.insert("swing".into(), s.to_json());
        }
        append_extra(&mut m, &self.extra);
        Value::Object(m)
    }
}

impl Door {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("label".into(), Value::String(self.label.clone()));
        m.insert("offset".into(), vec3(self.offset));
        m.insert("locked".into(), Value::Bool(self.locked));
        if let Some(h) = self.heading {
            m.insert("heading".into(), Value::from(h));
        }
        if self.plan != crate::doors::Plan::Leave {
            m.insert("plan".into(), self.plan.word().into());
        }
        append_extra(&mut m, &self.extra);
        Value::Object(m)
    }
}

impl Premises {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), Value::from(self.format));
        m.insert("id".into(), Value::String(self.id.clone()));
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("kind".into(), Value::String(self.kind.clone()));
        m.insert("for_sale".into(), Value::Bool(self.for_sale));
        m.insert("price".into(), Value::from(self.price));
        m.insert("place".into(), Value::String(self.place.clone()));
        m.insert("picture".into(), Value::String(self.picture.clone()));
        m.insert("description".into(), Value::String(self.description.clone()));
        m.insert("position".into(), vec3(self.position));
        m.insert("heading".into(), num(self.heading));
        m.insert(
            "props".into(),
            Value::Array(self.props.iter().map(Prop::to_json).collect()),
        );
        m.insert(
            "doors".into(),
            Value::Array(self.doors.iter().map(Door::to_json).collect()),
        );
        if !self.transitions.is_empty() {
            m.insert("transitions".into(), Value::Array(self.transitions.iter().map(|t| t.to_json()).collect()));
        }
        m.insert("notes".into(), Value::String(self.notes.clone()));
        append_extra(&mut m, &self.extra);
        Value::Object(m)
    }

    pub fn to_pretty(&self) -> String {
        pretty(&self.to_json())
    }
}

impl Vehicle {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), Value::from(self.format));
        m.insert("id".into(), Value::String(self.id.clone()));
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("model".into(), Value::String(self.model.clone()));
        m.insert("category".into(), Value::String(self.category.clone()));
        m.insert("for_sale".into(), Value::Bool(self.for_sale));
        m.insert("price".into(), Value::from(self.price));
        m.insert("picture".into(), Value::String(self.picture.clone()));
        m.insert("description".into(), Value::String(self.description.clone()));
        if let Some([r, g, b]) = self.paint {
            m.insert("paint".into(), Value::String(format!("#{r:02x}{g:02x}{b:02x}")));
        }
        append_extra(&mut m, &self.extra);
        Value::Object(m)
    }

    pub fn to_pretty(&self) -> String {
        pretty(&self.to_json())
    }
}

/// Pretty JSON with two-space indents; lists of plain values (such as
/// `[x, y, z]`) stay on one line.
pub fn pretty(v: &Value) -> String {
    let mut s = String::new();
    write_value(&mut s, v, 0);
    s.push('\n');
    s
}

fn is_scalar(v: &Value) -> bool {
    !matches!(v, Value::Array(_) | Value::Object(_))
}

fn write_value(out: &mut String, v: &Value, indent: usize) {
    let pad = |n: usize| "  ".repeat(n);
    match v {
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Array(a) if a.iter().all(is_scalar) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&x.to_string());
            }
            out.push(']');
        }
        Value::Array(a) => {
            out.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                write_value(out, x, indent + 1);
                if i + 1 < a.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad(indent));
            out.push(']');
        }
        Value::Object(m) if m.is_empty() => out.push_str("{}"),
        Value::Object(m) => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                out.push_str(&Value::String(k.clone()).to_string());
                out.push_str(": ");
                write_value(out, x, indent + 1);
                if i + 1 < m.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad(indent));
            out.push('}');
        }
        scalar => out.push_str(&scalar.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Ids and file names

/// An id is non-empty and uses only letters, digits, `.`, `_` and `-`.
pub fn id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

/// Turns any text into a valid id fragment (lower case, `_` for anything else).
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if (c == '.' || c == '-' || c == '_' || c == ' ') && !out.ends_with('_') {
            out.push(if c == ' ' { '_' } else { c });
        }
    }
    out.trim_matches(|c| c == '_' || c == '.' || c == '-').to_string()
}

/// A file stem for an id: the part after the first `prop.`/`car.` prefix.
pub fn file_stem_for_id(id: &str) -> String {
    let s = slug(id);
    let s = s
        .strip_prefix("prop.")
        .or_else(|| s.strip_prefix("car."))
        .unwrap_or(&s)
        .to_string();
    if s.is_empty() {
        "untitled".into()
    } else {
        s
    }
}

/// A unique id built from `base`, trying `base`, `base_2`, `base_3`, ...
pub fn unique_id(base: &str, taken: &[&str]) -> String {
    if !taken.contains(&base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|c| !taken.contains(&c.as_str()))
        .unwrap()
}

/// A path in `dir` for `stem` that does not exist yet.
pub fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}.{ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

// ---------------------------------------------------------------------------
// Files

/// Writes `text` to a temporary file beside `path`, then renames it over `path`.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Whether `path` is a `.json` file directly inside `dir`.
pub fn is_json_in(path: &Path, dir: &Path) -> bool {
    let ext_ok = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("json"))
        .unwrap_or(false);
    let parent_ok = match (path.parent().and_then(|p| p.canonicalize().ok()), dir.canonicalize().ok()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    ext_ok && parent_ok
}

/// Deletes a document file, but only a `.json` file directly inside `dir`.
pub fn delete_doc_file(path: &Path, dir: &Path) -> Result<(), String> {
    if !is_json_in(path, dir) {
        return Err(format!(
            "refusing to delete {}: it is not a .json file in {}",
            path.display(),
            dir.display()
        ));
    }
    fs::remove_file(path).map_err(|e| format!("could not delete {}: {e}", path.display()))
}

/// Every `.json` file directly inside `dir`, sorted by name.
pub fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .map(|e| e.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    out.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "format": 1,
      "id": "prop.bayside_yard",
      "name": "Bayside Workshop Yard",
      "kind": "workshop",
      "for_sale": true,
      "price": 4500,
      "place": "Bayside",
      "picture": "bayside_yard.png",
      "description": "A paved yard fitted out as a workshop.",
      "position": [-461.0, 1223.5, 3.1],
      "heading": 0,
      "props": [ { "model": "prop_am_workbench_metal_01a", "offset": [0.7, 6.5, -1.1], "heading": 0, "label": "Workbench", "tint": 3 } ],
      "doors": [ { "label": "Front door", "offset": [0, 0, 0], "locked": false } ],
      "notes": "",
      "future_key": { "a": [1, 2, 3] },
      "zzz": "last"
    }"#;

    #[test]
    fn a_door_of_ones_own_is_kept_and_a_wrong_one_is_not_lost() {
        let good = serde_json::json!({ "hinge": [0, 0], "edge": [1, 0], "angle": -90, "radius": 2, "both": true });
        let prop = |swing: &Value| Prop::from_json(serde_json::json!({ "model": "door", "offset": [1, 2, -1], "heading": 90, "label": "", "swing": swing, "tint": 3 })).unwrap();
        let p = prop(&good);
        assert!(p.swing.as_ref().is_some_and(|s| s.both && s.angle == -90.0) && p.extra.len() == 1);
        assert_eq!(p.to_json()["swing"], good);
        assert_ne!(p, Prop { swing: None, ..p.clone() });
        let bad = serde_json::json!({ "hinge": "left" });
        let p = prop(&bad);
        assert!(p.swing.is_none() && p.to_json()["swing"] == bad);
    }

    #[test]
    fn round_trip_keeps_values_and_unknown_keys() {
        let p = Premises::from_str(SAMPLE).unwrap();
        assert_eq!(p.id, "prop.bayside_yard");
        assert_eq!(p.price, 4500);
        assert_eq!(p.position, [-461.0, 1223.5, 3.1]);
        assert_eq!(p.props.len(), 1);
        assert_eq!(p.props[0].extra.get("tint"), Some(&Value::from(3)));
        assert_eq!(p.doors[0].label, "Front door");
        assert!(p.extra.contains_key("future_key"));

        let text = p.to_pretty();
        let again = Premises::from_str(&text).unwrap();
        assert_eq!(p, again);
        // Saving twice gives the same bytes.
        assert_eq!(text, again.to_pretty());

        // Unknown keys come after the known ones, in their original order.
        let fk = text.find("\"future_key\"").unwrap();
        let zz = text.find("\"zzz\"").unwrap();
        let notes = text.find("\"notes\"").unwrap();
        assert!(notes < fk && fk < zz);
        // Known keys are written in the contract's order.
        let order = ["\"format\"", "\"id\"", "\"name\"", "\"kind\"", "\"for_sale\"", "\"price\"",
            "\"place\"", "\"picture\"", "\"description\"", "\"position\"", "\"heading\"",
            "\"props\"", "\"doors\"", "\"notes\""];
        let pos: Vec<usize> = order.iter().map(|k| text.find(k).unwrap()).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]));
        // Coordinates stay on one line; strings are escaped.
        assert!(text.contains("\"position\": [-461, 1223.5, 3.1],"));
        let mut q = p.clone();
        q.name = "Quote \" and \\ back\nslash".into();
        assert_eq!(Premises::from_str(&q.to_pretty()).unwrap().name, q.name);
    }

    #[test]
    fn vehicle_round_trip() {
        let text = r#"{"format":1,"id":"car.example","name":"Example","model":"blista","category":"compact","for_sale":true,"price":900,"picture":"","description":"","paint":"red"}"#;
        let v = Vehicle::from_str(text).unwrap();
        assert_eq!(v.model, "blista");
        let again = Vehicle::from_str(&v.to_pretty()).unwrap();
        assert_eq!(v, again);
        assert!(again.extra.contains_key("paint"), "not a colour: kept as it is");
        let v = Vehicle { paint: Some([0, 18, 255]), ..Vehicle::from_str("{}").unwrap() };
        assert!(v.to_pretty().contains("\"paint\": \"#0012ff\""));
        assert_eq!(Vehicle::from_str(&v.to_pretty()).unwrap(), v);
    }

    #[test]
    fn numbers_are_rounded_and_tidy() {
        assert_eq!(num(0.1 + 0.2).to_string(), "0.3");
        assert_eq!(num(-0.0).to_string(), "0");
        assert_eq!(num(3.0).to_string(), "3");
        assert_eq!(num(-461.0).to_string(), "-461");
        assert_eq!(num(1223.5).to_string(), "1223.5");
    }

    #[test]
    fn bad_files_are_errors() {
        assert!(Premises::from_str("[1,2]").is_err());
        assert!(Premises::from_str("{ nope").is_err());
        assert!(Premises::from_str(r#"{"props": 3}"#).is_err());
        // Missing fields get defaults.
        let p = Premises::from_str("{}").unwrap();
        assert_eq!(p.format, 1);
        assert!(p.props.is_empty());
    }

    #[test]
    fn id_rules() {
        assert!(id_is_valid("prop.bayside_yard"));
        assert!(id_is_valid("car-1.A_b"));
        assert!(!id_is_valid(""));
        assert!(!id_is_valid("has space"));
        assert!(!id_is_valid("slash/no"));
        assert!(!id_is_valid("ümlaut"));
        assert_eq!(slug("  Bayside Workshop Yard! "), "bayside_workshop_yard");
        assert_eq!(file_stem_for_id("prop.bayside_yard"), "bayside_yard");
        assert_eq!(file_stem_for_id("???"), "untitled");
        assert_eq!(unique_id("a", &["a", "a_2"]), "a_3");
        assert_eq!(unique_id("b", &["a"]), "b");
    }

    #[test]
    fn height_above_ground() {
        let mut p = Prop::new("m", "l", [0.0, 0.0, -1.0]);
        assert_eq!(p.height_above_ground(), 0.0);
        p.set_height_above_ground(0.5);
        assert_eq!(p.offset[2], -0.5);
    }

    #[test]
    fn atomic_write_and_guarded_delete() {
        let dir = std::env::temp_dir().join(format!("vodkaedit-test-{}", std::process::id()));
        let docs = dir.join("premises");
        fs::create_dir_all(&docs).unwrap();
        let file = docs.join("a.json");
        write_atomic(&file, "{}\n").unwrap();
        write_atomic(&file, "{\"x\":1}\n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"x\":1}\n");
        assert!(!docs.join("a.json.tmp").exists());
        assert_eq!(json_files(&docs), vec![file.clone()]);

        let outside = dir.join("outside.json");
        fs::write(&outside, "{}").unwrap();
        assert!(delete_doc_file(&outside, &docs).is_err());
        assert!(outside.exists());
        let txt = docs.join("b.txt");
        fs::write(&txt, "x").unwrap();
        assert!(delete_doc_file(&txt, &docs).is_err());
        delete_doc_file(&file, &docs).unwrap();
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

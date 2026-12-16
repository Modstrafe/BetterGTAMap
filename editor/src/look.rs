//! How a vehicle looks: paint, trim, wheels and parts; and looks with a name,
//! to be put on other vehicles or to be sold ("tuning"). Plain data and its
//! JSON. How it is drawn is in [`crate::dress`]. A look says only what it changes.

use crate::model::{self, id_is_valid, num};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const MAX_PARTS: usize = 16;
/// How large a wheel may be, of the vehicle's own.
pub const WHEEL_SIZE: std::ops::RangeInclusive<f64> = 0.8..=1.25;
/// A part is at most this far from the vehicle's origin, metres.
const PART_AWAY: f64 = 20.0;
const FORMAT: i64 = 1;

/// How paint throws light back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Finish {
    #[default]
    Gloss,
    Metallic,
    Pearl,
    Satin,
    Matte,
    Chrome,
}

impl Finish {
    pub const ALL: [Finish; 6] = [Finish::Gloss, Finish::Metallic, Finish::Pearl, Finish::Satin, Finish::Matte, Finish::Chrome];

    /// In files.
    pub fn word(self) -> &'static str {
        match self {
            Finish::Gloss => "gloss",
            Finish::Metallic => "metallic",
            Finish::Pearl => "pearl",
            Finish::Satin => "satin",
            Finish::Matte => "matte",
            Finish::Chrome => "chrome",
        }
    }

    fn parse(v: &Value) -> Result<Finish, String> {
        Finish::ALL.into_iter().find(|f| v.as_str() == Some(f.word())).ok_or_else(|| format!("{v} is not a finish"))
    }
}

/// A colour with its finish.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    pub color: [u8; 3],
    pub finish: Finish,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wheels {
    /// The name of a model, or empty: the vehicle's own.
    pub model: String,
    pub coat: Option<Coat>,
    /// Of the vehicle's own size.
    pub size: f64,
}

impl Default for Wheels {
    fn default() -> Self {
        Wheels { model: String::new(), coat: None, size: 1.0 }
    }
}

/// Where a part belongs. A vehicle has one for each, but any number of others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    Spoiler,
    FrontBumper,
    RearBumper,
    Skirts,
    Bonnet,
    Roof,
    Exhaust,
    Mirrors,
    Lights,
    Interior,
    Other,
}

impl Slot {
    pub const ALL: [Slot; 11] = [
        Slot::Spoiler,
        Slot::FrontBumper,
        Slot::RearBumper,
        Slot::Skirts,
        Slot::Bonnet,
        Slot::Roof,
        Slot::Exhaust,
        Slot::Mirrors,
        Slot::Lights,
        Slot::Interior,
        Slot::Other,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Slot::Spoiler => "spoiler",
            Slot::FrontBumper => "front_bumper",
            Slot::RearBumper => "rear_bumper",
            Slot::Skirts => "skirts",
            Slot::Bonnet => "bonnet",
            Slot::Roof => "roof",
            Slot::Exhaust => "exhaust",
            Slot::Mirrors => "mirrors",
            Slot::Lights => "lights",
            Slot::Interior => "interior",
            Slot::Other => "other",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Slot::Spoiler => "Spoiler",
            Slot::FrontBumper => "Front bumper",
            Slot::RearBumper => "Rear bumper",
            Slot::Skirts => "Skirts",
            Slot::Bonnet => "Bonnet",
            Slot::Roof => "Roof",
            Slot::Exhaust => "Exhaust",
            Slot::Mirrors => "Mirrors",
            Slot::Lights => "Lights",
            Slot::Interior => "Interior",
            Slot::Other => "Other",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub slot: Slot,
    /// The name of a model.
    pub model: String,
    /// From the vehicle's origin, in its own frame: right, front, up.
    pub offset: [f64; 3],
    pub heading: f64,
    /// In the paint of the body instead of its own colours.
    pub painted: bool,
}

/// What is changed of a vehicle besides the colour of its paint.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub finish: Option<Finish>,
    /// Grilles, handles and frames.
    pub trim: Option<Coat>,
    pub wheels: Option<Wheels>,
    pub parts: Vec<Part>,
}

pub fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn model_is_valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The fields of an object, each taken once: what is left nobody knows.
struct Fields<'a>(&'a str, Map<String, Value>);

impl<'a> Fields<'a> {
    fn of(what: &'a str, v: &Value) -> Result<Fields<'a>, String> {
        v.as_object().map(|m| Fields(what, m.clone())).ok_or_else(|| format!("{what} is not an object"))
    }

    fn take<T>(&mut self, key: &str, read: impl Fn(&Value) -> Result<T, String>) -> Result<Option<T>, String> {
        self.1.shift_remove(key).map(|v| read(&v).map_err(|e| format!("{} \"{key}\": {e}", self.0))).transpose()
    }

    fn end(self) -> Result<(), String> {
        match self.1.keys().next() {
            Some(k) => Err(format!("{}: \"{k}\" is not known", self.0)),
            None => Ok(()),
        }
    }
}

fn color(v: &Value) -> Result<[u8; 3], String> {
    v.as_str().and_then(model::hex_color).ok_or_else(|| format!("{v} is not a colour such as #1a2b3c"))
}

fn model_name(v: &Value) -> Result<String, String> {
    v.as_str().filter(|s| model_is_valid(s)).map(str::to_owned).ok_or_else(|| format!("{v} is not a model name"))
}

fn number(v: &Value, range: std::ops::RangeInclusive<f64>) -> Result<f64, String> {
    v.as_f64().filter(|x| range.contains(x)).ok_or_else(|| format!("{v} is not between {} and {}", range.start(), range.end()))
}

impl Coat {
    pub fn parse(v: &Value) -> Result<Coat, String> {
        let mut f = Fields::of("a colour", v)?;
        let coat = Coat { color: f.take("color", color)?.ok_or("a colour has no \"color\"")?, finish: f.take("finish", Finish::parse)?.unwrap_or_default() };
        f.end()?;
        Ok(coat)
    }

    fn to_json(self) -> Value {
        json!({ "color": hex(self.color), "finish": self.finish.word() })
    }
}

impl Part {
    fn parse(v: &Value) -> Result<Part, String> {
        let mut f = Fields::of("a part", v)?;
        let slot = f.take("slot", |v| Slot::ALL.into_iter().find(|s| v.as_str() == Some(s.word())).ok_or_else(|| format!("{v} is not a place for a part")))?;
        let offset = f.take("offset", |v| {
            let a = v.as_array().filter(|a| a.len() == 3).ok_or("is not three numbers")?;
            let mut o = [0.0; 3];
            for (k, x) in a.iter().enumerate() {
                o[k] = number(x, -PART_AWAY..=PART_AWAY)?;
            }
            Ok(o)
        })?;
        let part = Part {
            slot: slot.ok_or("a part has no \"slot\"")?,
            model: f.take("model", model_name)?.ok_or("a part has no \"model\"")?,
            offset: offset.unwrap_or_default(),
            heading: f.take("heading", |v| number(v, -360.0..=360.0))?.unwrap_or(0.0),
            painted: f.take("painted", |v| v.as_bool().ok_or_else(|| "is not true or false".into()))?.unwrap_or(false),
        };
        f.end()?;
        Ok(part)
    }

    fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("slot".into(), self.slot.word().into());
        m.insert("model".into(), self.model.clone().into());
        m.insert("offset".into(), Value::Array(self.offset.iter().map(|x| num(*x)).collect()));
        if self.heading != 0.0 {
            m.insert("heading".into(), num(self.heading));
        }
        if self.painted {
            m.insert("painted".into(), true.into());
        }
        Value::Object(m)
    }
}

impl Look {
    /// Nothing of it would be in a file.
    pub fn is_empty(&self) -> bool {
        self.finish.is_none() && self.trim.is_none() && self.wheels.is_none() && self.named().next().is_none()
    }

    /// The parts that say which model they are: one being chosen does not yet.
    pub fn named(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|p| !p.model.is_empty())
    }

    pub fn parse(v: &Value) -> Result<Look, String> {
        let mut f = Fields::of("a look", v)?;
        let wheels = f.take("wheels", |v| {
            let mut f = Fields::of("wheels", v)?;
            let w = Wheels {
                model: f.take("model", model_name)?.unwrap_or_default(),
                coat: f.take("coat", Coat::parse)?,
                size: f.take("size", |v| number(v, WHEEL_SIZE))?.unwrap_or(1.0),
            };
            f.end()?;
            Ok(w)
        })?;
        let parts = f.take("parts", |v| v.as_array().ok_or("is not a list")?.iter().map(Part::parse).collect::<Result<Vec<_>, String>>())?;
        let look = Look { finish: f.take("finish", Finish::parse)?, trim: f.take("trim", Coat::parse)?, wheels, parts: parts.unwrap_or_default() };
        f.end()?;
        if look.parts.len() > MAX_PARTS {
            return Err(format!("more than {MAX_PARTS} parts"));
        }
        for (k, p) in look.parts.iter().enumerate() {
            if p.slot != Slot::Other && look.parts[..k].iter().any(|q| q.slot == p.slot) {
                return Err(format!("two parts for \"{}\"", p.slot.word()));
            }
        }
        Ok(look)
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        if let Some(f) = self.finish {
            m.insert("finish".into(), f.word().into());
        }
        if let Some(c) = self.trim {
            m.insert("trim".into(), c.to_json());
        }
        if let Some(w) = &self.wheels {
            let mut o = Map::new();
            if !w.model.is_empty() {
                o.insert("model".into(), w.model.clone().into());
            }
            if let Some(c) = w.coat {
                o.insert("coat".into(), c.to_json());
            }
            o.insert("size".into(), num(w.size));
            m.insert("wheels".into(), Value::Object(o));
        }
        let parts: Vec<Value> = self.named().map(Part::to_json).collect();
        if !parts.is_empty() {
            m.insert("parts".into(), Value::Array(parts));
        }
        Value::Object(m)
    }

    /// This look put on another: what it does not say stays as it was.
    pub fn over(&self, under: &Look) -> Look {
        let mut parts: Vec<Part> = under
            .parts
            .iter()
            .filter(|u| u.slot == Slot::Other || !self.parts.iter().any(|p| p.slot == u.slot))
            .filter(|u| !self.parts.contains(u))
            .cloned()
            .collect();
        parts.extend(self.parts.iter().cloned());
        parts.truncate(MAX_PARTS);
        Look { finish: self.finish.or(under.finish), trim: self.trim.or(under.trim), wheels: self.wheels.clone().or(under.wheels.clone()), parts }
    }
}

/// A look with a name: to be put on vehicles here, and to be sold by the mod.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tuning {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The vehicles it is for, by model; empty: every one.
    pub fits: Vec<String>,
    pub for_sale: bool,
    pub price: i64,
    pub paint: Option<[u8; 3]>,
    pub look: Look,
}

impl Tuning {
    /// What it changes, in the words the mod asks its game adapter about.
    pub fn changes(&self) -> Vec<String> {
        let mut all = Vec::new();
        if self.paint.is_some() || self.look.finish.is_some() {
            all.push("paint".to_string());
        }
        if self.look.trim.is_some() {
            all.push("trim".into());
        }
        if self.look.wheels.is_some() {
            all.push("wheels".into());
        }
        all.extend(self.look.named().map(|p| format!("part.{}", p.slot.word())));
        all.sort();
        all.dedup();
        all
    }

    pub fn fits(&self, model: &str) -> bool {
        self.fits.is_empty() || self.fits.iter().any(|f| crate::vehicles::model_key(f) == crate::vehicles::model_key(model))
    }

    /// Why it cannot be kept or sold.
    pub fn wrong(&self) -> Option<String> {
        if !id_is_valid(&self.id) || self.id.len() > 96 {
            return Some("The ID must be 1 to 96 letters, digits, '.', '_' or '-'".into());
        }
        if self.name.trim().is_empty() || self.name.len() > 95 || self.description.len() > 500 {
            return Some("The name is required and may have 95 bytes, the description 500".into());
        }
        if self.changes().is_empty() {
            return Some("It changes nothing: choose a paint, wheels or a part".into());
        }
        if !self.look.parts.is_empty() && self.fits.is_empty() {
            return Some("Parts sit at a place on the vehicle they were made for: name the vehicles it fits".into());
        }
        if self.fits.len() > 64 || self.fits.iter().any(|f| !model_is_valid(f)) {
            return Some("The vehicles it fits must be at most 64 model names".into());
        }
        if self.for_sale && !(0..=model::POCKET_LIMIT).contains(&self.price) {
            return Some(format!("The price must be between $0 and ${}: the pocket holds no more", model::POCKET_LIMIT));
        }
        None
    }

    pub fn parse(v: &Value) -> Result<Tuning, String> {
        let text = |v: &Value| v.as_str().map(str::to_owned).ok_or_else(|| "is not a text".to_string());
        let mut f = Fields::of("a tuning", v)?;
        if f.take("format", |v| v.as_i64().ok_or_else(|| "is not a number".into()))?.unwrap_or(FORMAT) != FORMAT {
            return Err("it was written by a newer version".into());
        }
        let t = Tuning {
            id: f.take("id", text)?.unwrap_or_default(),
            name: f.take("name", text)?.unwrap_or_default(),
            description: f.take("description", text)?.unwrap_or_default(),
            fits: f.take("fits", |v| v.as_array().ok_or("is not a list")?.iter().map(text).collect::<Result<Vec<_>, _>>())?.unwrap_or_default(),
            for_sale: f.take("for_sale", |v| v.as_bool().ok_or_else(|| "is not true or false".into()))?.unwrap_or(false),
            price: f.take("price", |v| v.as_i64().ok_or_else(|| "is not a whole number".into()))?.unwrap_or(0),
            paint: f.take("paint", color)?,
            look: f.take("look", Look::parse)?.unwrap_or_default(),
        };
        f.end()?;
        match t.wrong() {
            Some(why) => Err(if t.id.is_empty() { why } else { format!("{}: {why}", t.id) }),
            None => Ok(t),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), FORMAT.into());
        m.insert("id".into(), self.id.clone().into());
        m.insert("name".into(), self.name.clone().into());
        if !self.description.is_empty() {
            m.insert("description".into(), self.description.clone().into());
        }
        if !self.fits.is_empty() {
            m.insert("fits".into(), json!(self.fits));
        }
        m.insert("for_sale".into(), self.for_sale.into());
        m.insert("price".into(), self.price.into());
        if let Some(c) = self.paint {
            m.insert("paint".into(), hex(c).into());
        }
        if !self.look.is_empty() {
            m.insert("look".into(), self.look.to_json());
        }
        Value::Object(m)
    }
}

/// The tunings of a project, each in a file of its own in `tuning`.
#[derive(Debug, Default)]
pub struct Shelf {
    pub all: Vec<(PathBuf, Tuning)>,
    /// Files that cannot be read, and why. They are left alone.
    pub broken: Vec<(PathBuf, String)>,
}

pub fn tuning_dir(folder: &Path) -> PathBuf {
    folder.join("tuning")
}

impl Shelf {
    pub fn load(folder: &Path) -> Shelf {
        let mut s = Shelf::default();
        for path in model::json_files(&tuning_dir(folder)) {
            let read = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).map_err(|e| format!("not valid JSON: {e}")))
                .and_then(|v| Tuning::parse(&v));
            match read {
                Ok(t) if s.find(&t.id).is_some() => s.broken.push((path, format!("{} is there twice", t.id))),
                Ok(t) => s.all.push((path, t)),
                Err(e) => s.broken.push((path, e)),
            }
        }
        s
    }

    pub fn find(&self, id: &str) -> Option<&Tuning> {
        self.all.iter().map(|(_, t)| t).find(|t| t.id.eq_ignore_ascii_case(id))
    }

    /// Writes it: over the one with the same id, else as a new one.
    pub fn save(&mut self, folder: &Path, t: &Tuning) -> Result<(), String> {
        if let Some(why) = t.wrong() {
            return Err(why);
        }
        let at = self.all.iter().position(|(_, o)| o.id.eq_ignore_ascii_case(&t.id));
        let path = match at {
            Some(i) => self.all[i].0.clone(),
            None => model::free_path(&tuning_dir(folder), &model::file_stem_for_id(&t.id), "json"),
        };
        model::write_atomic(&path, &model::pretty(&t.to_json())).map_err(|e| format!("could not write {}: {e}", path.display()))?;
        match at {
            Some(i) => self.all[i].1 = t.clone(),
            None => self.all.push((path, t.clone())),
        }
        Ok(())
    }

    pub fn delete(&mut self, folder: &Path, id: &str) -> Result<(), String> {
        let i = self.all.iter().position(|(_, o)| o.id.eq_ignore_ascii_case(id)).ok_or("it is not there any more")?;
        if self.all[i].0.exists() {
            model::delete_doc_file(&self.all[i].0, &tuning_dir(folder))?;
        }
        self.all.remove(i);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(slot: Slot, model: &str) -> Part {
        Part { slot, model: model.into(), offset: [0.0, -2.1, 0.9], heading: 0.0, painted: true }
    }

    pub fn full() -> Tuning {
        Tuning {
            id: "tune.street".into(),
            name: "Street".into(),
            description: "Made up".into(),
            fits: vec!["made_up_van".into(), "0x0123456789abcdef".into()],
            for_sale: true,
            price: 1500,
            paint: Some([200, 30, 10]),
            look: Look {
                finish: Some(Finish::Pearl),
                trim: Some(Coat { color: [20, 20, 22], finish: Finish::Satin }),
                wheels: Some(Wheels { model: "prop_wheel_01a".into(), coat: Some(Coat { color: [180, 180, 185], finish: Finish::Metallic }), size: 1.1 }),
                parts: vec![part(Slot::Spoiler, "prop_lip_01a"), Part { heading: 90.0, painted: false, ..part(Slot::Other, "prop_box_01a") }],
            },
        }
    }

    #[test]
    fn a_tuning_comes_back_as_it_went() {
        let t = full();
        assert_eq!(Tuning::parse(&t.to_json()), Ok(t.clone()));
        assert_eq!(t.changes(), ["paint", "part.other", "part.spoiler", "trim", "wheels"]);
        assert!(t.fits("MADE_UP_VAN") && t.fits("0x0123456789ABCDEF") && !t.fits("other_van"));
        let small = Tuning { id: "a".into(), name: "A".into(), paint: Some([1, 2, 3]), ..Default::default() };
        assert_eq!(Tuning::parse(&small.to_json()), Ok(small.clone()));
        assert!(small.fits("anything"));
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let broken = |at: &str, v: Value| {
            let mut j = full().to_json();
            *j.pointer_mut(at).unwrap() = v;
            Tuning::parse(&j).expect_err(at)
        };
        for (at, v) in [
            ("/paint", json!("red")),
            ("/look/finish", json!("shiny")),
            ("/look/wheels/size", json!(3.0)),
            ("/look/wheels/model", json!("../evil")),
            ("/look/parts/0/slot", json!("wing")),
            ("/look/parts/0/offset", json!([0, 1])),
            ("/look/parts/0/offset", json!([0, 1, 500])),
            ("/look/parts/1/slot", json!("spoiler")),
            ("/look/trim", json!({ "finish": "matte" })),
            ("/price", json!(1_000_000)),
            ("/price", json!(-1)),
            ("/fits", json!([])),
            ("/fits", json!(["a:van"])),
            ("/id", json!("a b")),
            ("/name", json!("")),
            ("/format", json!(2)),
        ] {
            assert!(!broken(at, v).is_empty());
        }
        let mut j = full().to_json();
        j["look"]["engine"] = json!("big");
        assert!(Tuning::parse(&j).unwrap_err().contains("engine"), "what is not known is said, not dropped");
        assert!(Tuning::parse(&json!({ "id": "a", "name": "A" })).unwrap_err().contains("changes nothing"));
    }

    #[test]
    fn a_look_goes_over_another() {
        let under = Look {
            finish: Some(Finish::Matte),
            trim: None,
            wheels: Some(Wheels::default()),
            parts: vec![part(Slot::Roof, "prop_rack_01a"), part(Slot::Spoiler, "prop_wing_01a"), part(Slot::Other, "x")],
        };
        let t = full().look;
        let both = t.over(&under);
        assert_eq!((both.finish, both.trim, both.wheels.as_ref()), (t.finish, t.trim, t.wheels.as_ref()));
        let slots: Vec<&str> = both.parts.iter().map(|p| p.model.as_str()).collect();
        assert_eq!(slots, ["prop_rack_01a", "x", "prop_lip_01a", "prop_box_01a"]);
        assert_eq!(t.over(&both).parts.len(), 4, "twice is once");
        assert_eq!(Look::default().over(&under), under);
    }

    #[test]
    fn the_shelf_keeps_one_file_each() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Shelf::load(dir.path());
        assert!(s.all.is_empty() && s.broken.is_empty());
        s.save(dir.path(), &full()).unwrap();
        s.save(dir.path(), &Tuning { price: 9, ..full() }).unwrap();
        s.save(dir.path(), &Tuning { id: "tune.other".into(), ..full() }).unwrap();
        assert!(s.save(dir.path(), &Tuning::default()).is_err());
        let bad = tuning_dir(dir.path()).join("bad.json");
        std::fs::write(&bad, "{}").unwrap();
        let mut s = Shelf::load(dir.path());
        assert_eq!((s.all.len(), s.broken.len(), s.find("TUNE.street").map(|t| t.price)), (2, 1, Some(9)));
        s.delete(dir.path(), "tune.street").unwrap();
        assert!(s.delete(dir.path(), "tune.street").is_err());
        assert_eq!((Shelf::load(dir.path()).all.len(), bad.exists()), (1, true));
    }
}

//! The packages a creator makes of a project: what each holds, what it needs,
//! and which version went out last. Kept beside the properties, so that the
//! next version is made of the same parts under the same name.

use crate::model;
use crate::package::v2::{self, Meta};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::path::Path;

/// In the project's folder. The mod does not read it.
pub const FILE: &str = "packages_made.json";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    pub meta: Meta,
    /// The ids of its properties.
    pub properties: Vec<String>,
    /// The version that went out last.
    pub last: Option<String>,
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// One to four numbers with dots between them: what the mod compares.
pub fn version_is_valid(v: &str) -> bool {
    v.len() <= 32 && (1..=4).contains(&v.split('.').count()) && v.split('.').all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// The version after `v`: the last of at least three numbers goes up.
pub fn next(v: &str) -> String {
    let mut parts: Vec<u64> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(parts.len().max(3), 0);
    if let Some(p) = parts.last_mut() {
        *p += 1;
    }
    parts.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
}

impl Made {
    pub fn has(&self, property: &str) -> bool {
        self.properties.iter().any(|p| same(p, property))
    }

    /// Why no package can be made of it, before the properties are looked at.
    pub fn wrong(&self) -> Option<String> {
        let m = &self.meta;
        if self.properties.is_empty() {
            return Some("Tick at least one property".into());
        }
        if !version_is_valid(&m.version) {
            return Some("The version must be numbers with dots, such as 1.2.0".into());
        }
        if let Some(last) = self.last.as_ref().filter(|l| v2::compare_versions(&m.version, l) != Ordering::Greater) {
            return Some(format!("{last} went out already: the mod takes only a higher version, such as {}", next(last)));
        }
        m.wrong()
    }

    /// What the creator should know before it goes out. `before` is this
    /// package as it went out last, `all` are all packages of the project.
    pub fn notes(&self, all: &[Made]) -> Vec<String> {
        let mut notes = Vec::new();
        let before = all.iter().find(|b| same(&b.meta.id, &self.meta.id));
        if let Some((b, last)) = before.and_then(|b| Some((b, b.last.as_ref()?))).filter(|_| self.meta.base.is_none()) {
            for p in b.properties.iter().filter(|p| !self.has(p)) {
                notes.push(format!("{p} was in {last} and is not in this version: with the update it goes from the game"));
            }
        }
        for other in all.iter().filter(|o| !same(&o.meta.id, &self.meta.id)) {
            for p in other.properties.iter().filter(|p| self.has(p)) {
                notes.push(format!("{p} is also in your package {}: who has both gets only one of them", other.meta.id));
            }
        }
        notes
    }
}

/// The packages made of the project in `folder`.
pub fn load(folder: &Path) -> Result<Vec<Made>, String> {
    let path = folder.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{FILE}: {e}")),
    };
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{FILE}: {e}"))?;
    if doc["format"] != 1 {
        return Err(format!("{FILE} was written by another version of the Studio"));
    }
    let list = doc["packages"].as_array().ok_or_else(|| format!("{FILE} has no list of packages"))?;
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
    let texts = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>();
    Ok(list
        .iter()
        .map(|p| Made {
            meta: Meta {
                id: text(p, "id"),
                name: text(p, "name"),
                version: text(p, "version"),
                creator: text(p, "creator"),
                description: text(p, "description"),
                dependencies: p["dependencies"].as_array().into_iter().flatten().map(|d| (text(d, "id"), text(d, "version"))).collect(),
                conflicts: texts(&p["conflicts"]),
                base: None,
            },
            properties: texts(&p["properties"]),
            last: p["last"].as_str().map(str::to_string),
        })
        .collect())
}

pub fn save(folder: &Path, all: &[Made]) -> Result<(), String> {
    let list: Vec<Value> = all
        .iter()
        .map(|p| {
            let m = &p.meta;
            json!({
                "id": m.id, "name": m.name, "version": m.version, "creator": m.creator, "description": m.description,
                "properties": p.properties, "last": p.last, "conflicts": m.conflicts,
                "dependencies": m.dependencies.iter().map(|(id, v)| json!({"id": id, "version": v})).collect::<Vec<_>>(),
            })
        })
        .collect();
    model::write_atomic(&folder.join(FILE), &model::pretty(&json!({"format": 1, "packages": list}))).map_err(|e| format!("{FILE}: {e}"))
}

/// Remembers that `made` went out.
pub fn went_out(all: &mut Vec<Made>, made: &Made) {
    let mut made = made.clone();
    made.last = Some(made.meta.version.clone());
    let base = made.meta.base.take();
    match all.iter_mut().find(|b| same(&b.meta.id, &made.meta.id)) {
        Some(b) => {
            // A change leaves what it does not hold.
            let kept: Vec<String> = b.properties.iter().filter(|p| base.is_some() && !made.has(p)).cloned().collect();
            made.properties.extend(kept);
            *b = made;
        }
        None => all.push(made),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(id: &str, properties: &[&str]) -> Made {
        let meta = Meta { id: id.into(), name: "A".into(), version: "1.0.0".into(), creator: "C".into(), ..Default::default() };
        Made { meta, properties: properties.iter().map(|p| p.to_string()).collect(), last: None }
    }

    #[test]
    fn versions_are_numbers_and_go_up() {
        assert!(["1", "1.0", "1.2.3", "1.2.3.4"].iter().all(|v| version_is_valid(v)));
        assert!(["", "1.", "1.0-beta", "v1", "1.2.3.4.5", "1..2"].iter().all(|v| !version_is_valid(v)));
        for (v, n) in [("1", "1.0.1"), ("1.0.9", "1.0.10"), ("2.1.3.4", "2.1.3.5")] {
            assert_eq!(next(v), n);
            assert_eq!(v2::compare_versions(&next(v), v), Ordering::Greater);
        }
    }

    #[test]
    fn what_went_out_is_kept_and_the_same_version_does_not_go_out_twice() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), Ok(Vec::new()));
        let mut a = made("c.a", &["prop.a", "prop.b"]);
        a.meta.dependencies = vec![("x.y".into(), "2.0".into())];
        a.meta.conflicts = vec!["z".into()];
        assert_eq!(a.wrong(), None);
        let mut all = Vec::new();
        went_out(&mut all, &a);
        save(d.path(), &all).unwrap();
        let back = load(d.path()).unwrap();
        assert_eq!(back, all);
        assert!(back[0].wrong().unwrap().contains("1.0.1"));
        // A change of one property leaves the other in the package; a full
        // version without it takes it away, and says so.
        let mut change = Made { properties: vec!["prop.a".into()], ..back[0].clone() };
        change.meta.version = "1.1".into();
        assert!(change.notes(&all)[0].contains("prop.b was in 1.0.0"));
        change.meta.base = Some(("c.a".into(), "1.0.0".into()));
        assert!(change.notes(&all).is_empty());
        went_out(&mut all, &change);
        assert!(all.len() == 1 && all[0].has("prop.b") && all[0].last.as_deref() == Some("1.1") && all[0].meta.base.is_none());
        assert!(made("c.other", &["PROP.A"]).notes(&all)[0].contains("c.a"));
    }

    #[test]
    fn a_file_that_is_not_understood_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        for text in ["{", "{}", r#"{"format": 2, "packages": []}"#, r#"{"format": 1}"#] {
            std::fs::write(d.path().join(FILE), text).unwrap();
            assert!(load(d.path()).is_err(), "{text}");
        }
    }

    #[test]
    fn a_package_does_not_need_itself_or_what_it_refuses() {
        let mut a = made("c.a", &["p"]);
        a.meta.dependencies = vec![("C.A".into(), String::new())];
        assert!(a.wrong().unwrap().contains("itself"));
        a.meta.dependencies = vec![("x".into(), String::new())];
        a.meta.conflicts = vec!["X".into()];
        assert!(a.wrong().unwrap().contains("both"));
        a.meta.conflicts = vec!["no spaces".into()];
        assert!(a.wrong().is_some());
        assert!(made("c.a", &[]).wrong().is_some());
    }
}

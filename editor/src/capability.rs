//! What the mod can do in the game, and how sure that is.
//!
//! One table for the whole project, `sdk/data/capabilities.json`, built into
//! the editor here and into the mod (`mods/shop/src/capabilities.h`). The
//! editor asks it before offering an operation and says why something cannot
//! be done; nothing that is not usable is shown as working.
//!
//! While the game runs, the mod writes what holds in that run to
//! `capabilities.json` in its folder; [`Table::overlay`] lays that over the
//! built-in table.

use serde_json::Value;

const BUILT_IN: &str = include_str!("../../sdk/data/capabilities.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Seen working in the game twice, once after a restart.
    Verified,
    /// Seen working once, or only through a developer tool.
    Experimental,
    /// Implemented and tested without the game.
    Unverified,
    /// Not implemented, or tried and it did not work.
    Unsupported,
    /// Waits for a named decision or permission.
    Blocked,
    /// Nobody has tried.
    Unknown,
}

impl Status {
    pub const ALL: [Status; 6] = [
        Status::Verified,
        Status::Experimental,
        Status::Unverified,
        Status::Unsupported,
        Status::Blocked,
        Status::Unknown,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Status::Verified => "verified",
            Status::Experimental => "experimental",
            Status::Unverified => "unverified",
            Status::Unsupported => "unsupported",
            Status::Blocked => "blocked",
            Status::Unknown => "unknown",
        }
    }

    pub fn parse(word: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|s| s.name() == word)
    }

    /// The label the project's reports use for it.
    pub fn label(self) -> &'static str {
        match self {
            Status::Verified => "VERIFIED IN GAME",
            Status::Experimental => "EXPERIMENTAL",
            Status::Unverified => "IMPLEMENTED, NOT VERIFIED IN GAME",
            Status::Unsupported => "UNSUPPORTED",
            Status::Blocked => "BLOCKED",
            Status::Unknown => "UNKNOWN",
        }
    }

    /// True when content that needs it may be activated.
    pub fn usable(self) -> bool {
        matches!(self, Status::Verified | Status::Experimental | Status::Unverified)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capability {
    pub id: String,
    pub area: String,
    pub title: String,
    pub status: Status,
    pub evidence: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub id: String,
    pub name: String,
    pub layer: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// The version of the mod the table describes.
    pub runtime: String,
    pub updated: String,
    pub builds: Vec<Build>,
    pub list: Vec<Capability>,
    /// Set by [`Table::overlay`]: the build of the game the running mod saw.
    pub seen_build: Option<String>,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

impl Table {
    pub fn parse(json: &str) -> Result<Table, String> {
        let doc: Value = serde_json::from_str(json).map_err(|e| format!("not JSON: {e}"))?;
        if doc.get("format").and_then(Value::as_i64) != Some(1) {
            return Err("\"format\" is not 1".into());
        }
        let builds = doc
            .get("builds")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|b| Build { id: text(b, "id"), name: text(b, "name"), layer: text(b, "layer") })
                    .filter(|b| !b.id.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let mut list: Vec<Capability> = Vec::new();
        for entry in doc.get("capabilities").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let id = text(entry, "id");
            if id.is_empty() {
                return Err("a capability without \"id\"".into());
            }
            if list.iter().any(|c| c.id == id) {
                return Err(format!("\"{id}\" is there twice"));
            }
            let word = text(entry, "status");
            let status = Status::parse(&word).ok_or_else(|| format!("\"{id}\": \"{word}\" is not a status"))?;
            let title = text(entry, "title");
            list.push(Capability {
                title: if title.is_empty() { id.clone() } else { title },
                id,
                area: text(entry, "area"),
                status,
                evidence: text(entry, "evidence"),
                note: text(entry, "note"),
            });
        }
        if list.is_empty() {
            return Err("no capabilities".into());
        }
        Ok(Table { runtime: text(&doc, "runtime"), updated: text(&doc, "updated"), builds, list, seen_build: None })
    }

    /// The table that was built into this editor.
    pub fn built_in() -> Table {
        // A unit test parses the same text, so a build that reaches a user has passed it.
        Table::parse(BUILT_IN).expect("sdk/data/capabilities.json is valid")
    }

    pub fn find(&self, id: &str) -> Option<&Capability> {
        self.list.iter().find(|c| c.id == id)
    }

    /// False for one that is not in the table at all.
    pub fn usable(&self, id: &str) -> bool {
        self.find(id).is_some_and(|c| c.status.usable())
    }

    /// Why `id` cannot be used, for a person; `None` when it can.
    pub fn why_not(&self, id: &str) -> Option<String> {
        match self.find(id) {
            None => Some(format!("\"{id}\" is not known to this version of the mod ({})", self.runtime)),
            Some(c) if c.status.usable() => None,
            Some(c) => Some(if c.note.is_empty() {
                format!("{} ({}) is {}", c.title, c.id, c.status.name())
            } else {
                format!("{} ({}) is {}: {}", c.title, c.id, c.status.name(), c.note)
            }),
        }
    }

    /// Lays the running mod's `capabilities.json` over this table: for every
    /// id both know, the status and note of this run. A report of another
    /// version of the mod is not laid over (its ids may mean something else);
    /// the error says so.
    pub fn overlay(&mut self, report_json: &str) -> Result<usize, String> {
        let doc: Value = serde_json::from_str(report_json).map_err(|e| format!("not JSON: {e}"))?;
        if doc.get("format").and_then(Value::as_i64) != Some(1) {
            return Err("\"format\" is not 1".into());
        }
        let theirs = text(&doc, "runtime");
        if theirs != self.runtime {
            return Err(format!(
                "the mod in that folder is version {theirs}; this editor was made for {}",
                self.runtime
            ));
        }
        let mut changed = 0;
        for entry in doc.get("capabilities").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let (id, word) = (text(entry, "id"), text(entry, "status"));
            let Some(status) = Status::parse(&word) else { continue };
            if let Some(c) = self.list.iter_mut().find(|c| c.id == id) {
                let note = text(entry, "note");
                if c.status != status || c.note != note {
                    c.status = status;
                    c.note = note;
                    changed += 1;
                }
            }
        }
        let build = text(&doc, "game_build");
        self.seen_build = (!build.is_empty()).then_some(build);
        Ok(changed)
    }

    /// The areas in the order they first appear.
    pub fn areas(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for c in &self.list {
            if !out.contains(&c.area.as_str()) {
                out.push(&c.area);
            }
        }
        out
    }

    /// `docs/CAPABILITY_MATRIX.md`, written from the table so that the two
    /// cannot drift apart (`VodkaEdit --capabilities --markdown`).
    pub fn to_markdown(&self) -> String {
        let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
        let mut out = String::new();
        out += "# Capability matrix\n\n";
        out += "Generated from `sdk/data/capabilities.json` with `VodkaEdit --capabilities --markdown`. ";
        out += "Edit that file, not this one. The same table is built into the mod and the editor.\n\n";
        out += &format!("Runtime {} · table of {}", self.runtime, self.updated);
        for b in &self.builds {
            out += &format!(" · game build `{}` ({}, {})", b.id, b.name, b.layer);
        }
        out += "\n\n";
        out += "| Status | Meaning | Count |\n|---|---|---|\n";
        let meaning = |s: Status| match s {
            Status::Verified => "Seen working in the game at least twice, once after a restart of the game.",
            Status::Experimental => "Seen working in the game once, or only through a developer tool. May fail.",
            Status::Unverified => "Implemented and tested without the game. Not yet seen in the game in this form.",
            Status::Unsupported => "Not implemented, or tried in the game and it did not work.",
            Status::Blocked => "Cannot be done until a named decision or permission is given.",
            Status::Unknown => "Nobody has tried it in this build of the game.",
        };
        for s in Status::ALL {
            let n = self.list.iter().filter(|c| c.status == s).count();
            out += &format!("| {} | {} | {} |\n", s.label(), meaning(s), n);
        }
        for area in self.areas() {
            let mut heading = area.to_string();
            if let Some(first) = heading.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            out += &format!("\n## {heading}\n\n| Capability | Status | Evidence | What to know |\n|---|---|---|---|\n");
            for c in self.list.iter().filter(|c| c.area == area) {
                out += &format!(
                    "| {} (`{}`) | {} | {} | {} |\n",
                    cell(&c.title),
                    c.id,
                    c.status.label(),
                    if c.evidence.is_empty() { "none".to_string() } else { cell(&c.evidence) },
                    cell(&c.note)
                );
            }
        }
        out
    }

    /// The same for a console: one line per capability.
    pub fn to_lines(&self) -> Vec<String> {
        let mut out = vec![format!("Runtime {} (table of {})", self.runtime, self.updated)];
        if let Some(b) = &self.seen_build {
            out.push(format!("Game build seen by the running mod: {b}"));
        }
        for area in self.areas() {
            out.push(String::new());
            out.push(area.to_uppercase());
            for c in self.list.iter().filter(|c| c.area == area) {
                out.push(format!("  [{:<12}] {:<26} {}", c.status.name(), c.id, c.title));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_table_is_sound() {
        let t = Table::built_in();
        assert!(t.list.len() > 20);
        assert_eq!(t.builds.len(), 1);
        assert!(t.usable("estate.listing") && t.usable("world.props") && t.usable("package.v2"));
        assert!(!t.usable("door.access") && !t.usable("world.custom_models") && !t.usable("no.such"));
        assert!(t.why_not("estate.listing").is_none());
        assert!(t.why_not("world.custom_models").unwrap().contains("blocked"));
        assert!(t.why_not("no.such").unwrap().contains("not known"));
        for c in &t.list {
            assert!(!c.title.is_empty() && !c.area.is_empty(), "{}", c.id);
            // What is called seen in the game names where it was seen.
            if matches!(c.status, Status::Verified | Status::Experimental) {
                assert!(!c.evidence.is_empty(), "{} has no evidence", c.id);
            }
            if matches!(c.status, Status::Blocked | Status::Unsupported) {
                assert!(!c.note.is_empty(), "{} does not say why", c.id);
            }
        }
    }

    #[test]
    fn parse_refuses_what_it_cannot_trust() {
        assert!(Table::parse("{").is_err());
        assert!(Table::parse(r#"{"format":2,"capabilities":[]}"#).is_err());
        assert!(Table::parse(r#"{"format":1,"capabilities":[]}"#).is_err());
        assert!(Table::parse(r#"{"format":1,"capabilities":[{"id":"a","status":"perfect"}]}"#)
            .unwrap_err()
            .contains("perfect"));
        assert!(Table::parse(
            r#"{"format":1,"capabilities":[{"id":"a","status":"unknown"},{"id":"a","status":"unknown"}]}"#
        )
        .is_err());
        let t = Table::parse(r#"{"format":1,"runtime":"9","capabilities":[{"id":"a","status":"verified"}]}"#).unwrap();
        assert!(t.usable("a") && t.list[0].title == "a");
    }

    #[test]
    fn overlay_takes_this_run_and_refuses_another_version() {
        let mut t = Table::built_in();
        let report = format!(
            r#"{{"format":1,"runtime":"{}","game_build":"b99f876b74d4a77f","capabilities":[
                {{"id":"estate.listing","status":"unsupported","note":"not in this run"}},
                {{"id":"world.props","status":"verified","note":"{}"}},
                {{"id":"made.up","status":"verified","note":""}},
                {{"id":"door.access","status":"nonsense","note":""}}]}}"#,
            t.runtime,
            t.find("world.props").unwrap().note
        );
        assert_eq!(t.overlay(&report), Ok(1));
        assert!(!t.usable("estate.listing"));
        assert!(t.why_not("estate.listing").unwrap().contains("not in this run"));
        assert_eq!(t.seen_build.as_deref(), Some("b99f876b74d4a77f"));
        assert!(t.find("made.up").is_none());
        assert_eq!(t.find("door.access").unwrap().status, Status::Unknown);

        let mut other = Table::built_in();
        let err = other
            .overlay(r#"{"format":1,"runtime":"0.0.1","capabilities":[{"id":"estate.listing","status":"unsupported","note":""}]}"#)
            .unwrap_err();
        assert!(err.contains("0.0.1"));
        assert!(other.usable("estate.listing"));
    }

    #[test]
    fn markdown_lists_every_capability_once() {
        let t = Table::built_in();
        let md = t.to_markdown();
        for c in &t.list {
            assert_eq!(md.matches(&format!("(`{}`)", c.id)).count(), 1, "{}", c.id);
        }
        assert!(md.contains("VERIFIED IN GAME") && md.contains("BLOCKED"));
        assert!(t.to_lines().iter().any(|l| l.contains("estate.listing")));
    }

    #[test]
    fn the_committed_matrix_is_the_generated_one() {
        // docs/CAPABILITY_MATRIX.md is generated; a table edited without
        // regenerating it fails here.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/CAPABILITY_MATRIX.md");
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(on_disk, Table::built_in().to_markdown(), "run: VodkaEdit --capabilities --markdown > docs/CAPABILITY_MATRIX.md");
    }
}

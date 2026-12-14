//! Live preview: the place being edited, shown in the running game.
//!
//! The contract is `docs/LIVE-PREVIEW.md`. The editor writes `preview.json`
//! into the mod folder; the mod answers in `preview-state.json` and keeps
//! `live.json` fresh while it runs.

use crate::live;
use crate::model::{num, pretty, write_atomic, Premises};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FORMAT: i64 = 1;
pub const FILE: &str = "preview.json";
pub const STATE_FILE: &str = "preview-state.json";

/// Not more than one write in this time (while dragging, for example).
pub const MIN_GAP: Duration = Duration::from_millis(150);

// ---------------------------------------------------------------------------
// preview.json

/// The text of `preview.json`. `place: None` gives an inactive file (the mod
/// removes every preview prop).
pub fn preview_text(seq: u64, place: Option<&Premises>, go: u64) -> String {
    let mut m = Map::new();
    m.insert("format".into(), Value::from(FORMAT));
    m.insert("seq".into(), Value::from(seq));
    m.insert("active".into(), Value::Bool(place.is_some()));
    let (id, position) = match place {
        Some(p) => (p.id.clone(), p.position),
        None => (String::new(), [0.0; 3]),
    };
    m.insert("id".into(), Value::String(id));
    m.insert("position".into(), Value::Array(position.iter().map(|x| num(*x)).collect()));
    m.insert("go".into(), Value::from(go));
    let mut props = Vec::new();
    let mut used = HashSet::new();
    for (i, pr) in place.map(|p| p.props.as_slice()).unwrap_or(&[]).iter().enumerate() {
        // Keys are unique by construction; this only guards against a slip.
        let mut key = pr.key.to_string();
        if !used.insert(key.clone()) {
            key = format!("{key}.{i}");
            used.insert(key.clone());
        }
        let mut o = Map::new();
        o.insert("key".into(), Value::String(key));
        o.insert("model".into(), Value::String(pr.model.clone()));
        o.insert("offset".into(), Value::Array(pr.offset.iter().map(|x| num(*x)).collect()));
        o.insert("heading".into(), num(pr.heading));
        props.push(Value::Object(o));
    }
    m.insert("props".into(), Value::Array(props));
    pretty(&Value::Object(m))
}

/// What one call of [`Writer::update`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The file on disk already says this.
    Unchanged,
    /// A new file was written.
    Written,
    /// Changed, but the last write was too recent: call again after this.
    Later(Duration),
}

/// Writes `preview.json` for one mod folder: only when the content changed,
/// not more often than [`MIN_GAP`], with `seq` growing by one per write.
#[derive(Debug)]
pub struct Writer {
    path: PathBuf,
    folder: PathBuf,
    seq: u64,
    /// The last written file with `seq` 0, to compare content.
    last: Option<String>,
    last_active: bool,
    last_props: usize,
    last_write: Option<Instant>,
}

impl Writer {
    /// A writer for `folder`. Nothing is written yet. If an old
    /// `preview.json` is there, `seq` continues after its value.
    pub fn new(folder: &Path) -> Writer {
        let path = folder.join(FILE);
        let seq = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("seq").and_then(Value::as_u64))
            .unwrap_or(0);
        Writer {
            path,
            folder: folder.to_path_buf(),
            seq,
            last: None,
            last_active: false,
            last_props: 0,
            last_write: None,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The `seq` of the last file this writer wrote (0: none yet).
    pub fn seq(&self) -> u64 {
        if self.last.is_some() {
            self.seq
        } else {
            0
        }
    }

    /// Whether the last written file was active.
    pub fn active(&self) -> bool {
        self.last_active
    }

    /// The number of props in the last written file.
    pub fn sent_props(&self) -> usize {
        self.last_props
    }

    /// Brings the file in line with `place` (`None`: inactive). Before the
    /// first active file of a session, `None` writes nothing.
    pub fn update(&mut self, place: Option<&Premises>, go: u64, now: Instant) -> Result<Outcome, String> {
        if place.is_none() && !self.last_active {
            return Ok(Outcome::Unchanged);
        }
        let content = preview_text(0, place, go);
        if self.last.as_deref() == Some(content.as_str()) {
            return Ok(Outcome::Unchanged);
        }
        // Switching off is written at once; changes are spaced out.
        if place.is_some() {
            if let Some(t) = self.last_write {
                let since = now.saturating_duration_since(t);
                if since < MIN_GAP {
                    return Ok(Outcome::Later(MIN_GAP - since));
                }
            }
        }
        let seq = self.seq + 1;
        write_atomic(&self.path, &preview_text(seq, place, go))
            .map_err(|e| format!("could not write {}: {e}", self.path.display()))?;
        self.seq = seq;
        self.last = Some(content);
        self.last_active = place.is_some();
        self.last_props = place.map(|p| p.props.len()).unwrap_or(0);
        self.last_write = Some(now);
        Ok(Outcome::Written)
    }

    /// Writes one inactive file if the last one was active. `go` stays the
    /// current counter, so that a later active file does not move the player.
    pub fn finish(&mut self, go: u64) -> Result<Outcome, String> {
        self.update(None, go, Instant::now())
    }
}

// ---------------------------------------------------------------------------
// preview-state.json

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropState {
    Loading,
    Shown,
    Failed,
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropReport {
    pub key: String,
    pub state: PropState,
    pub error: String,
}

/// What the mod says it did with a `preview.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub time: String,
    pub seq: u64,
    pub active: bool,
    pub id: String,
    pub in_world: bool,
    pub shown: u64,
    pub loading: u64,
    pub failed: u64,
    pub props: Vec<PropReport>,
    pub note: String,
}

impl State {
    pub fn prop(&self, key: &str) -> Option<&PropReport> {
        self.props.iter().find(|p| p.key == key)
    }
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// Reads `preview-state.json`. Unknown fields are ignored; a file that is
/// not JSON, has another `format` or no `seq` gives `None`.
pub fn parse_state(text: &str) -> Option<State> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let o = v.as_object()?;
    if let Some(f) = o.get("format") {
        if f.as_i64() != Some(FORMAT) {
            return None;
        }
    }
    let seq = o.get("seq")?.as_u64()?;
    let props: Vec<PropReport> = o
        .get("props")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let p = p.as_object()?;
                    let key = text_of(p.get("key"));
                    if key.is_empty() {
                        return None;
                    }
                    let state = match p.get("state").and_then(Value::as_str).unwrap_or("") {
                        "loading" => PropState::Loading,
                        "shown" => PropState::Shown,
                        "failed" => PropState::Failed,
                        other => PropState::Other(other.to_string()),
                    };
                    Some(PropReport { key, state, error: text_of(p.get("error")) })
                })
                .collect()
        })
        .unwrap_or_default();
    let count = |name: &str, s: PropState| {
        o.get(name)
            .and_then(Value::as_u64)
            .unwrap_or_else(|| props.iter().filter(|p| p.state == s).count() as u64)
    };
    Some(State {
        time: text_of(o.get("time")),
        seq,
        active: o.get("active").and_then(Value::as_bool).unwrap_or(false),
        id: text_of(o.get("id")),
        in_world: o.get("in_world").and_then(Value::as_bool).unwrap_or(false),
        shown: count("shown", PropState::Shown),
        loading: count("loading", PropState::Loading),
        failed: count("failed", PropState::Failed),
        note: text_of(o.get("note")),
        props,
    })
}

/// What the state file in `folder` says now. `Err(())`: the file is there but
/// could not be read (keep what you had); `Ok(None)`: no file.
pub fn read_state(folder: &Path) -> Result<Option<State>, ()> {
    match std::fs::read_to_string(folder.join(STATE_FILE)) {
        Ok(t) => parse_state(&t).map(Some).ok_or(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// The live preview as the editor shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// live.json is missing or stale.
    GameNotRunning,
    /// The game runs, but has not answered the last file yet.
    Waiting,
    /// The mod has the file, but the player is not in the world yet.
    NotInWorld,
    Showing { shown: u64, total: u64, loading: u64, failed: u64 },
}

impl Status {
    pub fn text(&self) -> String {
        match self {
            Status::GameNotRunning => "Game not running".into(),
            Status::Waiting => "Waiting for the game".into(),
            Status::NotInWorld => "Player not in the world yet".into(),
            Status::Showing { shown, total, loading, failed } => {
                let mut t = format!("Showing {shown} of {total}");
                if *loading > 0 {
                    t.push_str(&format!(", {loading} loading"));
                }
                if *failed > 0 {
                    t.push_str(&format!(", {failed} failed"));
                }
                t
            }
        }
    }

    /// Whether the state file belongs to the last written file.
    pub fn is_current(&self) -> bool {
        matches!(self, Status::NotInWorld | Status::Showing { .. })
    }
}

/// Puts the game's state together with the freshness of `live.json`: the
/// state counts only while `live.json` is fresh and only when it answers the
/// last `seq` written (`sent_seq`, with `sent_props` props).
pub fn combine(live: &live::Status, state: Option<&State>, sent_seq: u64, sent_props: usize) -> Status {
    match live {
        live::Status::Missing | live::Status::Stale => return Status::GameNotRunning,
        live::Status::Unreadable | live::Status::Fresh(_) => {}
    }
    let Some(s) = state else { return Status::Waiting };
    if sent_seq == 0 || s.seq != sent_seq {
        return Status::Waiting;
    }
    if !s.in_world {
        return Status::NotInWorld;
    }
    Status::Showing {
        shown: s.shown,
        total: (sent_props as u64).max(s.shown + s.loading + s.failed),
        loading: s.loading,
        failed: s.failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Prop;
    use crate::store::Doc;

    fn place() -> Premises {
        Premises {
            id: "workshop-yard".into(),
            position: [1234.5, -678.9, 21.3],
            props: vec![
                Prop::new("prop_am_table_dining_01a", "Table", [1.5, 0.0, -1.0]),
                Prop::new("prop_am_compressor_01a", "Compressor", [-2.0, 3.25, -1.0]),
            ],
            ..Default::default()
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vodkaedit-preview-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn keys(text: &str) -> Vec<String> {
        let v: Value = serde_json::from_str(text).unwrap();
        v["props"].as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn preview_text_fields() {
        let p = place();
        let text = preview_text(17, Some(&p), 3);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["format"], 1);
        assert_eq!(v["seq"], 17);
        assert_eq!(v["active"], true);
        assert_eq!(v["id"], "workshop-yard");
        assert_eq!(v["position"], serde_json::json!([1234.5, -678.9, 21.3]));
        assert_eq!(v["go"], 3);
        let props = v["props"].as_array().unwrap();
        assert_eq!(props.len(), 2);
        assert_eq!(props[0]["model"], "prop_am_table_dining_01a");
        assert_eq!(props[0]["offset"], serde_json::json!([1.5, 0, -1]));
        assert_eq!(props[0]["heading"], 0);
        assert_eq!(props[1]["offset"], serde_json::json!([-2, 3.25, -1]));
        // Keys are text and unique; the label is not sent.
        let k = keys(&text);
        assert_ne!(k[0], k[1]);
        assert!(props[0].get("label").is_none());
        // The field order of the contract.
        let order = ["\"format\"", "\"seq\"", "\"active\"", "\"id\"", "\"position\"", "\"go\"", "\"props\""];
        let pos: Vec<usize> = order.iter().map(|f| text.find(f).unwrap()).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]));

        let off: Value = serde_json::from_str(&preview_text(18, None, 3)).unwrap();
        assert_eq!(off["active"], false);
        assert_eq!(off["props"].as_array().unwrap().len(), 0);
        assert_eq!(off["go"], 3);
    }

    #[test]
    fn keys_are_stable_and_not_saved() {
        let mut doc = Doc::new_unsaved(place());
        let before = keys(&preview_text(1, Some(&doc.data), 0));
        // An edit keeps the keys.
        doc.data.props[0].offset[0] += 2.0;
        doc.data.props[1].model = "prop_bench_01a".into();
        doc.commit();
        assert_eq!(keys(&preview_text(2, Some(&doc.data), 0)), before);
        // A new prop and a duplicate get new keys.
        let dup = doc.data.props[0].duplicate();
        doc.data.props.push(dup);
        doc.data.props.push(Prop::new("prop_bench_01a", "", [0.0, 0.0, -1.0]));
        doc.commit();
        let after_add = keys(&preview_text(3, Some(&doc.data), 0));
        assert_eq!(after_add[..2], before[..]);
        assert_eq!(after_add.len(), 4);
        assert_eq!(after_add.iter().collect::<HashSet<_>>().len(), 4);
        // Undo and redo bring back the same keys.
        assert!(doc.undo());
        assert_eq!(keys(&preview_text(4, Some(&doc.data), 0)), before);
        assert!(doc.undo());
        assert_eq!(keys(&preview_text(5, Some(&doc.data), 0)), before);
        assert!(doc.redo());
        assert!(doc.redo());
        assert_eq!(keys(&preview_text(6, Some(&doc.data), 0)), after_add);
        // The key never reaches the premises file, and a loaded file gets
        // fresh keys while comparing equal.
        let saved = doc.data.to_pretty();
        assert!(!saved.contains("\"key\""));
        let again = Premises::from_str(&saved).unwrap();
        assert_eq!(again, doc.data);
        assert_ne!(again.props[0].key, doc.data.props[0].key);
    }

    #[test]
    fn writer_writes_only_changes_and_counts_seq() {
        let dir = temp("writer");
        let file = dir.join(FILE);
        let t0 = Instant::now();
        let mut w = Writer::new(&dir);
        assert_eq!(w.seq(), 0);
        // Inactive before anything was shown: nothing is written.
        assert_eq!(w.update(None, 0, t0), Ok(Outcome::Unchanged));
        assert!(!file.exists());

        let mut p = place();
        assert_eq!(w.update(Some(&p), 0, t0), Ok(Outcome::Written));
        assert_eq!(w.seq(), 1);
        assert_eq!(w.sent_props(), 2);
        let first = std::fs::read_to_string(&file).unwrap();
        assert!(first.contains("\"seq\": 1,"));
        // The same content again: no write, even much later.
        assert_eq!(w.update(Some(&p), 0, t0 + Duration::from_secs(5)), Ok(Outcome::Unchanged));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), first);

        // A change right after a write waits.
        let t1 = t0 + Duration::from_secs(10);
        p.props[0].offset[0] = 3.0;
        assert_eq!(w.update(Some(&p), 0, t1), Ok(Outcome::Written));
        assert_eq!(w.seq(), 2);
        p.props[0].offset[0] = 3.5;
        match w.update(Some(&p), 0, t1 + Duration::from_millis(50)).unwrap() {
            Outcome::Later(d) => assert_eq!(d, Duration::from_millis(100)),
            other => panic!("expected Later, got {other:?}"),
        }
        assert_eq!(w.seq(), 2);
        assert_eq!(w.update(Some(&p), 0, t1 + Duration::from_millis(150)), Ok(Outcome::Written));
        assert_eq!(w.seq(), 3);
        // Raising "go" is a change.
        assert_eq!(w.update(Some(&p), 1, t1 + Duration::from_secs(1)), Ok(Outcome::Written));
        assert_eq!(w.seq(), 4);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["go"], 1);
        assert_eq!(v["seq"], 4);

        // Switching off writes one inactive file at once, then nothing more.
        assert_eq!(w.update(Some(&p), 1, t1 + Duration::from_secs(2)), Ok(Outcome::Unchanged));
        assert_eq!(w.finish(1), Ok(Outcome::Written));
        assert_eq!(w.seq(), 5);
        assert!(!w.active());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["active"], false);
        assert_eq!(v["go"], 1);
        assert_eq!(w.finish(1), Ok(Outcome::Unchanged));
        assert_eq!(w.seq(), 5);
        assert!(!dir.join("preview.json.tmp").exists());

        // A new session continues after the old file's seq.
        let mut w2 = Writer::new(&dir);
        assert_eq!(w2.seq(), 0);
        assert_eq!(w2.update(Some(&p), 0, Instant::now()), Ok(Outcome::Written));
        assert_eq!(w2.seq(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const GOOD: &str = r#"{
      "format": 1,
      "time": "2026-12-13T21:05:11Z",
      "seq": 17,
      "active": true,
      "id": "workshop-yard",
      "in_world": true,
      "shown": 1, "loading": 1, "failed": 1,
      "props": [
        { "key": "7", "state": "shown" },
        { "key": "8", "state": "loading" },
        { "key": "9", "state": "failed", "error": "unknown model" }
      ],
      "note": "1 prop left out"
    }"#;

    #[test]
    fn state_parser() {
        let s = parse_state(GOOD).unwrap();
        assert_eq!(s.seq, 17);
        assert!(s.active && s.in_world);
        assert_eq!(s.id, "workshop-yard");
        assert_eq!((s.shown, s.loading, s.failed), (1, 1, 1));
        assert_eq!(s.prop("9").unwrap().state, PropState::Failed);
        assert_eq!(s.prop("9").unwrap().error, "unknown model");
        assert_eq!(s.prop("8").unwrap().state, PropState::Loading);
        assert!(s.prop("10").is_none());
        assert_eq!(s.note, "1 prop left out");

        // Broken files give None.
        assert!(parse_state("").is_none());
        assert!(parse_state("{ \"seq\": 3, ").is_none());
        assert!(parse_state("[1, 2]").is_none());
        assert!(parse_state(r#"{"format":1}"#).is_none());
        assert!(parse_state(r#"{"format":2,"seq":3}"#).is_none());
        assert!(parse_state(r#"{"seq":"three"}"#).is_none());

        // Unknown fields are ignored; missing counts come from the list.
        let s = parse_state(
            r#"{"seq":4,"in_world":true,"future":{"x":[1]},"props":[{"key":"1","state":"failed","error":"bad","extra":1},{"key":"2","state":"glowing"},{"state":"shown"}]}"#,
        )
        .unwrap();
        assert_eq!(s.seq, 4);
        assert_eq!((s.shown, s.loading, s.failed), (0, 0, 1));
        assert_eq!(s.props.len(), 2);
        assert_eq!(s.prop("2").unwrap().state, PropState::Other("glowing".into()));
        assert_eq!(s.note, "");
    }

    #[test]
    fn status_combination() {
        let fresh = live::Status::Fresh(live::Live {
            time: String::new(),
            in_world: true,
            position: [0.0; 3],
            heading: 0.0,
        });
        let s = parse_state(GOOD).unwrap();
        // A state without a fresh live.json is stale.
        assert_eq!(combine(&live::Status::Stale, Some(&s), 17, 3), Status::GameNotRunning);
        assert_eq!(combine(&live::Status::Missing, Some(&s), 17, 3), Status::GameNotRunning);
        assert_eq!(Status::GameNotRunning.text(), "Game not running");
        // It must answer the last file written.
        assert_eq!(combine(&fresh, Some(&s), 18, 3), Status::Waiting);
        assert_eq!(combine(&fresh, Some(&s), 0, 0), Status::Waiting);
        assert_eq!(combine(&fresh, None, 17, 3), Status::Waiting);
        assert_eq!(Status::Waiting.text(), "Waiting for the game");
        assert!(!Status::Waiting.is_current());
        // Current.
        let st = combine(&fresh, Some(&s), 17, 3);
        assert_eq!(st, Status::Showing { shown: 1, total: 3, loading: 1, failed: 1 });
        assert_eq!(st.text(), "Showing 1 of 3, 1 loading, 1 failed");
        assert!(st.is_current());
        assert_eq!(
            Status::Showing { shown: 12, total: 14, loading: 1, failed: 1 }.text(),
            "Showing 12 of 14, 1 loading, 1 failed"
        );
        assert_eq!(Status::Showing { shown: 5, total: 5, loading: 0, failed: 0 }.text(), "Showing 5 of 5");
        // Not in the world yet.
        let mut away = s.clone();
        away.in_world = false;
        assert_eq!(combine(&fresh, Some(&away), 17, 3), Status::NotInWorld);
        assert_eq!(Status::NotInWorld.text(), "Player not in the world yet");
        // A fresh but unreadable live.json still means the game runs.
        assert_eq!(combine(&live::Status::Unreadable, Some(&s), 17, 3).is_current(), true);
    }

    #[test]
    fn state_file_reading() {
        let dir = temp("state");
        assert_eq!(read_state(&dir), Ok(None));
        std::fs::write(dir.join(STATE_FILE), GOOD).unwrap();
        assert_eq!(read_state(&dir).unwrap().unwrap().seq, 17);
        std::fs::write(dir.join(STATE_FILE), "{ half").unwrap();
        assert_eq!(read_state(&dir), Err(()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

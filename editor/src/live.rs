//! The player's live position, written by the running mod to `live.json`
//! (about twice a second, and at least every 2 s). The editor only reads it.

use std::path::Path;
use std::time::{Duration, SystemTime};

/// Older than this, the game is taken as not running.
pub const STALE_AFTER: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub time: String,
    pub in_world: bool,
    pub position: [f64; 3],
    pub heading: f64,
}

pub fn parse(text: &str) -> Option<Live> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let o = v.as_object()?;
    let pos = o.get("position")?.as_array()?;
    if pos.len() < 3 {
        return None;
    }
    let mut p = [0.0; 3];
    for (i, item) in pos.iter().take(3).enumerate() {
        p[i] = item.as_f64()?;
    }
    Some(Live {
        time: o.get("time").and_then(|t| t.as_str()).unwrap_or("").to_string(),
        in_world: o.get("in_world").and_then(|b| b.as_bool()).unwrap_or(false),
        position: p,
        heading: o.get("heading").and_then(|h| h.as_f64()).unwrap_or(0.0),
    })
}

/// Whether a file last written at `modified` is fresh at `now`. A time in the
/// future (clock skew) counts as fresh.
pub fn is_fresh(modified: SystemTime, now: SystemTime) -> bool {
    match now.duration_since(modified) {
        Ok(age) => age <= STALE_AFTER,
        Err(_) => true,
    }
}

/// What the editor knows about the game right now.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// No live.json in the mod folder.
    Missing,
    /// live.json exists but was not written lately.
    Stale,
    /// The file is fresh but could not be read.
    Unreadable,
    /// Fresh, with a position.
    Fresh(Live),
}

impl Status {
    pub fn player(&self) -> Option<&Live> {
        match self {
            Status::Fresh(l) if l.in_world => Some(l),
            _ => None,
        }
    }
}

/// Reads `live.json` from the mod folder.
pub fn read(folder: &Path, now: SystemTime) -> Status {
    let path = folder.join("live.json");
    let modified = match std::fs::metadata(&path).and_then(|m| m.modified()) {
        Ok(m) => m,
        Err(_) => return Status::Missing,
    };
    if !is_fresh(modified, now) {
        return Status::Stale;
    }
    match std::fs::read_to_string(&path).ok().and_then(|t| parse(&t)) {
        Some(l) => Status::Fresh(l),
        None => Status::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_mod_format() {
        let l = parse(r#"{ "time": "2026-12-13T19:50:01", "in_world": true, "position": [-461.2, 1223.5, 3.1], "heading": 123.4 }"#).unwrap();
        assert!(l.in_world);
        assert_eq!(l.position, [-461.2, 1223.5, 3.1]);
        assert_eq!(l.heading, 123.4);
        assert!(parse("{}").is_none());
        assert!(parse(r#"{"position":[1,2]}"#).is_none());
        assert!(parse("garbage").is_none());
    }

    #[test]
    fn freshness() {
        let now = SystemTime::now();
        assert!(is_fresh(now - Duration::from_secs(1), now));
        assert!(is_fresh(now - Duration::from_secs(5), now));
        assert!(!is_fresh(now - Duration::from_secs(6), now));
        assert!(is_fresh(now + Duration::from_secs(3), now));
    }

    #[test]
    fn stale_and_missing_files() {
        let dir = std::env::temp_dir().join(format!("vodkaedit-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir, SystemTime::now()), Status::Missing);
        std::fs::write(
            dir.join("live.json"),
            r#"{"time":"x","in_world":true,"position":[1,2,3],"heading":0}"#,
        )
        .unwrap();
        let fresh = read(&dir, SystemTime::now());
        assert!(fresh.player().is_some());
        // Ten seconds later, the same file is stale.
        let later = SystemTime::now() + Duration::from_secs(10);
        assert_eq!(read(&dir, later), Status::Stale);
        // Out of the world (loading, menu): no player marker.
        std::fs::write(
            dir.join("live.json"),
            r#"{"time":"x","in_world":false,"position":[1,2,3],"heading":0}"#,
        )
        .unwrap();
        assert!(read(&dir, SystemTime::now()).player().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

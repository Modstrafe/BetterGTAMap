//! Unsaved work, kept aside while one works, so that a crash or a power cut
//! does not take it. It is written next to the editor's settings and never into
//! the property's own files: those change only when one saves.

use crate::model::{write_atomic, Premises, Vehicle};
use crate::store::Store;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The longest that work goes without being kept.
pub const EVERY: Duration = Duration::from_secs(20);
const FORMAT: i64 = 1;

/// Keeps the unsaved documents of one folder in one file.
#[derive(Debug)]
pub struct Keeper {
    file: PathBuf,
    folder: PathBuf,
    last: Option<Instant>,
    written: Option<String>,
}

/// What was kept, read back.
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    /// Seconds since 1970.
    pub at: u64,
    pub premises: Vec<(Option<PathBuf>, Premises)>,
    pub vehicles: Vec<(Option<PathBuf>, Vehicle)>,
}

impl Kept {
    pub fn count(&self) -> usize {
        self.premises.len() + self.vehicles.len()
    }

    pub fn names(&self) -> Vec<String> {
        let name = |n: &str, id: &str| if n.is_empty() { id.to_string() } else { n.to_string() };
        self.premises.iter().map(|(_, p)| name(&p.name, &p.id)).chain(self.vehicles.iter().map(|(_, v)| name(&v.name, &v.id))).collect()
    }

    /// Puts it back into the folder's documents, unsaved as it was. One that
    /// has the file it came from takes that one's place, with an undo step back
    /// to what is in the file.
    pub fn restore(self, store: &mut Store) {
        for (path, p) in self.premises {
            put_back(&mut store.premises, path, p, |p| &mut p.id);
        }
        for (path, v) in self.vehicles {
            put_back(&mut store.vehicles, path, v, |v| &mut v.id);
        }
    }
}

fn put_back<T: Clone + PartialEq>(docs: &mut Vec<crate::store::Doc<T>>, path: Option<PathBuf>, data: T, id: impl Fn(&mut T) -> &mut String) {
    if let Some(d) = docs.iter_mut().find(|d| path.is_some() && d.path == path) {
        d.commit();
        d.data = data;
        d.commit();
        return;
    }
    // New, or its file is gone since.
    let mut data = data;
    let taken: Vec<String> = docs.iter_mut().map(|d| id(&mut d.data).clone()).collect();
    let refs: Vec<&str> = taken.iter().map(String::as_str).collect();
    let own = crate::model::unique_id(id(&mut data), &refs);
    *id(&mut data) = own;
    docs.push(crate::store::Doc::new_unsaved(data));
}

impl Keeper {
    /// `dir` is the folder for all such files; each property folder has one.
    pub fn new(dir: &Path, folder: &Path) -> Keeper {
        let name = folder.to_string_lossy().to_lowercase().replace('/', "\\");
        Keeper { file: dir.join(format!("{:016x}.json", fnv(name.as_bytes()))), folder: folder.to_path_buf(), last: None, written: None }
    }

    /// What an earlier run kept and never saved.
    pub fn found(&self) -> Option<Kept> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&self.file).ok()?).ok()?;
        let same = v.get("folder").and_then(Value::as_str) == Some(&*self.folder.to_string_lossy());
        if !same || v.get("format").and_then(Value::as_i64) != Some(FORMAT) {
            return None;
        }
        let docs = |key: &str| v.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
        let path = |d: &Value| d.get("path").and_then(Value::as_str).map(PathBuf::from);
        let kept = Kept {
            at: v.get("at").and_then(Value::as_u64).unwrap_or(0),
            premises: docs("premises").iter().filter_map(|d| Some((path(d), Premises::from_json(d.get("data")?.clone()).ok()?))).collect(),
            vehicles: docs("vehicles").iter().filter_map(|d| Some((path(d), Vehicle::from_json(d.get("data")?.clone()).ok()?))).collect(),
        };
        (kept.count() > 0).then_some(kept)
    }

    /// Keeps what is unsaved, at most every [`EVERY`]; with nothing unsaved the
    /// file goes away. To be called as often as one likes.
    pub fn keep(&mut self, store: &Store, now: Instant) -> Result<(), String> {
        let idle = store.dirty_count() == 0 && self.written.is_none();
        if idle || self.last.is_some_and(|t| now.duration_since(t) < EVERY) {
            return Ok(());
        }
        self.last = Some(now);
        self.keep_now(store)
    }

    fn keep_now(&mut self, store: &Store) -> Result<(), String> {
        if store.dirty_count() == 0 {
            self.forget();
            return Ok(());
        }
        let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
        let premises: Vec<Value> = store.premises.iter().filter(|d| d.is_dirty()).map(|d| json!({ "path": path(&d.path), "data": d.data.to_json() })).collect();
        let vehicles: Vec<Value> = store.vehicles.iter().filter(|d| d.is_dirty()).map(|d| json!({ "path": path(&d.path), "data": d.data.to_json() })).collect();
        let body = json!({ "premises": premises, "vehicles": vehicles }).to_string();
        if self.written.as_ref() == Some(&body) {
            return Ok(());
        }
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let text = json!({ "format": FORMAT, "folder": self.folder.to_string_lossy(), "at": at, "premises": premises, "vehicles": vehicles });
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot keep unsaved work: {e}"))?;
        }
        write_atomic(&self.file, &text.to_string()).map_err(|e| format!("cannot keep unsaved work: {e}"))?;
        self.written = Some(body);
        Ok(())
    }

    /// Everything is saved, or the person threw it away.
    pub fn forget(&mut self) {
        let _ = std::fs::remove_file(&self.file);
        self.written = None;
    }
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Doc;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mapmaster-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn place(id: &str, name: &str) -> Premises {
        Premises { id: id.into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn unsaved_work_comes_back_after_a_crash_and_the_files_are_untouched() {
        let d = dir("crash");
        let folder = d.join("mod");
        let mut store = Store { folder: folder.clone(), ..Default::default() };
        store.premises.push(Doc::new_unsaved(place("prop.a", "A")));
        store.save_premises(0).unwrap();
        let on_disk = std::fs::read(store.premises[0].path.as_ref().unwrap()).unwrap();
        store.premises[0].data.price = 777;
        store.premises.push(Doc::new_unsaved(place("prop.b", "B")));
        let mut k = Keeper::new(&d.join("kept"), &folder);
        k.keep(&store, Instant::now()).unwrap();

        // The program is gone; another one opens the folder.
        let mut again = Store::load(&folder);
        assert_eq!(std::fs::read(again.premises[0].path.as_ref().unwrap()).unwrap(), on_disk);
        let kept = Keeper::new(&d.join("kept"), &folder).found().expect("kept");
        assert_eq!(kept.names(), ["A", "B"]);
        kept.restore(&mut again);
        assert_eq!(again.premises.len(), 2);
        assert_eq!(again.premises[0].data.price, 777);
        assert!(again.premises.iter().all(|p| p.is_dirty()));
        assert!(again.premises[0].undo() && again.premises[0].data.price != 777, "undo leads back to the file");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn saving_everything_leaves_nothing_behind() {
        let d = dir("saved");
        let mut store = Store { folder: d.join("mod"), ..Default::default() };
        store.premises.push(Doc::new_unsaved(place("prop.a", "A")));
        let mut k = Keeper::new(&d.join("kept"), &store.folder);
        let t = Instant::now();
        k.keep(&store, t).unwrap();
        assert!(k.found().is_some());
        assert!(store.save_all().is_empty());
        k.keep(&store, t + Duration::from_secs(1)).unwrap();
        assert!(k.found().is_some(), "not before its time");
        k.keep(&store, t + EVERY).unwrap();
        assert!(k.found().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn another_folder_and_a_broken_file_give_nothing() {
        let d = dir("other");
        let mut store = Store { folder: d.join("one"), ..Default::default() };
        store.premises.push(Doc::new_unsaved(place("prop.a", "A")));
        let mut k = Keeper::new(&d.join("kept"), &store.folder);
        k.keep(&store, Instant::now()).unwrap();
        assert!(Keeper::new(&d.join("kept"), &d.join("two")).found().is_none());
        std::fs::write(&k.file, "{ half").unwrap();
        assert!(k.found().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_new_one_with_an_id_that_is_taken_by_now_gets_another() {
        let mut store = Store::default();
        store.premises.push(Doc::new_unsaved(place("prop.a", "Taken")));
        Kept { at: 0, premises: vec![(None, place("prop.a", "Kept"))], vehicles: vec![] }.restore(&mut store);
        assert_eq!(store.premises.len(), 2);
        assert_ne!(store.premises[1].data.id, "prop.a");
    }
}

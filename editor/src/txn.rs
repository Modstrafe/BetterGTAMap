//! Several changes to files that happen together or not at all.
//!
//! Used by the package manager ([`crate::installed`]) and by the installer. The
//! new content is written beside the old one and its hash is read back; only
//! then are files renamed into place. A journal says what was meant, so that a
//! change cut short (a crash, a full disk, a power cut) is taken back by
//! [`recover`] at the next start.
//!
//! In the work folder of the first root:
//!
//! ```text
//! journal.json   what is being changed, and how far it got
//! new-<n>        what is to become file n
//! old-<n>        what file n was
//! ```
//!
//! Other roots (they may be on other drives) have a work folder of their own
//! with their `new-` and `old-` files, because a rename stays on one drive.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Every write to the disk goes through this, so that tests can make any of
/// them fail.
pub trait Disk {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        use io::Write as _;
        let mut f = fs::File::create(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        patiently(|| fs::rename(from, to))
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        patiently(|| fs::remove_file(path))
    }
    fn make_dir(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }
    /// Only when it is empty.
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        fs::remove_dir(path)
    }
}

pub struct RealDisk;
impl Disk for RealDisk {}

/// A virus scanner holds a new file for a moment: try again before giving up.
fn patiently(work: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match work() {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tries < 5 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            done => return done,
        }
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The hash of a file; `None` when there is none.
pub fn hash_of(path: &Path) -> Result<Option<String>, String> {
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(format!("{:x}", h.finalize())))
}

/// One file to be written, replaced or removed.
pub struct Change {
    /// Which of the roots it is in.
    pub root: usize,
    /// Its place there, with forward slashes.
    pub path: String,
    /// What is there now, by its hash; `None`: nothing. When it is something
    /// else by the time of the change, nothing is done at all.
    pub before: Option<String>,
    /// What is to be there; `None`: nothing.
    pub after: Option<Vec<u8>>,
}

/// A part of a path that stays inside its root: no drive, no "..", nothing
/// Windows reads as something else.
pub fn is_inside(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 400
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.chars().any(|c| matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c < ' ')
                && !part.ends_with(['.', ' '])
        })
}

/// `root` joined with a path of forward slashes.
pub fn at(root: &Path, path: &str) -> PathBuf {
    path.split('/').fold(root.to_path_buf(), |p, part| p.join(part))
}

/// What [`recover`] found.
#[derive(Clone, Debug, PartialEq)]
pub enum Recovered {
    Nothing,
    /// A change had been cut short and was taken back.
    TakenBack,
    /// A change was complete; only its leftovers were removed.
    TidiedUp,
}

/// The set of changes: where, and the name of the work folder in each root.
pub struct Txn<'a> {
    pub disk: &'a dyn Disk,
    pub roots: Vec<PathBuf>,
    pub work: &'a str,
}

const JOURNAL: &str = "journal.json";

impl Txn<'_> {
    fn work_dir(&self, root: usize) -> PathBuf {
        at(&self.roots[root], self.work)
    }

    fn journal(&self) -> PathBuf {
        self.work_dir(0).join(JOURNAL)
    }

    fn write_journal(&self, doc: &Value) -> Result<(), String> {
        let path = self.journal();
        let tmp = path.with_extension("tmp");
        let text = serde_json::to_vec_pretty(doc).map_err(|e| e.to_string())?;
        self.disk.write(&tmp, &text).and_then(|_| self.disk.rename(&tmp, &path)).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Makes a folder and those above it; what did not exist goes into `made`.
    fn make_dirs(&self, dir: &Path, made: &mut Vec<PathBuf>) -> Result<(), String> {
        let mut missing: Vec<&Path> = dir.ancestors().take_while(|p| !p.as_os_str().is_empty() && !p.is_dir()).collect();
        missing.reverse();
        for p in missing {
            self.disk.make_dir(p).map_err(|e| format!("{}: {e}", p.display()))?;
            made.push(p.to_path_buf());
        }
        Ok(())
    }

    /// Does all of `changes`, then `finish` (for what is not a file), or leaves
    /// everything as it was. `note` is kept in the journal; `undo` is given it
    /// when `finish` has to be taken back.
    pub fn commit(
        &self,
        changes: Vec<Change>,
        note: Value,
        finish: &mut dyn FnMut() -> Result<(), String>,
        undo: &mut dyn FnMut(&Value) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.journal().exists() {
            return Err("an earlier change was cut short and has to be repaired first".into());
        }
        for (i, c) in changes.iter().enumerate() {
            if !is_inside(&c.path) || c.root >= self.roots.len() {
                return Err(format!("\"{}\" is not a place inside the folder", c.path));
            }
            if changes[..i].iter().any(|o| o.root == c.root && o.path.eq_ignore_ascii_case(&c.path)) {
                return Err(format!("\"{}\" would be changed twice", c.path));
            }
            let path = at(&self.roots[c.root], &c.path);
            if hash_of(&path)? != c.before {
                return Err(format!("{} was changed by something else meanwhile; nothing was done", path.display()));
            }
        }
        // A change to what is already there is none.
        let changes: Vec<(Change, Option<String>)> = changes
            .into_iter()
            .map(|c| {
                let after = c.after.as_deref().map(sha256);
                (c, after)
            })
            .filter(|(c, after)| c.before != *after)
            .collect();

        // Every folder that will be made is written down before it is made.
        let mut wanted: Vec<PathBuf> = Vec::new();
        let mut want = |dir: &Path| {
            let mut missing: Vec<PathBuf> =
                dir.ancestors().take_while(|p| !p.as_os_str().is_empty() && !p.is_dir()).map(Path::to_path_buf).collect();
            missing.reverse();
            for p in missing {
                if !wanted.contains(&p) {
                    wanted.push(p);
                }
            }
        };
        self.roots.iter().for_each(|r| want(r));
        for (c, _) in changes.iter().filter(|(c, _)| c.after.is_some()) {
            if let Some(dir) = at(&self.roots[c.root], &c.path).parent() {
                want(dir);
            }
        }
        let doc = |state: &str| {
            json!({
                "format": 1,
                "state": state,
                "roots": self.roots.iter().map(|r| r.to_string_lossy()).collect::<Vec<_>>(),
                "folders": wanted.iter().map(|r| r.to_string_lossy()).collect::<Vec<_>>(),
                "note": note,
                "changes": changes.iter().map(|(c, after)| json!({"root": c.root, "path": c.path, "before": c.before, "after": after})).collect::<Vec<_>>(),
            })
        };

        let result = (|| {
            let mut made = Vec::new();
            self.make_dirs(&self.work_dir(0), &mut made)?;
            self.sweep(0);
            self.write_journal(&doc("staging"))?;
            for root in 1..self.roots.len() {
                self.make_dirs(&self.work_dir(root), &mut made)?;
                self.sweep(root);
            }
            for (n, (c, after)) in changes.iter().enumerate() {
                let Some(bytes) = &c.after else { continue };
                let new = self.work_dir(c.root).join(format!("new-{n}"));
                self.disk.write(&new, bytes).map_err(|e| format!("{}: {e}", new.display()))?;
                if hash_of(&new)? != *after {
                    return Err(format!("{} did not read back as it was written", new.display()));
                }
            }
            self.write_journal(&doc("started"))?;
            for (n, (c, after)) in changes.iter().enumerate() {
                let path = at(&self.roots[c.root], &c.path);
                let say = |e: io::Error| format!("{}: {e}", path.display());
                if c.before.is_some() {
                    self.disk.rename(&path, &self.work_dir(c.root).join(format!("old-{n}"))).map_err(say)?;
                }
                if after.is_some() {
                    if let Some(dir) = path.parent() {
                        self.make_dirs(dir, &mut made)?;
                    }
                    self.disk.rename(&self.work_dir(c.root).join(format!("new-{n}")), &path).map_err(say)?;
                }
            }
            finish()?;
            self.write_journal(&doc("done"))
        })();
        match result {
            Ok(()) => {
                // What cannot be removed now is removed by the next recovery.
                let _ = self.tidy(&doc("done"), false);
                Ok(())
            }
            Err(why) => match self.recover(undo) {
                Ok(_) => Err(format!("{why}. Nothing was changed.")),
                Err(e) => Err(format!("{why}. Taking it back did not work either ({e}); it is tried again at the next start.")),
            },
        }
    }

    /// Finishes what an earlier change left: takes it back when it was cut
    /// short, removes its leftovers when it was complete. `undo` takes back what
    /// is not a file, given the note of that change. The roots are those the
    /// journal names.
    pub fn recover(&self, undo: &mut dyn FnMut(&Value) -> Result<(), String>) -> Result<Recovered, String> {
        let journal = self.journal();
        let text = match fs::read(&journal) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Cut short before anything was written down: nothing but the
                // work folder can be there.
                let dir = self.work_dir(0);
                if dir.is_dir() {
                    self.sweep(0);
                    let _ = self.disk.remove_dir(&dir);
                }
                return Ok(Recovered::Nothing);
            }
            Err(e) => return Err(format!("{}: {e}", journal.display())),
        };
        let doc: Value = serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", journal.display()))?;
        let strings = |key: &str| -> Vec<PathBuf> {
            doc[key].as_array().map(|a| a.iter().filter_map(Value::as_str).map(PathBuf::from).collect()).unwrap_or_default()
        };
        let there = Txn { disk: self.disk, roots: strings("roots"), work: self.work };
        if there.roots.first() != self.roots.first() {
            return Err(format!("{} is of another folder", journal.display()));
        }
        match doc["state"].as_str() {
            Some("done") => there.tidy(&doc, false).map(|_| Recovered::TidiedUp),
            Some("staging") => there.tidy(&doc, true).map(|_| Recovered::TakenBack),
            Some("started") => {
                undo(&doc["note"])?;
                let empty = Vec::new();
                for (n, c) in doc["changes"].as_array().unwrap_or(&empty).iter().enumerate().rev() {
                    let root = c["root"].as_u64().map(|r| r as usize).filter(|r| *r < there.roots.len()).ok_or("the journal is damaged")?;
                    let path = c["path"].as_str().filter(|p| is_inside(p)).ok_or("the journal is damaged")?;
                    there.take_back(n, root, path, c["before"].as_str(), c["after"].as_str())?;
                }
                there.tidy(&doc, true).map(|_| Recovered::TakenBack)
            }
            _ => Err(format!("{} is damaged", journal.display())),
        }
    }

    /// Puts file `n` back to what it was. May itself be cut short and repeated.
    fn take_back(&self, n: usize, root: usize, path: &str, before: Option<&str>, after: Option<&str>) -> Result<(), String> {
        let path = at(&self.roots[root], path);
        let say = |e: io::Error| format!("{}: {e}", path.display());
        let (new, old) = (self.work_dir(root).join(format!("new-{n}")), self.work_dir(root).join(format!("old-{n}")));
        // The new file is in its place exactly when it is no longer in the work folder.
        if after.is_some() && !new.exists() {
            match hash_of(&path)? {
                Some(h) if Some(h.as_str()) == after => self.disk.remove(&path).map_err(say)?,
                Some(h) if Some(h.as_str()) == before => {}
                // Somebody wrote another file there since: theirs is kept, aside.
                Some(_) if old.exists() => {
                    let mut aside = path.clone().into_os_string();
                    aside.push(".found-during-repair");
                    self.disk.rename(&path, Path::new(&aside)).map_err(say)?;
                }
                _ => {}
            }
        }
        if old.exists() {
            self.disk.rename(&old, &path).map_err(say)?;
        }
        Ok(())
    }

    /// Removes what a change may have left in the work folder of a root, but
    /// not the journal.
    fn sweep(&self, root: usize) {
        for e in fs::read_dir(self.work_dir(root)).into_iter().flatten().flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("new-") || name.starts_with("old-") || name == "journal.tmp" {
                let _ = self.disk.remove(&e.path());
            }
        }
    }

    /// Removes the work folders, the journal last. `folders`: also the folders
    /// that were made for the change, when nothing is in them.
    fn tidy(&self, doc: &Value, folders: bool) -> Result<(), String> {
        for root in (0..self.roots.len()).rev() {
            self.sweep(root);
            if root > 0 {
                let _ = self.disk.remove_dir(&self.work_dir(root));
            }
        }
        // The journal stays as long as there is something for the next repair to do.
        let held = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten().any(|e| !e.file_name().to_string_lossy().starts_with("journal"));
        if held(&self.work_dir(0)) || (1..self.roots.len()).any(|r| self.work_dir(r).is_dir()) {
            return Err("some replaced files are still in use".into());
        }
        let made: Vec<&str> = doc["folders"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let home = self.work_dir(0);
        if folders {
            // Those that hold the journal go after it.
            for dir in made.iter().rev().map(Path::new).filter(|d| !home.starts_with(d)) {
                let _ = self.disk.remove_dir(dir);
            }
        }
        let journal = self.journal();
        self.disk.remove(&journal).map_err(|e| format!("{}: {e}", journal.display()))?;
        let _ = self.disk.remove_dir(&home);
        if folders {
            for dir in made.iter().rev().map(Path::new).filter(|d| home.starts_with(d)) {
                let _ = self.disk.remove_dir(dir);
            }
        }
        Ok(())
    }
}

/// Nothing to take back beside the files.
pub fn nothing(_: &Value) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
pub mod testing {
    //! A disk that fails when it is told to.
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum How {
        /// One operation fails; those after it work.
        Once,
        /// Nothing works any more, as when the program is killed.
        FromThenOn,
    }

    pub struct Faulty {
        left: Cell<usize>,
        how: How,
        pub failed: Cell<bool>,
    }

    impl Faulty {
        /// The operation number `n` (from 0) is the first to fail.
        pub fn new(n: usize, how: How) -> Faulty {
            Faulty { left: Cell::new(n), how, failed: Cell::new(false) }
        }

        fn step(&self) -> io::Result<()> {
            if self.failed.get() {
                return if self.how == How::FromThenOn { Err(io::Error::other("the program is gone")) } else { Ok(()) };
            }
            match self.left.get() {
                0 => {
                    self.failed.set(true);
                    Err(io::Error::other("a made-up failure"))
                }
                n => {
                    self.left.set(n - 1);
                    Ok(())
                }
            }
        }
    }

    impl Disk for Faulty {
        fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
            if let Err(e) = self.step() {
                // Cut short in the middle of the file.
                if fs::File::create(path).is_ok() {
                    let _ = fs::write(path, &bytes[..bytes.len() / 2]);
                }
                return Err(e);
            }
            // Not waiting for the drive: only the order matters here.
            fs::write(path, bytes)
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.step()?;
            RealDisk.rename(from, to)
        }
        fn remove(&self, path: &Path) -> io::Result<()> {
            self.step()?;
            RealDisk.remove(path)
        }
        fn make_dir(&self, path: &Path) -> io::Result<()> {
            self.step()?;
            RealDisk.make_dir(path)
        }
        fn remove_dir(&self, path: &Path) -> io::Result<()> {
            self.step()?;
            RealDisk.remove_dir(path)
        }
    }

    /// Every file and folder under `dir`, files with their content.
    pub fn tree(dir: &Path) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
        fn walk(base: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Option<Vec<u8>>>) {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                let name = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                if p.is_dir() {
                    out.insert(name, None);
                    walk(base, &p, out);
                } else {
                    out.insert(name, Some(fs::read(&p).unwrap()));
                }
            }
        }
        let mut out = Default::default();
        walk(dir, dir, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use std::cell::RefCell;

    const WORK: &str = "work";

    /// Two roots, as an installer has: one with files, one that is not there yet.
    fn start(dir: &Path) -> Vec<PathBuf> {
        let a = dir.join("a");
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::write(a.join("stays.txt"), "stays").unwrap();
        fs::write(a.join("replaced.txt"), "old").unwrap();
        fs::write(a.join("sub/removed.txt"), "gone soon").unwrap();
        vec![a, dir.join("b").join("deep")]
    }

    fn changes() -> Vec<Change> {
        let c = |root, path: &str, before: Option<&str>, after: Option<&str>| Change {
            root,
            path: path.into(),
            before: before.map(|b| sha256(b.as_bytes())),
            after: after.map(|a| a.as_bytes().to_vec()),
        };
        vec![
            c(0, "replaced.txt", Some("old"), Some("new")),
            c(0, "sub/removed.txt", Some("gone soon"), None),
            c(0, "more/inner/added.txt", None, Some("added")),
            c(0, "stays.txt", Some("stays"), Some("stays")),
            c(1, "x/other.txt", None, Some("other drive")),
        ]
    }

    /// Runs the change on `disk`; `flag` stands for what is not a file.
    fn run(disk: &dyn Disk, roots: &[PathBuf], flag: &RefCell<&str>) -> Result<(), String> {
        let t = Txn { disk, roots: roots.to_vec(), work: WORK };
        t.commit(
            changes(),
            json!({"was": *flag.borrow()}),
            &mut || {
                *flag.borrow_mut() = "after";
                Ok(())
            },
            &mut |n| {
                assert_eq!(n["was"], "before");
                *flag.borrow_mut() = "before";
                Ok(())
            },
        )
    }

    #[test]
    fn all_of_it_happens_and_nothing_is_left_over() {
        let d = tempfile::tempdir().unwrap();
        let roots = start(d.path());
        let flag = RefCell::new("before");
        run(&RealDisk, &roots, &flag).unwrap();
        let t = tree(d.path());
        let names: Vec<&str> = t.iter().filter(|(_, v)| v.is_some()).map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["a/more/inner/added.txt", "a/replaced.txt", "a/stays.txt", "b/deep/x/other.txt"]);
        assert_eq!(t["a/replaced.txt"].as_deref(), Some(&b"new"[..]));
        assert!(!t.keys().any(|k| k.contains(WORK)));
        assert_eq!(*flag.borrow(), "after");
    }

    /// Every single operation fails once: by itself, and as the last thing the
    /// program ever did. Either way all of it is there afterwards, or none.
    #[test]
    fn a_failure_at_any_step_leaves_all_or_nothing() {
        for how in [How::Once, How::FromThenOn] {
            let (mut n, mut taken_back, mut tidied) = (0, 0, 0);
            loop {
                let d = tempfile::tempdir().unwrap();
                let roots = start(d.path());
                let before = tree(d.path());
                let flag = RefCell::new("before");
                let disk = Faulty::new(n, how);
                let result = run(&disk, &roots, &flag);
                let t = Txn { disk: &RealDisk, roots: roots.clone(), work: WORK };
                let found = t
                    .recover(&mut |_| {
                        *flag.borrow_mut() = "before";
                        Ok(())
                    })
                    .unwrap();
                taken_back += usize::from(found == Recovered::TakenBack);
                tidied += usize::from(found == Recovered::TidiedUp);
                let now = tree(d.path());
                assert!(!now.keys().any(|k| k.contains(WORK)), "{how:?} {n}: {:?}", now.keys());
                if result.is_ok() {
                    assert_eq!(now["a/replaced.txt"].as_deref(), Some(&b"new"[..]), "{how:?} {n}");
                    assert!(now.contains_key("b/deep/x/other.txt") && !now.contains_key("a/sub/removed.txt"));
                    assert_eq!(*flag.borrow(), "after");
                } else {
                    assert_eq!(now, before, "{how:?} {n}: {result:?}");
                    assert_eq!(*flag.borrow(), "before", "{how:?} {n}");
                }
                assert_eq!(t.recover(&mut nothing), Ok(Recovered::Nothing), "a second repair finds nothing");
                if !disk.failed.get() {
                    break;
                }
                n += 1;
            }
            assert!(n > 25, "only {n} operations were tried");
            if how == How::FromThenOn {
                assert!(taken_back > 10 && tidied > 0, "{taken_back} {tidied}");
            }
        }
    }

    /// The repair is cut short too, at any step, and then done.
    #[test]
    fn a_repair_may_be_cut_short_as_well() {
        for n in [12, 16, 18, 20, 22] {
            for m in 0..40 {
                let d = tempfile::tempdir().unwrap();
                let roots = start(d.path());
                let before = tree(d.path());
                let flag = RefCell::new("before");
                if run(&Faulty::new(n, How::FromThenOn), &roots, &flag).is_ok() {
                    continue;
                }
                let bad = Faulty::new(m, How::FromThenOn);
                let _ = Txn { disk: &bad, roots: roots.clone(), work: WORK }.recover(&mut nothing);
                Txn { disk: &RealDisk, roots: roots.clone(), work: WORK }.recover(&mut nothing).unwrap();
                assert_eq!(tree(d.path()), before, "cut at {n}, the repair at {m}");
            }
        }
    }

    #[test]
    fn what_was_changed_meanwhile_is_not_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let roots = start(d.path());
        fs::write(roots[0].join("replaced.txt"), "somebody else's").unwrap();
        let before = tree(d.path());
        let e = run(&RealDisk, &roots, &RefCell::new("before")).unwrap_err();
        assert!(e.contains("meanwhile"), "{e}");
        assert_eq!(tree(d.path()), before);
    }

    #[test]
    fn a_file_written_between_the_cut_and_the_repair_is_kept_aside() {
        let d = tempfile::tempdir().unwrap();
        let roots = start(d.path());
        // Cut once the first file is replaced.
        let n = (0..60)
            .find(|n| {
                let d = tempfile::tempdir().unwrap();
                let roots = start(d.path());
                let _ = run(&Faulty::new(*n, How::FromThenOn), &roots, &RefCell::new("before"));
                fs::read(roots[0].join("replaced.txt")).is_ok_and(|b| b == b"new")
            })
            .unwrap();
        let _ = run(&Faulty::new(n, How::FromThenOn), &roots, &RefCell::new("before"));
        fs::write(roots[0].join("replaced.txt"), "written since").unwrap();
        Txn { disk: &RealDisk, roots: roots.clone(), work: WORK }.recover(&mut nothing).unwrap();
        assert_eq!(fs::read(roots[0].join("replaced.txt")).unwrap(), b"old");
        assert_eq!(fs::read(roots[0].join("replaced.txt.found-during-repair")).unwrap(), b"written since");
    }

    #[test]
    fn paths_stay_inside() {
        for good in ["a", "a/b.txt", "Start Menu/MapMaster Studio.lnk", ".manager/kept"] {
            assert!(is_inside(good), "{good}");
        }
        for bad in ["", "/a", "a//b", "..", "a/../b", "a/.", "C:/x", "a\\b", "a:b", "a/b ", "nul?"] {
            assert!(!is_inside(bad), "{bad}");
        }
    }
}

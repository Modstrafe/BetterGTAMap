//! The documents of one mod folder: loading, saving, deleting and undo.

use crate::checks::Picture;
use crate::model::{
    delete_doc_file, file_stem_for_id, free_path, json_files, write_atomic, Premises, Vehicle,
};
use std::path::{Path, PathBuf};

const UNDO_LIMIT: usize = 200;

/// One open document with whole-document undo snapshots.
#[derive(Clone, Debug)]
pub struct Doc<T> {
    /// The file, once it has been saved or loaded.
    pub path: Option<PathBuf>,
    pub data: T,
    /// What is on disk (`None`: never saved).
    pub saved: Option<T>,
    /// The last state that went into the undo history.
    committed: T,
    undo: Vec<T>,
    redo: Vec<T>,
}

impl<T: Clone + PartialEq> Doc<T> {
    pub fn new_unsaved(data: T) -> Self {
        Doc { path: None, committed: data.clone(), data, saved: None, undo: Vec::new(), redo: Vec::new() }
    }

    pub fn loaded(path: PathBuf, data: T) -> Self {
        Doc {
            path: Some(path),
            committed: data.clone(),
            saved: Some(data.clone()),
            data,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.saved.as_ref() != Some(&self.data)
    }

    /// Records the current state as one undo step if it changed.
    pub fn commit(&mut self) {
        if self.data != self.committed {
            let prev = std::mem::replace(&mut self.committed, self.data.clone());
            self.undo.push(prev);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.data != self.committed
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        self.commit();
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.data, prev.clone()));
                self.committed = prev;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.data, next.clone()));
                self.committed = next;
                true
            }
            None => false,
        }
    }

    pub fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "(not saved yet)".into())
    }
}

/// A file that could not be read; it is listed but never written.
#[derive(Clone, Debug)]
pub struct Broken {
    pub path: PathBuf,
    pub error: String,
}

#[derive(Debug, Default)]
pub struct Store {
    pub folder: PathBuf,
    pub premises: Vec<Doc<Premises>>,
    pub vehicles: Vec<Doc<Vehicle>>,
    pub broken: Vec<Broken>,
}

pub fn premises_dir(folder: &Path) -> PathBuf {
    folder.join("premises")
}

pub fn vehicles_dir(folder: &Path) -> PathBuf {
    folder.join("vehicles")
}

/// Reads a picture's size from its header only.
pub fn picture_state(dir: &Path, name: &str) -> Option<Picture> {
    if name.trim().is_empty() {
        return None;
    }
    let path = dir.join(name);
    if !path.is_file() {
        return Some(Picture::Missing);
    }
    match image::image_dimensions(&path) {
        Ok((w, h)) => Some(Picture::Size(w, h)),
        Err(_) => Some(Picture::Unreadable),
    }
}

impl Store {
    pub fn load(folder: &Path) -> Store {
        let mut s = Store { folder: folder.to_path_buf(), ..Default::default() };
        for path in json_files(&premises_dir(folder)) {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| Premises::from_str(t.trim_start_matches('\u{feff}')))
            {
                Ok(p) => s.premises.push(Doc::loaded(path, p)),
                Err(error) => s.broken.push(Broken { path, error }),
            }
        }
        for path in json_files(&vehicles_dir(folder)) {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| Vehicle::from_str(t.trim_start_matches('\u{feff}')))
            {
                Ok(v) => s.vehicles.push(Doc::loaded(path, v)),
                Err(error) => s.broken.push(Broken { path, error }),
            }
        }
        s
    }

    pub fn premises_dir(&self) -> PathBuf {
        premises_dir(&self.folder)
    }

    pub fn vehicles_dir(&self) -> PathBuf {
        vehicles_dir(&self.folder)
    }

    pub fn dirty_count(&self) -> usize {
        self.premises.iter().filter(|d| d.is_dirty()).count()
            + self.vehicles.iter().filter(|d| d.is_dirty()).count()
    }

    /// Ids of all premises except the one at `skip`.
    pub fn other_premises_ids(&self, skip: usize) -> Vec<&str> {
        self.premises
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != skip)
            .map(|(_, d)| d.data.id.as_str())
            .collect()
    }

    pub fn other_vehicle_ids(&self, skip: usize) -> Vec<&str> {
        self.vehicles
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != skip)
            .map(|(_, d)| d.data.id.as_str())
            .collect()
    }

    pub fn save_premises(&mut self, i: usize) -> Result<PathBuf, String> {
        let dir = self.premises_dir();
        let doc = &mut self.premises[i];
        doc.commit();
        let path = match &doc.path {
            Some(p) => p.clone(),
            None => free_path(&dir, &file_stem_for_id(&doc.data.id), "json"),
        };
        write_atomic(&path, &doc.data.to_pretty())
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        doc.path = Some(path.clone());
        doc.saved = Some(doc.data.clone());
        Ok(path)
    }

    pub fn save_vehicle(&mut self, i: usize) -> Result<PathBuf, String> {
        let dir = self.vehicles_dir();
        let doc = &mut self.vehicles[i];
        doc.commit();
        let path = match &doc.path {
            Some(p) => p.clone(),
            None => free_path(&dir, &file_stem_for_id(&doc.data.id), "json"),
        };
        write_atomic(&path, &doc.data.to_pretty())
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        doc.path = Some(path.clone());
        doc.saved = Some(doc.data.clone());
        Ok(path)
    }

    /// Saves every changed document; returns the errors.
    pub fn save_all(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        for i in 0..self.premises.len() {
            if self.premises[i].is_dirty() {
                if let Err(e) = self.save_premises(i) {
                    errors.push(e);
                }
            }
        }
        for i in 0..self.vehicles.len() {
            if self.vehicles[i].is_dirty() {
                if let Err(e) = self.save_vehicle(i) {
                    errors.push(e);
                }
            }
        }
        errors
    }

    /// Removes a premises and deletes its file (only inside `premises`).
    pub fn delete_premises(&mut self, i: usize) -> Result<(), String> {
        if let Some(path) = self.premises[i].path.clone() {
            if path.exists() {
                delete_doc_file(&path, &self.premises_dir())?;
            }
        }
        self.premises.remove(i);
        Ok(())
    }

    pub fn delete_vehicle(&mut self, i: usize) -> Result<(), String> {
        if let Some(path) = self.vehicles[i].path.clone() {
            if path.exists() {
                delete_doc_file(&path, &self.vehicles_dir())?;
            }
        }
        self.vehicles.remove(i);
        Ok(())
    }
}

/// Copies a picture into `dir` (beside the json files) and returns its file
/// name there. A file already in `dir` is used as it is; a different file
/// with the same name is never overwritten.
pub fn import_picture(src: &Path, dir: &Path) -> Result<String, String> {
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !["png", "jpg", "jpeg"].contains(&ext.as_str()) {
        return Err("the picture must be a .png or .jpg file".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if let (Some(parent), Ok(d)) = (src.parent().and_then(|p| p.canonicalize().ok()), dir.canonicalize()) {
        if parent == d {
            return Ok(src.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "picture".into());
    let mut target = dir.join(format!("{stem}.{ext}"));
    if target.exists() {
        let same = std::fs::read(&target).ok() == std::fs::read(src).ok();
        if !same {
            target = free_path(dir, &stem, &ext);
        }
    }
    if !target.exists() {
        std::fs::copy(src, &target).map_err(|e| format!("could not copy the picture: {e}"))?;
    }
    Ok(target.file_name().unwrap().to_string_lossy().into_owned())
}

/// Save a picture taken here as `<name>.png` in `dir`, beside what is there.
/// Returns the file name.
pub fn save_picture(img: &image::RgbaImage, dir: &Path, name: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
    let stem = if stem.trim_matches('.').is_empty() { "picture" } else { stem.as_str() };
    let mut target = dir.join(format!("{stem}.png"));
    if target.exists() {
        target = free_path(dir, stem, "png");
    }
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    rgb.save(&target).map_err(|e| format!("could not save the picture: {e}"))?;
    Ok(target.file_name().unwrap().to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vodkaedit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn undo_redo_snapshots() {
        let mut d = Doc::new_unsaved(1);
        d.data = 2;
        d.commit();
        d.data = 3;
        d.commit();
        d.commit(); // no change: no new step
        assert!(d.undo());
        assert_eq!(d.data, 2);
        assert!(d.undo());
        assert_eq!(d.data, 1);
        assert!(!d.undo());
        assert!(d.redo());
        assert_eq!(d.data, 2);
        d.data = 9; // a new change drops the redo history
        d.commit();
        assert!(!d.redo());
        // Undo also takes back a change that was not committed yet.
        d.data = 10;
        assert!(d.undo());
        assert_eq!(d.data, 9);
    }

    #[test]
    fn load_save_folder() {
        let dir = temp("store");
        let pd = premises_dir(&dir);
        std::fs::create_dir_all(&pd).unwrap();
        std::fs::write(pd.join("a.json"), "\u{feff}{\"id\":\"prop.a\",\"name\":\"A\",\"x\":1}").unwrap();
        std::fs::write(pd.join("broken.json"), "{ not json").unwrap();
        let mut s = Store::load(&dir);
        assert_eq!(s.premises.len(), 1);
        assert_eq!(s.broken.len(), 1);
        assert_eq!(s.dirty_count(), 0);

        s.premises[0].data.price = 100;
        assert_eq!(s.dirty_count(), 1);
        s.premises.push(Doc::new_unsaved(Premises { id: "prop.new_place".into(), ..Default::default() }));
        assert!(s.save_all().is_empty());
        assert_eq!(s.dirty_count(), 0);
        assert!(pd.join("new_place.json").exists());
        let text = std::fs::read_to_string(pd.join("a.json")).unwrap();
        assert!(text.contains("\"price\": 100") && text.contains("\"x\": 1"));
        // The broken file is left alone.
        assert_eq!(std::fs::read_to_string(pd.join("broken.json")).unwrap(), "{ not json");

        s.delete_premises(1).unwrap();
        assert!(!pd.join("new_place.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn picture_copy_and_size() {
        let dir = temp("pic");
        let src_dir = dir.join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("shot.png");
        image::RgbImage::new(4, 3).save(&src).unwrap();
        let pd = dir.join("premises");
        assert_eq!(import_picture(&src, &pd).unwrap(), "shot.png");
        assert_eq!(picture_state(&pd, "shot.png"), Some(Picture::Size(4, 3)));
        // Same name, different content: a new name, nothing overwritten.
        image::RgbImage::new(2, 2).save(&src).unwrap();
        assert_eq!(import_picture(&src, &pd).unwrap(), "shot-2.png");
        assert_eq!(picture_state(&pd, "shot.png"), Some(Picture::Size(4, 3)));
        assert_eq!(picture_state(&pd, "nope.png"), Some(Picture::Missing));
        assert_eq!(picture_state(&pd, ""), None);
        assert!(import_picture(&src_dir.join("x.gif"), &pd).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

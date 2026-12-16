//! Colours the user gives to surfaces of the world. Where the colour of a
//! surface is not known it is shown white; here one says what it should be.
//! It is for looking only: nothing of it is exported.

use eframe::egui::Color32;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use vodka_view3d::scene::{MeshId, TextureData};
use vodka_view3d::{MeshData, MeshInstance};

/// In the editor's settings folder: the world is the same in every project.
const FILE: &str = "surface-colours.json";

/// What a colour is given to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Of {
    /// One part of one model, wherever it stands.
    Part(u64),
    /// Everything that bears one texture.
    Texture(u64),
}

/// What a part and its texture are known by, the same at every load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keys {
    pub part: Of,
    pub texture: Option<Of>,
}

/// FNV-1a over as much of it as tells one from another.
struct Sum(u64);

impl Sum {
    fn new() -> Sum {
        Sum(0xcbf2_9ce4_8422_2325)
    }
    fn add(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
        }
    }
    /// At most about `most` of `all`, evenly from beginning to end.
    fn some<T>(&mut self, all: &[T], most: usize, bytes: impl Fn(&T) -> Vec<u8>) {
        self.add(&(all.len() as u64).to_le_bytes());
        let step = all.len().div_ceil(most).max(1);
        all.iter().step_by(step).chain(all.last()).for_each(|x| self.add(&bytes(x)));
    }
}

fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn of_part(m: &MeshData) -> Of {
    let mut s = Sum::new();
    s.some(&m.positions, 256, |p| floats(p));
    s.some(&m.uvs, 64, |p| floats(p));
    s.some(&m.indices, 64, |i| i.to_le_bytes().to_vec());
    Of::Part(s.0)
}

fn of_texture(t: &TextureData) -> Of {
    let mut s = Sum::new();
    s.add(&t.width.to_le_bytes());
    s.add(&t.height.to_le_bytes());
    s.some(&t.data, 4096, |b| vec![*b]);
    Of::Texture(s.0)
}

#[derive(Default)]
pub struct Colours {
    file: Option<PathBuf>,
    of: BTreeMap<Of, [u8; 3]>,
    /// Why the file could not be read: then it is not written over.
    pub unreadable: Option<String>,
    /// The keys of meshes looked at. An id is never used again for another mesh.
    known: HashMap<MeshId, Keys>,
}

impl Colours {
    pub fn load() -> Colours {
        let file = crate::settings::app_dir().map(|d| d.join(FILE));
        let mut c = Colours { file, ..Default::default() };
        match c.file.as_ref().map(std::fs::read_to_string) {
            Some(Ok(text)) => match parse(&text) {
                Ok(of) => c.of = of,
                Err(e) => c.unreadable = Some(format!("{FILE}: {e}")),
            },
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => c.unreadable = Some(format!("{FILE}: {e}")),
            _ => {}
        }
        c
    }

    fn save(&self) -> Result<(), String> {
        if let Some(why) = &self.unreadable {
            return Err(format!("not kept, {why}"));
        }
        let path = self.file.as_ref().ok_or("there is no settings folder on this system")?;
        let list = |part: bool| -> Map<String, Value> {
            let one = |(of, [r, g, b]): (&Of, &[u8; 3])| match of {
                Of::Part(k) if part => Some((format!("{k:016x}"), json!(format!("#{r:02x}{g:02x}{b:02x}")))),
                Of::Texture(k) if !part => Some((format!("{k:016x}"), json!(format!("#{r:02x}{g:02x}{b:02x}")))),
                _ => None,
            };
            self.of.iter().filter_map(one).collect()
        };
        let doc = json!({"format": 1, "parts": list(true), "textures": list(false)});
        crate::model::write_atomic(path, &crate::model::pretty(&doc)).map_err(|e| format!("{FILE}: {e}"))
    }

    pub fn len(&self) -> usize {
        self.of.len()
    }

    pub fn get(&self, of: Of) -> Option<[u8; 3]> {
        self.of.get(&of).copied()
    }

    /// Gives a colour, or takes it back. It holds even when it cannot be kept.
    pub fn set(&mut self, of: Of, color: Option<[u8; 3]>) -> Result<(), String> {
        match color {
            Some(c) => self.of.insert(of, c),
            None => self.of.remove(&of),
        };
        self.save()
    }

    pub fn clear(&mut self) -> Result<(), String> {
        self.of.clear();
        self.save()
    }

    pub fn keys(&mut self, m: &MeshInstance) -> Keys {
        *self.known.entry(m.id).or_insert_with(|| Keys { part: of_part(&m.data), texture: m.texture.as_deref().map(of_texture) })
    }

    /// Colours what has been given one. A part's own goes before its texture's.
    pub fn paint<'a>(&mut self, meshes: impl IntoIterator<Item = &'a mut MeshInstance>) {
        if self.of.is_empty() {
            return;
        }
        for m in meshes {
            let keys = self.keys(m);
            if let Some([r, g, b]) = self.get(keys.part).or_else(|| self.get(keys.texture?)) {
                m.color = Color32::from_rgba_unmultiplied(r, g, b, m.color.a());
            }
        }
    }
}

fn parse(text: &str) -> Result<BTreeMap<Of, [u8; 3]>, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if doc["format"] != 1 {
        return Err("written by another version of the Studio".into());
    }
    let mut of = BTreeMap::new();
    for (name, make) in [("parts", Of::Part as fn(u64) -> Of), ("textures", Of::Texture)] {
        for (key, color) in doc[name].as_object().into_iter().flatten() {
            let key = u64::from_str_radix(key, 16).map_err(|_| format!("\"{key}\" is not a surface"))?;
            let c = color.as_str().and_then(|c| c.strip_prefix('#')).filter(|c| c.len() == 6).and_then(|c| u32::from_str_radix(c, 16).ok());
            let [_, r, g, b] = c.ok_or_else(|| format!("{color} is not a colour"))?.to_be_bytes();
            of.insert(make(key), [r, g, b]);
        }
    }
    Ok(of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn mesh(id: u64, size: f32, texture: Option<u8>) -> MeshInstance {
        let data = MeshData {
            positions: vec![[0.0; 3], [size, 0.0, 0.0], [0.0, size, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let texture = texture.map(|v| Arc::new(TextureData::rgba8(1, 1, vec![v; 4])));
        MeshInstance {
            material: Default::default(),
            id,
            version: 1,
            data: Arc::new(data),
            offset: [0.0; 3],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: Color32::from_rgba_unmultiplied(255, 255, 255, 90),
            texture,
        }
    }

    #[test]
    fn a_part_is_known_again_and_its_colour_goes_before_the_textures() {
        let dir = tempfile::tempdir().unwrap();
        let file = Some(dir.path().join(FILE));
        let mut c = Colours { file: file.clone(), ..Default::default() };
        let (a, b) = (c.keys(&mesh(1, 1.0, Some(9))), c.keys(&mesh(2, 2.0, Some(9))));
        assert!(a.part != b.part && a.texture == b.texture && c.keys(&mesh(3, 1.0, None)).texture.is_none());
        c.set(a.texture.unwrap(), Some([1, 2, 3])).unwrap();
        c.set(a.part, Some([200, 0, 7])).unwrap();

        // Another run, where the same meshes have other ids.
        let of = parse(&std::fs::read_to_string(dir.path().join(FILE)).unwrap()).unwrap();
        let mut c = Colours { file, of, ..Default::default() };
        let mut all = [mesh(11, 1.0, Some(9)), mesh(12, 2.0, Some(9)), mesh(13, 2.0, Some(8))];
        c.paint(&mut all);
        let seen = all.each_ref().map(|m| m.color);
        let with = |r, g, b| Color32::from_rgba_unmultiplied(r, g, b, 90);
        assert_eq!(seen, [with(200, 0, 7), with(1, 2, 3), with(255, 255, 255)], "the third keeps its own, and glass stays glass");
        c.clear().unwrap();
        assert_eq!(parse(&std::fs::read_to_string(dir.path().join(FILE)).unwrap()).unwrap().len(), 0);
    }

    #[test]
    fn a_file_that_is_not_understood_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for text in ["{", r#"{"format":2}"#, r##"{"format":1,"parts":{"x":"#000000"}}"##, r#"{"format":1,"parts":{"1":"red"}}"#] {
            assert!(parse(text).is_err(), "{text}");
        }
        std::fs::write(&path, "{").unwrap();
        let mut c = Colours { file: Some(path.clone()), unreadable: Some("broken".into()), ..Default::default() };
        assert!(c.set(Of::Part(1), Some([0; 3])).is_err());
        assert_eq!((std::fs::read_to_string(&path).unwrap().as_str(), c.len()), ("{", 1));
    }
}

//! The models a project brought in itself, in its folder `models`: the scene as
//! `<name>.mmscene`, and beside it `<name>.json`, which says where it is from and
//! under what licence. The game does not have them; they are for looking at,
//! measuring and furnishing in the editor.

use crate::gltf_in::{self, Imported, Options};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const DIR: &str = "models";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    /// What it is asked for by.
    pub name: String,
    pub title: String,
    pub author: String,
    pub license: String,
    /// The page or file it came from.
    pub source: String,
    pub size: [f32; 3],
    pub triangles: usize,
    pub vehicle: bool,
}

impl Own {
    /// What to call it where people read.
    pub fn label(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.name
        } else {
            &self.title
        }
    }

    /// Who made it and what one may do with it.
    pub fn credit(&self) -> String {
        let or = |t: &str, none: &str| if t.trim().is_empty() { none.to_owned() } else { t.trim().to_owned() };
        format!("{}, {}", or(&self.author, "maker not named"), or(&self.license, "no licence named"))
    }

    pub fn parse(name: &str, v: &Value) -> Own {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        Own {
            name: name.to_owned(),
            title: text("title"),
            author: text("author"),
            license: text("license"),
            source: text("source"),
            size: [0, 1, 2].map(|k| v.get("size").and_then(|s| s.get(k)?.as_f64()).unwrap_or(0.0) as f32),
            triangles: v.get("triangles").and_then(Value::as_u64).unwrap_or(0) as usize,
            vehicle: v.get("vehicle").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    /// What a file says of itself, to be kept under `name`.
    pub fn told(name: String, file: &Path, a: &gltf_in::About) -> Own {
        let source = if a.source.is_empty() { file.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { a.source.clone() };
        Own { name, title: a.title.clone(), author: a.author.clone(), license: a.license.clone(), source, ..Default::default() }
    }

    pub fn to_json(&self) -> Value {
        let size = self.size.map(|v| (f64::from(v) * 1000.0).round() / 1000.0);
        json!({
            "title": self.title, "author": self.author, "license": self.license, "source": self.source,
            "size": size, "triangles": self.triangles, "vehicle": self.vehicle,
        })
    }
}

/// What is in the folder `models` of a project.
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    dir: Option<PathBuf>,
    pub all: Vec<Own>,
}

/// 1 to 64 small letters, digits and `_`, and nothing Windows keeps for itself.
pub fn name_is_valid(name: &str) -> bool {
    let device = matches!(name, "con" | "prn" | "aux" | "nul") || name.len() == 4 && (name.starts_with("com") || name.starts_with("lpt"));
    !device && (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A name for a file somebody chose.
pub fn name_for(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let mut name = String::new();
    for c in stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }) {
        if c != '_' || !name.is_empty() && !name.ends_with('_') {
            name.push(c);
        }
    }
    name.truncate(60);
    let name = name.trim_end_matches('_');
    if name_is_valid(name) {
        name.to_owned()
    } else {
        format!("model_{name}").trim_end_matches('_').to_owned()
    }
}

impl Shelf {
    /// What is there. A scene without its `.json` is there as well.
    pub fn load(project: &Path) -> Shelf {
        let dir = project.join(DIR);
        let mut all = Vec::new();
        for file in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            if file.extension().is_some_and(|e| e == "mmscene") && name_is_valid(name) {
                let about = std::fs::read(file.with_extension("json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                all.push(Own::parse(name, &about));
            }
        }
        all.sort_by(|a, b| a.name.cmp(&b.name));
        Shelf { dir: Some(dir), all }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn find(&self, name: &str) -> Option<&Own> {
        self.all.iter().find(|o| o.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Writes an imported model under `own.name`; one of that name is replaced.
    pub fn keep(&mut self, mut own: Own, model: &Imported) -> Result<(), String> {
        let dir = self.dir.clone().ok_or("no project is open")?;
        if !name_is_valid(&own.name) {
            return Err("a name has 1 to 64 small letters, digits and '_'".into());
        }
        (own.size, own.triangles) = (model.about.size, model.about.triangles);
        let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let about = serde_json::to_vec_pretty(&own.to_json()).map_err(|e| e.to_string())?;
        for (ending, bytes) in [("json", about), ("mmscene", model.scene.to_bytes())] {
            let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(failed)?;
            std::io::Write::write_all(&mut file, &bytes).map_err(failed)?;
            file.persist(dir.join(format!("{}.{ending}", own.name))).map_err(|e| failed(e.error))?;
        }
        self.all.retain(|o| o.name != own.name);
        let at = self.all.partition_point(|o| o.name < own.name);
        self.all.insert(at, own);
        Ok(())
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        let (Some(dir), Some(k)) = (&self.dir, self.all.iter().position(|o| o.name == name)) else { return Err(format!("there is no model {name}")) };
        let file = dir.join(format!("{name}.mmscene"));
        std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let _ = std::fs::remove_file(file.with_extension("json"));
        self.all.remove(k);
        Ok(())
    }
}

/// `--import-model <project folder> <file.glb> [name] [--vehicle] [--scale n] [--turn degrees]`
pub fn command(args: &[String]) -> Result<Vec<String>, String> {
    let mut o = Options::default();
    let mut plain = Vec::new();
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        let mut number = || rest.next().and_then(|v| v.parse::<f32>().ok()).ok_or_else(|| format!("{a} needs a number"));
        match a.as_str() {
            "--vehicle" => o.vehicle = true,
            "--scale" => o.scale = number()?,
            "--turn" => o.turn = number()?,
            _ => plain.push(a.as_str()),
        }
    }
    let (folder, file, name) = match plain[..] {
        [folder, file] => (folder, file, name_for(Path::new(file))),
        [folder, file, name] => (folder, file, name.to_owned()),
        _ => return Err("say the project's folder and the .glb or .gltf file".into()),
    };
    if !Path::new(folder).is_dir() {
        return Err(format!("{folder} is not a folder"));
    }
    let model = gltf_in::read(Path::new(file), &o)?;
    let a = &model.about;
    let own = Own { vehicle: o.vehicle, ..Own::told(name, Path::new(file), a) };
    let mut out = vec![
        format!("{}: {:.2} x {:.2} x {:.2} m, {} triangles, {} textures", own.name, a.size[0], a.size[1], a.size[2], a.triangles, a.textures),
        format!("by {}", own.credit()),
    ];
    if o.vehicle {
        out.extend(a.materials.iter().map(|(m, r)| format!("material {m}: {r:?}")));
    }
    out.extend(a.notes.iter().cloned());
    let mut shelf = Shelf::load(Path::new(folder));
    shelf.keep(own, &model)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_of_file_names() {
        let of = |s: &str| name_for(Path::new(s));
        assert_eq!(of("C:/x/Old Sofa (2).glb"), "old_sofa_2");
        assert_eq!(of("Žltá lampa.gltf"), "lt_lampa");
        assert_eq!((of("CON.glb"), of("!!.glb")), ("model_con".into(), "model".into()));
        assert!(of(&"a".repeat(200)).len() <= 64);
        assert!(!name_is_valid("../x") && !name_is_valid("nul") && !name_is_valid("") && !name_is_valid("Sofa"));
    }

    #[test]
    fn a_model_is_kept_found_replaced_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let mut shelf = Shelf::load(dir.path());
        let model = gltf_in::from_bytes(&crate::gltf_in::tests::triangle(), None, &Options::default()).unwrap();
        let own = |name: &str, title: &str| Own { name: name.into(), title: title.into(), license: "CC0".into(), ..Default::default() };
        shelf.keep(own("sofa", "Sofa"), &model).unwrap();
        shelf.keep(own("bed", ""), &model).unwrap();
        shelf.keep(own("sofa", "Better sofa"), &model).unwrap();
        assert!(shelf.keep(own("../sofa", ""), &model).is_err());
        let again = Shelf::load(dir.path());
        assert_eq!(again.all, shelf.all);
        assert_eq!(again.all.iter().map(Own::label).collect::<Vec<_>>(), ["bed", "Better sofa"]);
        assert_eq!(again.find("SOFA").unwrap().credit(), "maker not named, CC0");
        shelf.delete("bed").unwrap();
        assert!(shelf.delete("bed").is_err() && Shelf::load(dir.path()).all.len() == 1);
        // Nothing but the model and what is said of it is left.
        assert_eq!(std::fs::read_dir(dir.path().join(DIR)).unwrap().count(), 2);
    }
}

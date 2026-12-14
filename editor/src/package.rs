//! Packages: what a creator hands to a player.
//!
//! Written here as schema 2 ([`v2`]): a ZIP the mod reads itself, with a
//! manifest, one or more properties, their pictures and door plans. The first
//! format (schema 1: one JSON text holding one property) is still read, so a
//! package made by an earlier editor opens; it is no longer written.
#[cfg(test)]
mod tests;
#[cfg(test)]
mod v2_tests;
pub mod v2;
use crate::{
    checks::{self, Picture, Severity},
    library::Library,
    model::Premises,
    store::{Doc, Store},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const MAX_PACKAGE: u64 = 8 * 1024 * 1024;
const MAX_IMAGE: u64 = 5 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    manifest: Value,
    property: Value,
    cover_png: String,
    sha256: String,
}

fn manifest(p: &Premises, creator: &str) -> Value {
    let mut required = vec!["premises.v1"];
    if p.for_sale {
        required.push("estate.listing")
    }
    if !p.props.is_empty() {
        required.push("world.props")
    }
    json!({"schema":1,"version":"1.0.0","id":p.id,"creator":creator,
        "runtime":"VodkaShop 0.1.0","supported_game_versions":[],
        "required":required,"dependencies":[],"conflicts":[p.id]})
}

fn digest(pkg: &Package) -> String {
    let bytes = serde_json::to_vec(&(&pkg.manifest, &pkg.property, &pkg.cover_png)).unwrap();
    format!("{:x}", Sha256::digest(bytes))
}

fn read(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > max {
        return Err(format!("{} exceeds {} MiB", path.display(), max >> 20));
    }
    Ok(bytes)
}

// Decode and re-encode so neither source paths nor photo metadata travel.
fn png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::Png)
    ) {
        return Err("Use a PNG or JPEG cover".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| format!("Cover: {e}"))?;
    let mut out = Cursor::new(Vec::new());
    image
        .resize_to_fill(512, 512, image::imageops::FilterType::Lanczos3)
        .to_rgba8()
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn validate(p: &Premises) -> Result<(), String> {
    if p.format != 1
        || !p.doors.is_empty()
        || !p.extra.is_empty()
        || p.props.iter().any(|x| !x.extra.is_empty())
    {
        return Err(
            "Only format 1 properties without door plans or extension fields can be packaged"
                .into(),
        );
    }
    if p.id.len() > 96
        || p.props.len() > 128
        || !p.id.chars().any(|c| c.is_ascii_alphanumeric())
        || p.position
            .iter()
            .chain([&p.heading])
            .any(|x| !x.is_finite() || x.abs() > 100_000.0)
    {
        return Err("Check property ID, position, heading and prop count (maximum 128)".into());
    }
    let lib = Library::load(None).0;
    for prop in &p.props {
        if !lib.find(&prop.model).is_some_and(|x| x.tried)
            || prop
                .offset
                .iter()
                .chain([&prop.heading])
                .any(|x| !x.is_finite() || x.abs() > 10000.0)
        {
            return Err(format!("Unsupported prop or transform: {}", prop.model));
        }
    }
    if let Some(issue) = checks::check_premises(p, &[], &lib, Some(Picture::Size(512, 512)))
        .into_iter()
        .find(|i| i.severity == Severity::Error)
    {
        return Err(issue.text);
    }
    Ok(())
}

fn stage(path: &Path, bytes: &[u8]) -> Result<NamedTempFile, String> {
    let parent = path
        .parent()
        .filter(|x| !x.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut t = NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    t.write_all(bytes)
        .and_then(|_| t.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    Ok(t)
}

/// Writes the properties `indices` as one package of schema 2.
pub fn export(
    store: &Store,
    indices: &[usize],
    path: &Path,
    meta: &v2::Meta,
    lib: &Library,
    caps: &crate::capability::Table,
) -> Result<v2::Summary, String> {
    v2::export(store, indices, path, meta, lib, caps)
}

/// Unpacks a package of either schema into the project, for editing.
/// Returns the indices of the new documents.
pub fn import(store: &mut Store, path: &Path) -> Result<Vec<usize>, String> {
    let bytes = read(path, v2::MAX_FILE)?;
    if v2::looks_like_v2(&bytes) {
        v2::import(store, &bytes)
    } else if bytes.len() as u64 > MAX_PACKAGE {
        Err("Package exceeds 8 MiB".into())
    } else {
        import_v1(store, &bytes).map(|i| vec![i])
    }
}

/// The writer of schema 1: kept for the tests of its reader.
#[cfg(test)]
fn export_v1(store: &Store, index: usize, path: &Path, creator: &str) -> Result<(), String> {
    if path.extension().and_then(|x| x.to_str()) != Some("vodka") {
        return Err("Choose a new .vodka file".into());
    }
    let mut p = store
        .premises
        .get(index)
        .ok_or("Select a property")?
        .data
        .clone();
    validate(&p)?;
    if store
        .other_premises_ids(index)
        .iter()
        .any(|id| id.eq_ignore_ascii_case(&p.id))
    {
        return Err("Duplicate property ID".into());
    }
    let creator = creator.trim();
    if creator.is_empty() || creator.len() > 100 {
        return Err("Enter a creator name (1–100 bytes)".into());
    }
    let mut cover_png = String::new();
    if !p.picture.is_empty() {
        if p.picture.contains(['/', '\\', ':']) || p.picture.ends_with(['.', ' ']) {
            return Err("Choose a local cover beside the property file".into());
        }
        let src = store.premises_dir().join(&p.picture);
        if !src.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err("Cover must be a regular local file".into());
        }
        cover_png = STANDARD.encode(png(&read(&src, MAX_IMAGE)?)?);
        p.picture = "cover.png".into();
    }
    p.notes.clear();
    let mut pkg = Package {
        manifest: manifest(&p, creator),
        property: p.to_json(),
        cover_png,
        sha256: String::new(),
    };
    pkg.sha256 = digest(&pkg);
    let bytes = serde_json::to_vec_pretty(&pkg).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_PACKAGE {
        return Err("Package exceeds 8 MiB".into());
    }
    verify(&bytes)?;
    stage(path, &bytes)?
        .persist_noclobber(path)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn verify(bytes: &[u8]) -> Result<(Premises, Option<Vec<u8>>), String> {
    let pkg: Package =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid package: {e}"))?;
    if digest(&pkg) != pkg.sha256 {
        return Err("Package integrity check failed".into());
    }
    let p = Premises::from_json(pkg.property.clone())?;
    validate(&p)?;
    let creator = pkg.manifest["creator"].as_str().unwrap_or("");
    if creator.trim().is_empty()
        || creator.len() > 100
        || pkg.manifest != manifest(&p, creator)
        || p.to_json() != pkg.property
        || !p.notes.is_empty()
    {
        return Err("Incompatible manifest or property schema".into());
    }
    let cover = match (p.picture.as_str(), pkg.cover_png.is_empty()) {
        ("", true) => None,
        ("cover.png", false) => Some(png(&STANDARD
            .decode(pkg.cover_png)
            .map_err(|e| e.to_string())?)?),
        _ => return Err("Invalid cover reference".into()),
    };
    Ok((p, cover))
}

fn check_catalog(folder: &Path, id: &str) -> Result<(), String> {
    let path = folder.join("catalog.json");
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let bytes = read(&path, MAX_PACKAGE)?;
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    // The distributed catalog uses whole-line comments. Fail closed on other dialects.
    let json = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|s| !s.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let catalog: Value =
        serde_json::from_str(&json).map_err(|e| format!("Cannot check catalog.json: {e}"))?;
    fn contains(value: &Value, id: &str) -> bool {
        match value {
            Value::Object(m) => {
                m.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.eq_ignore_ascii_case(id))
                    || m.values().any(|v| contains(v, id))
            }
            Value::Array(a) => a.iter().any(|v| contains(v, id)),
            _ => false,
        }
    }
    if contains(&catalog, id) {
        return Err(format!("ID {id} already exists in catalog.json"));
    }
    Ok(())
}

fn import_v1(store: &mut Store, bytes: &[u8]) -> Result<usize, String> {
    let (mut p, cover) = verify(bytes)?;
    check_catalog(&store.folder, &p.id)?;
    let dir = store.premises_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if dir
        .symlink_metadata()
        .map_err(|e| e.to_string())?
        .file_type()
        .is_symlink()
    {
        return Err("Choose a regular premises folder".into());
    }
    let disk = Store::load(&store.folder);
    if !disk.broken.is_empty() {
        return Err("Resolve unreadable project files before importing".into());
    }
    if disk
        .premises
        .iter()
        .chain(&store.premises)
        .any(|d| d.data.id.eq_ignore_ascii_case(&p.id))
    {
        return Err(format!("Property {} already exists", p.id));
    }
    let dest = dir.join(format!("package-{}.json", p.id));
    if cover.is_some() {
        p.picture = format!("package-{}.png", p.id)
    }
    let temp = stage(&dest, p.to_pretty().as_bytes())?;
    let picture = dir.join(&p.picture);
    let mut created_cover = false;
    if let Some(bytes) = &cover {
        if picture.try_exists().map_err(|e| e.to_string())? {
            if !picture.symlink_metadata().is_ok_and(|m| m.is_file())
                || read(&picture, MAX_IMAGE)? != *bytes
            {
                return Err("A different cover already exists".into());
            }
        } else {
            stage(&picture, bytes)?
                .persist_noclobber(&picture)
                .map_err(|e| format!("Cover conflict: {e}"))?;
            created_cover = true;
        }
    }
    if let Err(e) = temp.persist_noclobber(&dest) {
        if created_cover {
            fs::remove_file(&picture).map_err(|err| format!("{e}. Cover cleanup failed: {err}"))?
        }
        return Err(e.to_string());
    }
    store.premises.push(Doc::loaded(dest, p));
    Ok(store.premises.len() - 1)
}

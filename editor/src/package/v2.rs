//! The MapMaster `.mmgta` package the mod reads itself (schema 2), a superset of
//! the legacy `.vodka` package, which stays readable and writable.
//!
//! A ZIP archive whose entries are stored, not compressed: any ZIP tool opens
//! it, and the reader in the mod (`mods/shop/src/package.cpp`) stays small.
//!
//! ```text
//! manifest.json               who made it, what it needs, size and SHA-256 of every other entry
//! commerce/properties.json    {"properties": [ <premises, format 1>, ... ]}
//! photography/<id>.png        listing pictures, 512 x 512
//! doors/definitions.json      door plans (the mod does not apply them yet, and says so)
//! ```
//!
//! It holds the creator's changes and nothing of the game: models are named,
//! never carried. The format is checked from both sides by
//! `tools/test-property.ps1`: a package written here is read by the mod's own
//! loader.

use super::{png, read, stage, MAX_IMAGE};
use crate::{
    capability::Table,
    checks::{self, Picture, Severity},
    library::{self, Library},
    model::{self, Door, Premises},
    store::{Doc, Store},
};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

pub const SCHEMA: i64 = 2;
pub const MAX_FILE: u64 = 32 * 1024 * 1024;
pub const MAX_ENTRY: usize = 8 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 512;
pub const MAX_PROPERTIES: usize = 16;
pub const MAX_PROPS: usize = 256;

/// The MapMaster package extension. New packages are written with it.
pub const EXT: &str = "mmgta";
/// The legacy extension, still accepted for reading and writing.
pub const LEGACY_EXT: &str = "vodka";
/// The product marker a MapMaster manifest carries. A legacy `.vodka` reader of
/// schema 2 ignores it (an unknown manifest key), so the format stays a superset.
pub const FORMAT: &str = "mmgta";

/// True for a path whose extension is a package extension (`.mmgta` or the legacy
/// `.vodka`), case-insensitive.
pub fn is_package_path(path: &Path) -> bool {
    path.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| x.eq_ignore_ascii_case(EXT) || x.eq_ignore_ascii_case(LEGACY_EXT))
}

// ---- ZIP, stored entries only ---------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    pub data: Vec<u8>,
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

/// True for a path an entry may have: relative, forward slashes, only
/// `[A-Za-z0-9._-]` in each part, no part of dots alone or ending in a dot.
pub fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 200
        && path.split('/').all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                && part.bytes().any(|b| b != b'.')
                && !part.ends_with('.')
        })
}

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Writes the archive. A fixed date (1 January 2026): the same content gives
/// the same bytes.
pub fn write_zip(entries: &[Entry]) -> Vec<u8> {
    const DOS_DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for e in entries {
        let (crc, size, at) = (crc32(&e.data), e.data.len() as u32, out.len() as u32);
        put32(&mut out, 0x0403_4b50);
        for v in [20, 0, 0, 0, DOS_DATE] {
            put16(&mut out, v);
        }
        for v in [crc, size, size] {
            put32(&mut out, v);
        }
        put16(&mut out, e.path.len() as u16);
        put16(&mut out, 0);
        out.extend_from_slice(e.path.as_bytes());
        out.extend_from_slice(&e.data);

        put32(&mut directory, 0x0201_4b50);
        for v in [20, 20, 0, 0, 0, DOS_DATE] {
            put16(&mut directory, v);
        }
        for v in [crc, size, size] {
            put32(&mut directory, v);
        }
        put16(&mut directory, e.path.len() as u16);
        for _ in 0..4 {
            put16(&mut directory, 0); // extra, comment, disk, internal attributes
        }
        put32(&mut directory, 0); // external attributes
        put32(&mut directory, at);
        directory.extend_from_slice(e.path.as_bytes());
    }
    let dir_at = out.len() as u32;
    out.extend_from_slice(&directory);
    put32(&mut out, 0x0605_4b50);
    put16(&mut out, 0);
    put16(&mut out, 0);
    put16(&mut out, entries.len() as u16);
    put16(&mut out, entries.len() as u16);
    put32(&mut out, directory.len() as u32);
    put32(&mut out, dir_at);
    put16(&mut out, 0);
    out
}

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}
fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// Reads an archive whose entries are all stored. Compressed or encrypted
/// entries, ZIP64, unsafe or repeated paths, a wrong checksum and anything
/// beyond the limits are errors.
pub fn read_zip(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    const END: usize = 22;
    const CENTRAL: usize = 46;
    const LOCAL: usize = 30;
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("larger than {} MiB", MAX_FILE >> 20));
    }
    if bytes.len() < END {
        return Err("not a ZIP archive (too short)".into());
    }
    let lowest = bytes.len().saturating_sub(END + 0xFFFF);
    let end = (lowest..=bytes.len() - END)
        .rev()
        .find(|&at| u32_at(bytes, at) == 0x0605_4b50 && at + END + u16_at(bytes, at + 20) == bytes.len())
        .ok_or("not a ZIP archive (no end record)")?;
    let (count, dir_size, dir_at) = (u16_at(bytes, end + 10), u32_at(bytes, end + 12), u32_at(bytes, end + 16));
    if u16_at(bytes, end + 4) != 0 || u16_at(bytes, end + 6) != 0 || u16_at(bytes, end + 8) != count {
        return Err("a ZIP archive in several parts".into());
    }
    if count == 0xFFFF || dir_at == 0xFFFF_FFFF {
        return Err("a ZIP64 archive".into());
    }
    if count > MAX_ENTRIES {
        return Err(format!("more than {MAX_ENTRIES} entries"));
    }
    if dir_at > end || dir_size > end - dir_at {
        return Err("the ZIP directory lies outside the file".into());
    }
    let mut entries: Vec<Entry> = Vec::new();
    let mut at = dir_at;
    for _ in 0..count {
        if at + CENTRAL > dir_at + dir_size || u32_at(bytes, at) != 0x0201_4b50 {
            return Err("the ZIP directory is damaged".into());
        }
        let (flags, method) = (u16_at(bytes, at + 8), u16_at(bytes, at + 10));
        let (crc, packed, size) = (u32_at(bytes, at + 16), u32_at(bytes, at + 20), u32_at(bytes, at + 24));
        let (name_len, extra_len, comment_len) = (u16_at(bytes, at + 28), u16_at(bytes, at + 30), u16_at(bytes, at + 32));
        let local_at = u32_at(bytes, at + 42);
        if at + CENTRAL + name_len + extra_len + comment_len > dir_at + dir_size {
            return Err("the ZIP directory is damaged".into());
        }
        let path = std::str::from_utf8(&bytes[at + CENTRAL..at + CENTRAL + name_len])
            .ok()
            .filter(|p| safe_path(p))
            .ok_or("an entry with an unsafe path")?
            .to_string();
        at += CENTRAL + name_len + extra_len + comment_len;
        if entries.iter().any(|e| e.path.eq_ignore_ascii_case(&path)) {
            return Err(format!("\"{path}\" is there twice"));
        }
        if flags & 1 != 0 {
            return Err(format!("\"{path}\" is encrypted"));
        }
        if flags & 8 != 0 {
            return Err(format!("\"{path}\" has no sizes in its header"));
        }
        if method != 0 {
            return Err(format!("\"{path}\" is compressed; a package stores its entries as they are"));
        }
        if packed != size {
            return Err(format!("\"{path}\" has two different sizes"));
        }
        if size > MAX_ENTRY {
            return Err(format!("\"{path}\" is larger than {} MiB", MAX_ENTRY >> 20));
        }
        if local_at > dir_at || dir_at - local_at < LOCAL || u32_at(bytes, local_at) != 0x0403_4b50 {
            return Err(format!("\"{path}\" has no header where the directory says"));
        }
        let data_at = local_at + LOCAL + u16_at(bytes, local_at + 26) + u16_at(bytes, local_at + 28);
        if data_at > dir_at || size > dir_at - data_at {
            return Err(format!("\"{path}\" reaches outside the file"));
        }
        let data = bytes[data_at..data_at + size].to_vec();
        if crc32(&data) as usize != crc {
            return Err(format!("\"{path}\" is damaged (checksum)"));
        }
        entries.push(Entry { path, data });
    }
    Ok(entries)
}

// ---- the manifest ---------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub creator: String,
    pub description: String,
    /// The least version of the mod.
    pub runtime: String,
    pub game_builds: Vec<String>,
    pub requires: Vec<String>,
    pub optional: Vec<String>,
    /// `(id, least version or "")`.
    pub dependencies: Vec<(String, String)>,
    pub conflicts: Vec<String>,
    /// `(path, size, sha256)`.
    pub files: Vec<(String, u64, String)>,
    /// The product marker: `"mmgta"` for a MapMaster package, `""` for a legacy
    /// package written before the marker existed. Does not change how the package
    /// is read; it only records what wrote it.
    pub format: String,
    /// When this is a **delta** package, the `(id, version)` of the base package
    /// it is meant to be applied on top of. `None` for a full, self-contained
    /// package. A delta is never treated as a full package: it carries only
    /// changes, so its base must be resolved before it means anything.
    pub base: Option<(String, String)>,
}

impl Manifest {
    /// True when this package is a delta on top of a named base, not a full one.
    pub fn is_delta(&self) -> bool {
        self.base.is_some()
    }
}

fn sha256_hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

/// A package id: the same letters as a property id, at most 96 bytes.
pub fn package_id_is_valid(id: &str) -> bool {
    id.len() <= 96 && model::id_is_valid(id) && id.bytes().any(|b| b != b'.')
}

impl Manifest {
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schema": SCHEMA,
            "id": self.id,
            "name": self.name,
            "version": self.version,
            "creator": self.creator,
            "description": self.description,
            "runtime": self.runtime,
            "game_builds": self.game_builds,
            "requires": self.requires,
            "optional": self.optional,
            "dependencies": self.dependencies.iter().map(|(id, v)| json!({"id": id, "version": v})).collect::<Vec<_>>(),
            "conflicts": self.conflicts,
            "files": self.files.iter().map(|(p, s, h)| json!({"path": p, "size": s, "sha256": h})).collect::<Vec<_>>(),
            "format": self.format,
        });
        if let Some((id, version)) = &self.base {
            v["base"] = json!({ "id": id, "version": version });
        }
        v
    }

    pub fn from_json(text: &[u8]) -> Result<Manifest, String> {
        let doc: Value = serde_json::from_slice(text).map_err(|e| format!("manifest.json: not JSON: {e}"))?;
        let fail = |why: &str| Err(format!("manifest.json: {why}"));
        let text_of = |key: &str| doc.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        match doc.get("schema").and_then(Value::as_i64) {
            Some(SCHEMA) => {}
            other => {
                return Err(format!(
                    "manifest.json: \"schema\" is {}; this editor reads {SCHEMA}",
                    other.map_or("missing".to_string(), |n| n.to_string())
                ))
            }
        }
        let base = match doc.get("base") {
            None | Some(Value::Null) => None,
            Some(b) => {
                let id = b.get("id").and_then(Value::as_str).unwrap_or("");
                let version = b.get("version").and_then(Value::as_str).unwrap_or("").to_string();
                if !package_id_is_valid(id) {
                    return fail("\"base.id\" is not a usable package id");
                }
                Some((id.to_string(), version))
            }
        };
        let m = Manifest {
            id: text_of("id"),
            name: text_of("name"),
            version: text_of("version"),
            creator: text_of("creator"),
            description: text_of("description"),
            runtime: text_of("runtime"),
            game_builds: strings(&doc, "game_builds"),
            requires: strings(&doc, "requires"),
            optional: strings(&doc, "optional"),
            dependencies: doc
                .get("dependencies")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|d| {
                            let get = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                            (get("id"), get("version"))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            conflicts: strings(&doc, "conflicts"),
            files: Vec::new(),
            format: text_of("format"),
            base,
        };
        if !package_id_is_valid(&m.id) {
            return fail("\"id\" is empty, too long or holds other than letters, digits, '.', '_', '-'");
        }
        if m.version.is_empty() || m.version.len() > 32 {
            return fail("no \"version\"");
        }
        if m.creator.trim().is_empty() || m.creator.len() > 100 || m.name.len() > 100 {
            return fail("\"creator\" is empty, or it or \"name\" is longer than 100 bytes");
        }
        if m.dependencies.iter().any(|(id, _)| !package_id_is_valid(id)) {
            return fail("a dependency without a usable \"id\"");
        }
        // A delta patches its own package forward: its base names the same id, at
        // an older version than the delta's own.
        if let Some((bid, bver)) = &m.base {
            if !bid.eq_ignore_ascii_case(&m.id) {
                return fail("a delta's \"base.id\" must equal its own \"id\": a delta patches its own package");
            }
            if bver.is_empty() {
                return fail("a delta has no \"base.version\"");
            }
            if compare_versions(&m.version, bver) != std::cmp::Ordering::Greater {
                return fail("a delta's \"version\" must be newer than its \"base.version\"");
            }
        }
        let Some(files) = doc.get("files").and_then(Value::as_array) else { return fail("no \"files\" list") };
        let mut m = m;
        for f in files {
            let path = f.get("path").and_then(Value::as_str).unwrap_or("");
            let hash = f.get("sha256").and_then(Value::as_str).unwrap_or("");
            let size = f.get("size").and_then(Value::as_u64);
            if !safe_path(path) || path == "manifest.json" {
                return fail("\"files\" names an unsafe path");
            }
            let hex = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            let (Some(size), true) = (size, hex) else { return Err(format!("manifest.json: \"{path}\" has no size or no SHA-256")) };
            m.files.push((path.to_string(), size, hash.to_string()));
        }
        Ok(m)
    }
}

/// An opened package: the manifest and the entries it lists, each checked
/// against its size and hash.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub manifest: Manifest,
    pub entries: Vec<Entry>,
}

impl Opened {
    pub fn find(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.path == path)
    }
}

/// The bytes of a package: `manifest.files` is filled in here.
pub fn build(mut manifest: Manifest, entries: &[Entry]) -> Vec<u8> {
    manifest.files = entries.iter().map(|e| (e.path.clone(), e.data.len() as u64, sha256_hex(&e.data))).collect();
    let mut all = vec![Entry { path: "manifest.json".into(), data: model::pretty(&manifest.to_json()).into_bytes() }];
    all.extend_from_slice(entries);
    write_zip(&all)
}

pub fn open(bytes: &[u8]) -> Result<Opened, String> {
    let mut entries = read_zip(bytes)?;
    let at = entries
        .iter()
        .position(|e| e.path == "manifest.json")
        .ok_or("no manifest.json: not a VODKA package of schema 2")?;
    let manifest = Manifest::from_json(&entries.remove(at).data)?;
    if manifest.files.len() != entries.len() {
        return Err("the manifest lists other entries than the package holds".into());
    }
    for (path, size, hash) in &manifest.files {
        let entry = entries
            .iter()
            .find(|e| e.path == *path)
            .ok_or_else(|| format!("\"{path}\" is listed in the manifest and missing"))?;
        if entry.data.len() as u64 != *size {
            return Err(format!("\"{path}\" has another size than the manifest says"));
        }
        if sha256_hex(&entry.data) != *hash {
            return Err(format!("\"{path}\" was changed after the package was made (SHA-256)"));
        }
    }
    Ok(Opened { manifest, entries })
}

/// True when the bytes start like a ZIP archive: how a schema 2 package is
/// told from a schema 1 one (a JSON text).
pub fn looks_like_v2(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK")
}

// ---- delta merge (PKG-01) --------------------------------------------------------------

/// The case-insensitive id of a property value in `commerce/properties.json`.
fn property_id(v: &Value) -> String {
    v.get("id").and_then(Value::as_str).unwrap_or("").to_string()
}

/// The property list and the ids a package removes, from its
/// `commerce/properties.json` (`{"properties": [...], "removes": ["id", ...]}`).
/// A full package has no `removes`.
fn read_properties(pkg: &Opened) -> Result<(Vec<Value>, Vec<String>), String> {
    let Some(entry) = pkg.find("commerce/properties.json") else { return Ok((Vec::new(), Vec::new())) };
    let doc: Value = serde_json::from_slice(&entry.data).map_err(|e| format!("commerce/properties.json: {e}"))?;
    let props = doc.get("properties").and_then(Value::as_array).cloned().unwrap_or_default();
    let removes = doc
        .get("removes")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    Ok((props, removes))
}

/// Where the transitions of a package are (`crate::transitions`).
const TRANSITIONS: &str = "interiors/transitions.json";

/// What belongs to single properties but lies in an entry of its own: the
/// entry's path and its list.
const PER_PROPERTY: [(&str, &str); 2] = [("doors/definitions.json", "doors"), (TRANSITIONS, "transitions")];

/// The list `key` of the entry `path`, each member tagged with its
/// `"property"` so they can be merged per property.
fn read_tagged(pkg: &Opened, path: &str, key: &str) -> Vec<Value> {
    pkg.find(path)
        .and_then(|e| serde_json::from_slice::<Value>(&e.data).ok())
        .and_then(|v| v.get(key).and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

/// The members of a package's base and of a change to it as one list: for a
/// property the change speaks of, only what the change says; for a property
/// that is gone, nothing.
fn merge_tagged(base: Vec<Value>, delta: Vec<Value>, there: &std::collections::BTreeSet<String>) -> Vec<Value> {
    let property = |v: &Value| v.get("property").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let changed: std::collections::BTreeSet<String> = delta.iter().map(property).collect();
    base.into_iter()
        .filter(|v| !changed.contains(&property(v)))
        .chain(delta)
        .filter(|v| there.contains(&property(v)))
        .collect()
}

/// The dependencies of both, the change's version where both name one.
fn union_dependencies(base: &[(String, String)], extra: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<_> = base.iter().filter(|b| !extra.iter().any(|e| e.0 == b.0)).cloned().collect();
    out.extend_from_slice(extra);
    out
}

/// Appends items of `extra` to `base` that are not already present.
fn union_strings(mut base: Vec<String>, extra: &[String]) -> Vec<String> {
    for s in extra {
        if !base.iter().any(|b| b == s) {
            base.push(s.clone());
        }
    }
    base
}

/// Merges a **delta** package onto its base, producing the bytes of a full,
/// self-contained package at the delta's version. The base must be the delta's
/// own package (same id) at exactly the version the delta was built from. The
/// delta's properties override the base's by id, its new properties are added,
/// the ids in its `removes` list are dropped, and the result carries no `base`.
///
/// Missing data is never invented: a `removes` id that is not in the base, or a
/// delta that does not match the base, is an error rather than a silent no-op.
pub fn apply_delta(base: &Opened, delta: &Opened) -> Result<Vec<u8>, String> {
    let Some((bid, bver)) = delta.manifest.base.clone() else {
        return Err("this is not a delta package".into());
    };
    if !bid.eq_ignore_ascii_case(&delta.manifest.id) {
        return Err("the delta's base id does not match its own id".into());
    }
    if !bid.eq_ignore_ascii_case(&base.manifest.id) {
        return Err(format!("this delta patches \"{bid}\", but the base package is \"{}\"", base.manifest.id));
    }
    if base.manifest.version != bver {
        return Err(format!(
            "this delta patches version {bver}, but the base package is version {}",
            base.manifest.version
        ));
    }

    // Properties: base, then delta overrides by id, new ones appended, removes dropped.
    let (base_props, _) = read_properties(base)?;
    let (delta_props, removes) = read_properties(delta)?;
    let mut order: Vec<String> = Vec::new();
    let mut by_id: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    for p in base_props {
        let id = property_id(&p).to_lowercase();
        if !by_id.contains_key(&id) {
            order.push(id.clone());
        }
        by_id.insert(id, p);
    }
    for id in &removes {
        let key = id.to_lowercase();
        if by_id.remove(&key).is_none() {
            return Err(format!("the delta removes \"{id}\", which the base does not have"));
        }
        order.retain(|o| o != &key);
    }
    for p in delta_props {
        let id = property_id(&p).to_lowercase();
        if id.is_empty() {
            return Err("a delta property has no id".into());
        }
        if !by_id.contains_key(&id) {
            order.push(id.clone());
        }
        by_id.insert(id, p);
    }
    if by_id.len() > MAX_PROPERTIES {
        return Err(format!("the merged package would hold more than {MAX_PROPERTIES} properties"));
    }
    let merged_ids: std::collections::BTreeSet<String> = by_id.keys().cloned().collect();
    let properties: Vec<Value> = order.iter().filter_map(|id| by_id.get(id).cloned()).collect();

    // Entries: carry base entries over, let the delta's overlay by path, then keep
    // only pictures whose property still exists in the merged set.
    let mut entries: std::collections::BTreeMap<String, Vec<u8>> = std::collections::BTreeMap::new();
    for e in base.entries.iter().chain(delta.entries.iter()) {
        if e.path == "commerce/properties.json" || PER_PROPERTY.iter().any(|(path, _)| *path == e.path) {
            continue;
        }
        entries.insert(e.path.clone(), e.data.clone());
    }
    entries.retain(|path, _| {
        path.strip_prefix("photography/").and_then(|p| p.strip_suffix(".png")).map_or(true, |id| merged_ids.contains(&id.to_lowercase()))
    });

    // Assemble the full, self-contained package.
    let mut out: Vec<Entry> = vec![Entry {
        path: "commerce/properties.json".into(),
        data: model::pretty(&json!({ "properties": properties })).into_bytes(),
    }];
    // Doors and transitions, per property.
    for (path, key) in PER_PROPERTY {
        let list = merge_tagged(read_tagged(base, path, key), read_tagged(delta, path, key), &merged_ids);
        if !list.is_empty() {
            let mut doc = Map::new();
            doc.insert("format".into(), 1.into());
            doc.insert(key.into(), Value::Array(list));
            out.push(Entry { path: path.into(), data: model::pretty(&Value::Object(doc)).into_bytes() });
        }
    }
    for (path, data) in entries {
        out.push(Entry { path, data });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    if out.iter().any(|e| e.data.len() > MAX_ENTRY) {
        return Err(format!("a part of the merged package exceeds {} MiB", MAX_ENTRY >> 20));
    }

    let bm = &base.manifest;
    let dm = &delta.manifest;
    let runtime = if compare_versions(&dm.runtime, &bm.runtime) == std::cmp::Ordering::Greater { dm.runtime.clone() } else { bm.runtime.clone() };
    let merged = Manifest {
        id: dm.id.clone(),
        name: if dm.name.is_empty() { bm.name.clone() } else { dm.name.clone() },
        version: dm.version.clone(),
        creator: if dm.creator.is_empty() { bm.creator.clone() } else { dm.creator.clone() },
        description: if dm.description.is_empty() { bm.description.clone() } else { dm.description.clone() },
        runtime,
        game_builds: union_strings(bm.game_builds.clone(), &dm.game_builds),
        requires: union_strings(bm.requires.clone(), &dm.requires),
        optional: union_strings(bm.optional.clone(), &dm.optional),
        dependencies: union_dependencies(&bm.dependencies, &dm.dependencies),
        conflicts: union_strings(bm.conflicts.clone(), &dm.conflicts),
        files: Vec::new(),
        format: FORMAT.to_string(),
        // The result is full, not a delta.
        base: None,
    };
    let bytes = build(merged, &out);
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("the merged package exceeds {} MiB", MAX_FILE >> 20));
    }
    // What was written must read back as a valid package.
    open(&bytes)?;
    Ok(bytes)
}

// ---- export ---------------------------------------------------------------------------

/// Who and what, for the manifest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub creator: String,
    pub description: String,
    /// `(id, least version or "")` of the packages it needs.
    pub dependencies: Vec<(String, String)>,
    /// Packages it does not go with.
    pub conflicts: Vec<String>,
    /// Set to make a **delta** package: the `(id, version)` of the base it is
    /// built on top of. `None` writes a full, self-contained package.
    pub base: Option<(String, String)>,
}

impl Meta {
    /// For one property: named after it, id from the creator and the property.
    pub fn for_property(p: &Premises, creator: &str) -> Meta {
        let who = model::slug(creator);
        let what = p.id.strip_prefix("prop.").unwrap_or(&p.id);
        Meta {
            id: if who.is_empty() { what.to_string() } else { format!("{who}.{what}") },
            name: p.name.clone(),
            version: "1.0.0".into(),
            creator: creator.trim().to_string(),
            description: p.description.clone(),
            ..Default::default()
        }
    }

    /// Why no package can bear it.
    pub fn wrong(&self) -> Option<String> {
        let creator = self.creator.trim();
        let is_self = |id: &str| id.eq_ignore_ascii_case(&self.id);
        let needs = |id: &str| self.dependencies.iter().any(|(d, _)| d.eq_ignore_ascii_case(id));
        let why = if creator.is_empty() || creator.len() > 100 {
            "Enter a creator name (1 to 100 bytes)".into()
        } else if !package_id_is_valid(&self.id) {
            "The package ID must be 1 to 96 letters, digits, '.', '_' or '-'".into()
        } else if self.version.is_empty() || self.version.len() > 32 || self.name.len() > 100 {
            "Check the package's version and name".into()
        } else if let Some(id) = self.dependencies.iter().map(|d| &d.0).chain(&self.conflicts).find(|id| !package_id_is_valid(id)) {
            format!("\"{id}\" is not a package ID")
        } else if self.dependencies.iter().map(|d| &d.0).chain(&self.conflicts).any(|id| is_self(id)) {
            "A package cannot need or refuse itself".into()
        } else if let Some(id) = self.conflicts.iter().find(|id| needs(id)) {
            format!("{id} is both needed and refused")
        } else {
            return None;
        };
        Some(why)
    }
}

/// What an export wrote, and what a creator should know about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub package_id: String,
    pub properties: usize,
    pub pictures: usize,
    pub doors: usize,
    pub transitions: usize,
    pub bytes: usize,
    /// What the package carries that the mod will not act on, and why.
    pub notes: Vec<String>,
}

/// A property as a package may carry it, or why not.
fn check_property(p: &Premises, lib: &Library) -> Result<(), String> {
    let name = if p.name.is_empty() { &p.id } else { &p.name };
    if p.format != 1 {
        return Err(format!("{name}: only format 1 properties can be packaged"));
    }
    if !model::id_is_valid(&p.id) || p.id.len() > 96 {
        return Err(format!("{name}: its ID must be 1 to 96 letters, digits, '.', '_' or '-'"));
    }
    if p.name.is_empty() || p.name.len() > 95 || p.place.len() > 95 {
        return Err(format!("{name}: the name (required) and the area may be at most 95 bytes"));
    }
    if p.position.iter().chain([&p.heading]).any(|x| !x.is_finite() || x.abs() > 100_000.0) {
        return Err(format!("{name}: check its position and heading"));
    }
    if p.props.len() > MAX_PROPS {
        return Err(format!("{name}: {} objects; a property may hold at most {MAX_PROPS}", p.props.len()));
    }
    for prop in &p.props {
        if !library::model_name_is_valid(&prop.model) || prop.model.len() > 64 {
            return Err(format!("{name}: \"{}\" is not a model name", prop.model));
        }
        // A model nobody has seen appear may not exist in the game, and a
        // model that does not exist costs the game a script task until it is
        // restarted: only models marked as tried travel.
        if !lib.find(&prop.model).is_some_and(|x| x.tried) {
            return Err(format!(
                "{name}: the model {} is not marked as tried in the library; try it in the game first",
                prop.model
            ));
        }
        if prop.offset.iter().chain([&prop.heading]).any(|x| !x.is_finite() || x.abs() > 10_000.0) {
            return Err(format!("{name}: check the place of {}", prop.model));
        }
    }
    if let Some(issue) = checks::check_premises(p, &[], lib, Some(Picture::Size(512, 512)))
        .into_iter()
        .find(|i| i.severity == Severity::Error)
    {
        return Err(format!("{name}: {}", issue.text));
    }
    Ok(())
}

/// Writes the properties `indices` of the store as one package. `lib` is the
/// library the creator works with (their own tried models included).
pub fn export(store: &Store, indices: &[usize], path: &Path, meta: &Meta, lib: &Library, caps: &Table) -> Result<Summary, String> {
    if !is_package_path(path) {
        return Err("Choose a .mmgta or .vodka file".into());
    }
    if indices.is_empty() {
        return Err("Select a property".into());
    }
    if let Some((base_id, base_version)) = &meta.base {
        if !package_id_is_valid(base_id) {
            return Err("The base package ID of a delta must be 1 to 96 letters, digits, '.', '_' or '-'".into());
        }
        if !base_id.eq_ignore_ascii_case(&meta.id) {
            return Err("A delta patches its own package: its base ID must equal the package ID".into());
        }
        if compare_versions(&meta.version, base_version) != std::cmp::Ordering::Greater {
            return Err("A delta's version must be newer than its base version".into());
        }
    }
    if indices.len() > MAX_PROPERTIES {
        return Err(format!("A package holds at most {MAX_PROPERTIES} properties"));
    }
    if let Some(why) = meta.wrong() {
        return Err(why);
    }

    let mut summary = Summary { package_id: meta.id.clone(), ..Default::default() };
    let mut properties = Vec::new();
    let mut doors = Vec::new();
    let mut transitions = Vec::new();
    let mut pictures: Vec<Entry> = Vec::new();
    let mut any_props = false;
    let mut left_out = 0usize;
    let mut leaves = 0usize;
    for &index in indices {
        let mut p = store.premises.get(index).ok_or("Select a property")?.data.clone();
        check_property(&p, lib)?;
        if properties.iter().any(|v: &Value| v["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(&p.id))) {
            return Err(format!("{} is selected twice", p.id));
        }
        if store.other_premises_ids(index).iter().any(|id| id.eq_ignore_ascii_case(&p.id)) {
            return Err(format!("{}: another property of this project has the same ID", p.id));
        }
        if crate::app::snapshot::is_taken(&p) {
            summary.notes.push(format!("{}: its picture was taken in the editor and shows the game's own models, so it was left out. Choose another one for the package.", p.name));
            p.picture.clear();
        }
        p.extra.remove(crate::app::snapshot::TAKEN);
        if !p.picture.is_empty() {
            if p.picture.contains(['/', '\\', ':']) || p.picture.ends_with(['.', ' ']) {
                return Err(format!("{}: choose a picture that lies beside the property file", p.name));
            }
            let src = store.premises_dir().join(&p.picture);
            if !src.symlink_metadata().is_ok_and(|m| m.is_file()) {
                return Err(format!("{}: its picture {} is not a file", p.name, p.picture));
            }
            // Decoded and written anew: neither the source path nor a photo's metadata travels.
            let entry = format!("photography/{}.png", p.id);
            pictures.push(Entry { path: entry.clone(), data: png(&read(&src, MAX_IMAGE)?)? });
            p.picture = entry;
        }
        for door in &p.doors {
            let mut d = Map::new();
            d.insert("property".into(), Value::String(p.id.clone()));
            d.insert("label".into(), Value::String(door.label.clone()));
            d.insert("offset".into(), json!(door.offset));
            d.insert("locked".into(), Value::Bool(door.locked));
            doors.push(Value::Object(d));
        }
        for t in &p.transitions {
            left_out += t.extra.len();
            let mut d = Map::new();
            d.insert("property".into(), Value::String(p.id.clone()));
            if let Value::Object(m) = (crate::transitions::Transition { extra: Map::new(), ..t.clone() }).to_json() {
                d.extend(m);
            }
            transitions.push(Value::Object(d));
        }
        left_out += p.extra.len() + p.props.iter().map(|x| x.extra.len()).sum::<usize>();
        any_props |= !p.props.is_empty();
        leaves += p.props.iter().filter(|x| x.swing.is_some()).count();
        // What stays the creator's own: drafting notes, door plans and
        // transitions (they go into their own entries) and fields this editor
        // does not know.
        p.notes.clear();
        p.doors.clear();
        p.transitions.clear();
        p.extra.clear();
        for x in &mut p.props {
            x.extra.clear();
            if let Some(s) = &mut x.swing {
                left_out += s.extra.len();
                s.extra.clear();
            }
        }
        let mut v = p.to_json();
        if let Some(m) = v.as_object_mut() {
            m.remove("doors");
            m.remove("notes");
        }
        properties.push(v);
    }

    let mut entries = vec![Entry {
        path: "commerce/properties.json".into(),
        data: model::pretty(&json!({ "properties": properties })).into_bytes(),
    }];
    summary.properties = properties.len();
    summary.pictures = pictures.len();
    entries.extend(pictures);
    let mut requires = vec!["estate.listing".to_string()];
    if any_props {
        requires.push("world.props".into());
    }
    let mut optional = Vec::new();
    if !doors.is_empty() {
        summary.doors = doors.len();
        entries.push(Entry {
            path: "doors/definitions.json".into(),
            data: model::pretty(&json!({ "format": 1, "doors": doors })).into_bytes(),
        });
        optional.push("door.access".to_string());
        if let Some(why) = caps.why_not("door.access") {
            summary.notes.push(format!(
                "{} door plan(s) are in the package, but the mod will not act on them: {why}",
                summary.doors
            ));
        }
    }
    if !transitions.is_empty() {
        summary.transitions = transitions.len();
        entries.push(Entry {
            path: TRANSITIONS.into(),
            data: model::pretty(&json!({ "format": 1, "transitions": transitions })).into_bytes(),
        });
        optional.push("interior.transition".to_string());
        summary.notes.push(transition_note(summary.transitions, caps));
    }
    if leaves > 0 {
        optional.push("door.leaf".to_string());
        summary.notes.push(match caps.why_not("door.leaf") {
            Some(why) => format!("the {leaves} door(s) of its own in it stand open: {why}"),
            None => format!("{leaves} object(s) open like a door when the player comes near{}", untried(caps, "door.leaf")),
        });
    }
    if left_out > 0 {
        summary.notes.push(format!("{left_out} field(s) this editor does not know were left out of the package"));
    }
    for need in &requires {
        if let Some(why) = caps.why_not(need) {
            return Err(format!("This package could not work in the game: {why}"));
        }
    }
    if entries.iter().any(|e| e.data.len() > MAX_ENTRY) {
        return Err(format!("One part of the package exceeds {} MiB", MAX_ENTRY >> 20));
    }
    let manifest = Manifest {
        id: meta.id.clone(),
        name: if meta.name.is_empty() { meta.id.clone() } else { meta.name.clone() },
        version: meta.version.clone(),
        creator: meta.creator.trim().to_string(),
        description: meta.description.clone(),
        runtime: caps.runtime.clone(),
        // The models come from the library of tried models, and those were
        // tried in the build the table names.
        game_builds: caps.builds.iter().map(|b| b.id.clone()).collect(),
        requires,
        optional,
        dependencies: meta.dependencies.clone(),
        conflicts: meta.conflicts.clone(),
        files: Vec::new(),
        format: FORMAT.to_string(),
        base: meta.base.clone(),
    };
    let bytes = build(manifest, &entries);
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("The package exceeds {} MiB", MAX_FILE >> 20));
    }
    // What was written must read back as what was meant.
    let back = open(&bytes)?;
    if back.entries != entries {
        return Err("The package did not read back as written".into());
    }
    summary.bytes = bytes.len();
    // The file dialog has already asked about replacing an existing file.
    stage(path, &bytes)?.persist(path).map_err(|e| e.to_string())?;
    Ok(summary)
}

/// What a person should know about the transitions of a package.
fn transition_note(count: usize, caps: &Table) -> String {
    match caps.why_not("interior.transition") {
        Some(why) => format!("the {count} transition(s) in it are not applied: {why}"),
        None => format!(
            "{count} entrance(s) move the player to a spot inside and back: a move, not a door to walk through{}",
            untried(caps, "interior.transition")
        ),
    }
}

fn untried(caps: &Table, id: &str) -> &'static str {
    match caps.find(id).map(|c| c.status) {
        Some(crate::capability::Status::Verified) => "",
        _ => ". Implemented, not verified in the game",
    }
}

// ---- import into a project, for editing -------------------------------------------------

/// The properties of an opened package as the editor's documents: door plans
/// are put back, pictures are named as they will lie beside the files.
fn properties_of(pkg: &Opened) -> Result<Vec<(Premises, Option<Vec<u8>>)>, String> {
    let Some(entry) = pkg.find("commerce/properties.json") else { return Ok(Vec::new()) };
    let doc: Value = serde_json::from_slice(&entry.data).map_err(|e| format!("commerce/properties.json: {e}"))?;
    let list = doc.get("properties").and_then(Value::as_array).ok_or("commerce/properties.json has no \"properties\" list")?;
    if list.len() > MAX_PROPERTIES {
        return Err(format!("more than {MAX_PROPERTIES} properties in one package"));
    }
    let doors: Vec<Value> = match pkg.find("doors/definitions.json") {
        Some(e) => serde_json::from_slice::<Value>(&e.data)
            .map_err(|e| format!("doors/definitions.json: {e}"))?
            .get("doors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let mut transitions: std::collections::BTreeMap<String, Vec<Value>> = std::collections::BTreeMap::new();
    if let Some(e) = pkg.find(TRANSITIONS) {
        let doc: Value = serde_json::from_slice(&e.data).map_err(|e| format!("{TRANSITIONS}: {e}"))?;
        for t in doc.get("transitions").and_then(Value::as_array).ok_or_else(|| format!("{TRANSITIONS} has no \"transitions\" list"))? {
            let mut t = t.clone();
            let property = t.as_object_mut().and_then(|m| m.shift_remove("property"));
            let Some(Value::String(property)) = property else {
                return Err(format!("{TRANSITIONS} holds one without the \"property\" it belongs to"));
            };
            transitions.entry(property).or_default().push(t);
        }
    }
    let mut out = Vec::new();
    for v in list {
        let mut p = Premises::from_json(v.clone())?;
        // In a package they have an entry of their own; here they are not read.
        p.transitions.clear();
        p.extra.remove("transitions");
        if let Some(t) = transitions.remove(&p.id) {
            p.transitions = crate::transitions::parse(&Value::Array(t)).map_err(|e| format!("{TRANSITIONS} is wrong for {}: {e}", p.id))?;
        }
        if !model::id_is_valid(&p.id) || p.id.len() > 96 || p.props.len() > MAX_PROPS {
            return Err("a property with an unusable ID or too many objects".into());
        }
        if let Some(why) = p.props.iter().find_map(|x| crate::swing::Swing::parse(x.extra.get("swing")?).err()) {
            return Err(format!("{}: an object in it cannot be a door: {why}", p.id));
        }
        let cover = if p.picture.is_empty() {
            None
        } else {
            let image = pkg
                .find(&p.picture)
                .filter(|_| p.picture.starts_with("photography/"))
                .ok_or_else(|| format!("{}: its picture is not a photography/ entry of the package", p.id))?;
            // Decoded and written anew here too: a stranger's file is never copied as it is.
            Some(png(&image.data)?)
        };
        p.picture = if cover.is_some() { format!("package-{}.png", p.id) } else { String::new() };
        for d in doors.iter().filter(|d| d.get("property").and_then(Value::as_str) == Some(p.id.as_str())) {
            let offset = d.get("offset").and_then(Value::as_array).filter(|a| a.len() == 3);
            let mut door = Door::new(d.get("label").and_then(Value::as_str).unwrap_or(""), [0.0; 3]);
            if let Some(a) = offset {
                for (k, x) in a.iter().enumerate() {
                    door.offset[k] = x.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0);
                }
            }
            door.locked = d.get("locked").and_then(Value::as_bool).unwrap_or(false);
            p.doors.push(door);
        }
        p.notes.clear();
        out.push((p, cover));
    }
    if let Some(id) = transitions.keys().next() {
        return Err(format!("{TRANSITIONS} names {id}, which is not a property of this package"));
    }
    Ok(out)
}

/// Unpacks a package into the project so that its properties can be edited.
/// All of them or none: an ID that is already there refuses the whole package.
/// Returns the indices of the new documents.
pub fn import(store: &mut Store, bytes: &[u8]) -> Result<Vec<usize>, String> {
    let pkg = open(bytes)?;
    let properties = properties_of(&pkg)?;
    if properties.is_empty() {
        return Err("This package holds no properties".into());
    }
    let dir = store.premises_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if dir.symlink_metadata().map_err(|e| e.to_string())?.file_type().is_symlink() {
        return Err("Choose a regular premises folder".into());
    }
    let disk = Store::load(&store.folder);
    if !disk.broken.is_empty() {
        return Err("Resolve unreadable project files before importing".into());
    }
    for (p, _) in &properties {
        super::check_catalog(&store.folder, &p.id)?;
        if disk.premises.iter().chain(&store.premises).any(|d| d.data.id.eq_ignore_ascii_case(&p.id)) {
            return Err(format!("Property {} already exists in this project", p.id));
        }
    }
    // Everything is staged first; only then does anything get its final name.
    // Whatever was given a name is taken back if a later step fails.
    let mut created: Vec<std::path::PathBuf> = Vec::new();
    let undo = |created: &[std::path::PathBuf]| {
        for path in created {
            let _ = fs::remove_file(path);
        }
    };
    let mut docs = Vec::new();
    for (p, cover) in properties {
        let dest = dir.join(format!("package-{}.json", p.id));
        if let Some(bytes) = &cover {
            let picture = dir.join(&p.picture);
            let same = picture.symlink_metadata().is_ok_and(|m| m.is_file()) && read(&picture, MAX_IMAGE).is_ok_and(|b| b == *bytes);
            if !same {
                match stage(&picture, bytes).and_then(|t| t.persist_noclobber(&picture).map_err(|e| e.to_string())) {
                    Ok(_) => created.push(picture),
                    Err(e) => {
                        undo(&created);
                        return Err(format!("{}: a different picture is already there ({e})", p.id));
                    }
                }
            }
        }
        match stage(&dest, p.to_pretty().as_bytes()).and_then(|t| t.persist_noclobber(&dest).map_err(|e| e.to_string())) {
            Ok(_) => created.push(dest.clone()),
            Err(e) => {
                undo(&created);
                return Err(format!("{}: {e}", p.id));
            }
        }
        docs.push(Doc::loaded(dest, p));
    }
    let first = store.premises.len();
    store.premises.extend(docs);
    Ok((first..store.premises.len()).collect())
}

// ---- a player's side: the mod's packages folder -----------------------------------------

/// What a person sees of a package before deciding about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Inspection {
    pub manifest: Manifest,
    pub properties: Vec<String>,
    pub doors: usize,
    pub transitions: usize,
    pub pictures: usize,
    /// Why the mod would refuse it; `None`: it would take it.
    pub refused: Option<String>,
    /// What the mod would leave out, and other things worth knowing.
    pub notes: Vec<String>,
}

/// Opens a package and says what the mod of this version would do with it.
/// (The mod decides for itself when the game starts; this is the same rule,
/// asked beforehand.)
pub fn inspect(bytes: &[u8], caps: &Table) -> Result<Inspection, String> {
    let pkg = open(bytes)?;
    let documents = properties_of(&pkg)?;
    let transitions = documents.iter().map(|(p, _)| p.transitions.len()).sum();
    let properties: Vec<String> = documents.into_iter().map(|(p, _)| p.id).collect();
    let doors = match pkg.find("doors/definitions.json") {
        Some(e) => serde_json::from_slice::<Value>(&e.data)
            .ok()
            .and_then(|v| v.get("doors").and_then(Value::as_array).map(Vec::len))
            .unwrap_or(0),
        None => 0,
    };
    let m = &pkg.manifest;
    let mut notes = Vec::new();
    // A delta carries only changes on top of a base; this version cannot resolve
    // and merge that base, so it is refused outright rather than mistaken for a
    // full package (which would silently drop everything the base holds).
    let mut refused = m.is_delta().then(|| {
        let (bid, bver) = m.base.clone().unwrap_or_default();
        format!("it is a delta package built on {bid} {bver}; this version of the mod applies only full packages")
    });
    if refused.is_none() {
        if !m.runtime.is_empty() && compare_versions(&caps.runtime, &m.runtime) == std::cmp::Ordering::Less {
            refused = Some(format!("needs version {} of the mod or newer; this is {}", m.runtime, caps.runtime));
        } else if !m.game_builds.is_empty() && !caps.builds.iter().any(|b| m.game_builds.contains(&b.id)) {
            refused = Some(format!("made for build {} of the game", m.game_builds.join(", ")));
        } else if let Some(why) = m.requires.iter().find_map(|need| caps.why_not(need)) {
            refused = Some(format!("it requires something this version of the mod cannot do: {why}"));
        }
    }
    if m.game_builds.is_empty() {
        notes.push("its creator did not check it against any build of the game".to_string());
    }
    if doors > 0 {
        if let Some(why) = caps.why_not("door.access") {
            notes.push(format!("the {doors} door plan(s) in it are not applied: {why}"));
        }
    }
    if transitions > 0 {
        notes.push(transition_note(transitions, caps));
    }
    for (path, need) in [("vehicles/presets.json", "vehicle.customize"), ("commerce/tuning.json", "tuning.listing")] {
        if pkg.find(path).is_some() {
            let why = caps.why_not(need).unwrap_or_else(|| format!("{need} is not implemented in this version of the mod"));
            notes.push(format!("{path} is not applied: {why}"));
        }
    }
    Ok(Inspection {
        pictures: pkg.entries.iter().filter(|e| e.path.starts_with("photography/")).count(),
        manifest: pkg.manifest,
        properties,
        doors,
        transitions,
        refused,
        notes,
    })
}

/// "1.2.3"-like versions; parts that are missing count as 0.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> Vec<u64> {
        let mut v: Vec<u64> = s
            .split('.')
            .take(4)
            .map(|p| p.chars().take_while(char::is_ascii_digit).take(9).collect::<String>().parse().unwrap_or(0))
            .collect();
        v.resize(4, 0);
        v
    };
    parts(a).cmp(&parts(b))
}

/// Where the mod looks for packages.
pub fn packages_dir(mod_folder: &Path) -> std::path::PathBuf {
    mod_folder.join("packages")
}

/// Puts a package where the mod reads it at the next start of the game: a
/// copy named after the package's id. Refuses one the mod would refuse, and
/// one whose id is installed already (in another version: remove that first).
pub fn install(mod_folder: &Path, file: &Path, caps: &Table) -> Result<Inspection, String> {
    let bytes = read(file, MAX_FILE)?;
    let seen = inspect(&bytes, caps)?;
    if let Some(why) = &seen.refused {
        return Err(format!("The mod would refuse this package: {why}"));
    }
    let dir = packages_dir(mod_folder);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for other in installed(mod_folder) {
        if other.id == seen.manifest.id {
            return Err(format!(
                "Package {} is installed already (version {}, file {}). Remove it first to put in another version.",
                other.id, other.version, other.file
            ));
        }
    }
    let dest = dir.join(format!("{}.{EXT}", seen.manifest.id));
    stage(&dest, &bytes)?.persist_noclobber(&dest).map_err(|e| e.to_string())?;
    Ok(seen)
}

/// Where pre-patch snapshots are kept so a delta can be rolled back. A dot-folder
/// so the package scan (which lists files, not folders) never treats it as one.
fn rollback_dir(mod_folder: &Path) -> std::path::PathBuf {
    packages_dir(mod_folder).join(".rollback")
}

/// Applies a **delta** to the base it patches, already installed and switched on,
/// replacing the base atomically and keeping the previous bytes as a rollback
/// snapshot. Resolves the base by id, checks the exact version it patches, merges
/// (see [`apply_delta`]), and refuses what the mod itself would refuse. It is
/// transactional: nothing is changed unless the whole operation can be done, and
/// a failed replace leaves the base as it was.
pub fn install_delta(mod_folder: &Path, file: &Path, caps: &Table) -> Result<Inspection, String> {
    let delta_bytes = read(file, MAX_FILE)?;
    let delta = open(&delta_bytes)?;
    let Some((bid, bver)) = delta.manifest.base.clone() else {
        return Err("This is not a delta package; use the ordinary install for a full package".into());
    };
    // Resolve the installed base. A delta patches an enabled, readable base at the
    // exact version it was built from — anything else is a conflict, said plainly.
    let (base_path, base_found) = file_of(mod_folder, &bid)?;
    if base_found.disabled {
        return Err(format!("The base package {bid} is switched off; switch it on before applying a delta"));
    }
    if !base_found.problem.is_empty() {
        return Err(format!("The base package {bid} could not be read: {}", base_found.problem));
    }
    if base_found.version != bver {
        return Err(format!(
            "This delta patches {bid} version {bver}, but the installed one is version {}",
            base_found.version
        ));
    }
    let base_bytes = read(&base_path, MAX_FILE)?;
    let base = open(&base_bytes)?;
    let merged = apply_delta(&base, &delta)?;
    let seen = inspect(&merged, caps)?;
    if let Some(why) = &seen.refused {
        return Err(format!("The merged package would be refused: {why}"));
    }
    // Save the base for rollback first; only then replace it. A failed replace is
    // an atomic rename that did not happen, so the base is untouched.
    let snaps = rollback_dir(mod_folder);
    fs::create_dir_all(&snaps).map_err(|e| e.to_string())?;
    let snap = snaps.join(format!("{bid}.{EXT}"));
    stage(&snap, &base_bytes)?.persist(&snap).map_err(|e| e.to_string())?;
    match stage(&base_path, &merged).and_then(|t| t.persist(&base_path).map_err(|e| e.to_string())) {
        Ok(_) => Ok(seen),
        Err(e) => {
            let _ = fs::remove_file(&snap);
            Err(format!("Applying the delta failed; nothing was changed: {e}"))
        }
    }
}

/// Puts a package back to the bytes saved before the last delta was applied, and
/// forgets the snapshot. Fails when there is nothing to roll back to.
pub fn rollback_delta(mod_folder: &Path, id: &str) -> Result<String, String> {
    let snap = rollback_dir(mod_folder).join(format!("{id}.{EXT}"));
    if !snap.is_file() {
        return Err(format!("No rollback is kept for {id}"));
    }
    let bytes = read(&snap, MAX_FILE)?;
    open(&bytes)?; // the snapshot must still be a valid package
    let (base_path, _) = file_of(mod_folder, id)?;
    stage(&base_path, &bytes)?.persist(&base_path).map_err(|e| e.to_string())?;
    fs::remove_file(&snap).map_err(|e| e.to_string())?;
    Ok(base_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
}

/// True when a package has a rollback snapshot waiting (a delta was applied to it
/// and not yet rolled back or removed).
pub fn has_rollback(mod_folder: &Path, id: &str) -> bool {
    rollback_dir(mod_folder).join(format!("{id}.{EXT}")).is_file()
}

/// One package file in the mod's folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub file: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub creator: String,
    pub disabled: bool,
    /// Why it could not be opened; empty when it could.
    pub problem: String,
}

/// The packages in the mod's folder, switched-off ones included, by file name.
pub fn installed(mod_folder: &Path) -> Vec<Installed> {
    let mut out = Vec::new();
    let dir = packages_dir(mod_folder);
    for (folder, disabled) in [(dir.clone(), false), (dir.join("disabled"), true)] {
        let mut files: Vec<_> = fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_package_path(p))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let file = if disabled { format!("disabled/{name}") } else { name };
            match read(&path, MAX_FILE).and_then(|b| open(&b)) {
                Ok(pkg) => out.push(Installed {
                    file,
                    id: pkg.manifest.id,
                    name: pkg.manifest.name,
                    version: pkg.manifest.version,
                    creator: pkg.manifest.creator,
                    disabled,
                    problem: String::new(),
                }),
                Err(e) => out.push(Installed {
                    file,
                    id: String::new(),
                    name: String::new(),
                    version: String::new(),
                    creator: String::new(),
                    disabled,
                    problem: e,
                }),
            }
        }
    }
    out
}

fn file_of(mod_folder: &Path, id: &str) -> Result<(std::path::PathBuf, Installed), String> {
    let found: Vec<Installed> = installed(mod_folder).into_iter().filter(|p| p.id == id).collect();
    match found.as_slice() {
        [] => Err(format!("No package with the id {id} is in {}", packages_dir(mod_folder).display())),
        [one] => Ok((packages_dir(mod_folder).join(one.file.replace('/', std::path::MAIN_SEPARATOR_STR)), one.clone())),
        many => Err(format!(
            "{} files hold the package {id}: {}. Remove the extra ones by hand.",
            many.len(),
            many.iter().map(|p| p.file.as_str()).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// Takes a package out of the mod's folder. Its listings are gone at the next
/// start of the game; what the player bought stays in the ownership record,
/// so putting the package back gives the property back and never charges again.
pub fn remove(mod_folder: &Path, id: &str) -> Result<String, String> {
    let (path, found) = file_of(mod_folder, id)?;
    fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    // A package that is gone has nothing to roll back to.
    let _ = fs::remove_file(rollback_dir(mod_folder).join(format!("{id}.{EXT}")));
    Ok(found.file)
}

/// Switches a package off (moves it into `packages\disabled`) or on again.
pub fn set_enabled(mod_folder: &Path, id: &str, enabled: bool) -> Result<String, String> {
    let (path, found) = file_of(mod_folder, id)?;
    if found.disabled != enabled {
        return Ok(found.file); // already as asked
    }
    let dir = packages_dir(mod_folder);
    let target_dir = if enabled { dir } else { dir.join("disabled") };
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let dest = target_dir.join(path.file_name().ok_or("a package file without a name")?);
    if dest.exists() {
        return Err(format!("{} is already there", dest.display()));
    }
    fs::rename(&path, &dest).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
}

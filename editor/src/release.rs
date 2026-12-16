//! A release: a folder with everything a player needs, `release.json` with the
//! hash of every file in it, and the same as one zip.
//!
//! ```text
//! MapMaster-<version>-win64\
//!   MapMasterSetup.exe   puts the rest where it belongs
//!   VodkaEdit.exe        MapMaster Studio
//!   runtime\mods\        MapMaster Runtime as it goes beside the layer's program
//!   sdk\                 headers and the capability table for makers of mods
//!   docs\                what players and creators need to read
//!   release.json
//! ```
//!
//! Only files named here may be in it, and the zip is the same, byte for byte,
//! whenever the files are.

use crate::txn::{self, at, is_inside};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MANIFEST: &str = "release.json";
pub const STUDIO: &str = "VodkaEdit.exe";
pub const SETUP: &str = "MapMasterSetup.exe";
/// What the Runtime's files are under in a release.
pub const RUNTIME: &str = "runtime/mods/";
/// The licence is the owner's decision and still open. The release says so.
pub const LICENCE: &str = "LICENCE-NOTICE.txt";

const CAPABILITIES: &str = "sdk/data/capabilities.json";
const LARGEST: u64 = 64 << 20;
const DOCS: [&str; 7] = ["RELEASE_NOTES.md", "INSTALL.md", "CAPABILITY_MATRIX.md", "EDITOR.md", "RUNTIME.md", "MODDING.md", "KNOWN_LIMITATIONS.md"];
/// How the mod is used in the game, and how it is copied in by hand.
const MOD_README: &str = "runtime/CITAJ-MA.txt";

/// What has to be there for a release to be one.
const NEEDED: [&str; 9] = [
    SETUP,
    STUDIO,
    LICENCE,
    "THIRD-PARTY.txt",
    "docs/INSTALL.md",
    "runtime/mods/VodkaShop.dll",
    "runtime/mods/VodkaShop/shop.json",
    "runtime/mods/VodkaShop/catalog.json",
    CAPABILITIES,
];

/// The game builds the Runtime was made for: its own id of the build, how many
/// bytes the game's program has, and the name people know it by.
const GAME_BUILDS: [(&str, u64, &str); 1] = [("b99f876b74d4a77f", 120_181_760, "1.0.2.1")];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GameBuild {
    pub id: String,
    pub program_bytes: u64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct File {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parts {
    pub studio: String,
    pub runtime: String,
    pub sdk: String,
}

/// `release.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub product: String,
    pub version: String,
    /// The commit it was built from.
    pub commit: String,
    pub parts: Parts,
    pub game_builds: Vec<GameBuild>,
    pub licence: String,
    /// Every file but this one, by name.
    pub files: Vec<File>,
}

/// Whether a release may hold a file of this name.
pub fn is_expected(path: &str) -> bool {
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'));
    let named = |s: &str, end: &str| s.strip_suffix(end).is_some_and(plain);
    if matches!(path, SETUP | STUDIO | LICENCE | "THIRD-PARTY.txt" | CAPABILITIES | MOD_README) {
        return true;
    }
    if let Some(p) = path.strip_prefix("docs/") {
        return DOCS.contains(&p);
    }
    if let Some(p) = path.strip_prefix("sdk/include/vmod/") {
        return named(p, ".h");
    }
    let Some(p) = path.strip_prefix(RUNTIME) else { return false };
    if p == "VodkaShop.dll" {
        return true;
    }
    let Some(p) = p.strip_prefix("VodkaShop/") else { return false };
    match p.split_once('/') {
        None => matches!(p, "shop.json" | "catalog.json" | "theme.json"),
        Some(("builds", f)) => f.strip_suffix(".json").is_some_and(|id| id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit())),
        Some(("images", f)) => named(f, ".png"),
        _ => false,
    }
}

/// Compares versions such as "0.10.2"; what follows a "-" does not count.
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| -> Vec<u64> {
        let mut p: Vec<u64> = v.split('-').next().unwrap_or("").split('.').map(|n| n.parse().unwrap_or(0)).collect();
        p.resize(p.len().max(4), 0);
        p
    };
    parts(a).cmp(&parts(b))
}

/// The files under `dir`, by their paths with forward slashes, in order.
fn files_in(dir: &Path) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, before: &str, out: &mut Vec<String>) -> Result<(), String> {
        let say = |e: io::Error| format!("{}: {e}", dir.display());
        for e in fs::read_dir(dir).map_err(say)? {
            let e = e.map_err(say)?;
            let name = e.file_name().into_string().map_err(|n| format!("{}: a name that is no text: {n:?}", dir.display()))?;
            let path = format!("{before}{name}");
            let kind = e.file_type().map_err(say)?;
            if kind.is_dir() {
                walk(&e.path(), &format!("{path}/"), out)?;
            } else if kind.is_file() {
                out.push(path);
            } else {
                return Err(format!("{path} is a link, not a file"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// A folder with a `release.json` in it.
#[derive(Clone)]
pub struct Release {
    pub dir: PathBuf,
    pub manifest: Manifest,
}

impl Release {
    pub fn open(dir: &Path) -> Result<Release, String> {
        let path = dir.join(MANIFEST);
        let text = fs::read(&path).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => {
                format!("There is no {MANIFEST} in {}. Unpack the whole zip and start {SETUP} from the folder that comes out.", dir.display())
            }
            _ => format!("{}: {e}", path.display()),
        })?;
        let manifest: Manifest = serde_json::from_slice(&text).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
        if manifest.format != 1 {
            return Err(format!("{} is of a newer kind (format {}); use its own {SETUP}.", path.display(), manifest.format));
        }
        if let Some(f) = manifest.files.iter().find(|f| !is_inside(&f.path) || !is_expected(&f.path)) {
            return Err(format!("{} names a file that does not belong in a release: {}", path.display(), f.path));
        }
        Ok(Release { dir: dir.to_path_buf(), manifest })
    }

    /// The content of a file, when it is the one the manifest means.
    pub fn read(&self, f: &File) -> Result<Vec<u8>, String> {
        let path = at(&self.dir, &f.path);
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if txn::sha256(&bytes) != f.sha256 {
            return Err(format!("{} is not as it was released (its SHA-256 differs)", path.display()));
        }
        Ok(bytes)
    }

    /// Files that are missing or not as they were released.
    pub fn damaged(&self) -> Vec<String> {
        self.manifest.files.iter().filter(|f| self.read(f).is_err()).map(|f| f.path.clone()).collect()
    }
}

/// Writes `release.json` into `dir` and all of it into `zip`. Refuses a file it
/// does not expect. Returns the manifest.
pub fn pack(dir: &Path, zip: &Path, commit: &str) -> Result<Manifest, String> {
    let mut files = Vec::new();
    for path in files_in(dir)?.into_iter().filter(|p| p != MANIFEST) {
        if !is_expected(&path) {
            return Err(format!("{path} is not a file a release may hold"));
        }
        let data = fs::read(at(dir, &path)).map_err(|e| format!("{path}: {e}"))?;
        if data.is_empty() || data.len() as u64 > LARGEST {
            return Err(format!("{path} has {} bytes", data.len()));
        }
        files.push(File { path, bytes: data.len() as u64, sha256: txn::sha256(&data) });
    }
    if let Some(missing) = NEEDED.iter().find(|n| !files.iter().any(|f| f.path == **n)) {
        return Err(format!("{missing} is missing"));
    }
    let caps: serde_json::Value = fs::read(at(dir, CAPABILITIES))
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_slice(&t).map_err(|e| e.to_string()))
        .map_err(|e| format!("{CAPABILITIES}: {e}"))?;
    let runtime = caps["runtime"].as_str().ok_or(format!("{CAPABILITIES} names no version of the Runtime"))?.to_string();
    let game_builds: Vec<GameBuild> = GAME_BUILDS.iter().map(|(id, n, name)| GameBuild { id: (*id).into(), program_bytes: *n, name: (*name).into() }).collect();
    if let Some(b) = game_builds.iter().find(|b| !files.iter().any(|f| f.path == format!("{RUNTIME}VodkaShop/builds/{}.json", b.id))) {
        return Err(format!("the Runtime has no data for the game build {}", b.id));
    }
    let manifest = Manifest {
        format: 1,
        product: "MapMaster GTA".into(),
        version: VERSION.into(),
        commit: commit.into(),
        parts: Parts { studio: VERSION.into(), sdk: runtime.clone(), runtime },
        game_builds,
        licence: format!("Not decided yet; see {LICENCE}"),
        files,
    };
    let mut text = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    text.push(b'\n');
    fs::write(dir.join(MANIFEST), &text).map_err(|e| format!("{MANIFEST}: {e}"))?;

    let top = zip.file_stem().and_then(|s| s.to_str()).ok_or("the zip needs a name")?;
    let mut out = Zip::default();
    for path in files_in(dir)? {
        let data = fs::read(at(dir, &path)).map_err(|e| format!("{path}: {e}"))?;
        out.add(&format!("{top}/{path}"), &data).map_err(|e| format!("{path}: {e}"))?;
    }
    fs::write(zip, out.finish()).map_err(|e| format!("{}: {e}", zip.display()))?;
    Ok(manifest)
}

/// Writes a zip whose bytes depend on nothing but names and contents: every
/// file has the same date, and no field says where or when it was made.
#[derive(Default)]
struct Zip {
    out: Vec<u8>,
    directory: Vec<u8>,
    files: u16,
}

impl Zip {
    fn add(&mut self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        deflate.write_all(data)?;
        let packed = deflate.finish()?;
        let mut crc = flate2::Crc::new();
        crc.update(data);
        // From "version needed" to "extra length": the same in both places.
        let mut common = Vec::new();
        for v in [20u16, 0, 8, 0, 0x21] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc.sum(), packed.len() as u32, data.len() as u32] {
            common.extend(v.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());

        let start = self.out.len() as u32;
        self.out.extend(b"PK\x03\x04");
        self.out.extend(&common);
        self.out.extend(name.as_bytes());
        self.out.extend(packed);

        self.directory.extend(b"PK\x01\x02\x14\x00");
        self.directory.extend(&common);
        self.directory.extend([0; 10]); // no comment, first disk, no attributes
        self.directory.extend(start.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.files += 1;
        Ok(())
    }

    fn finish(mut self) -> Vec<u8> {
        let (start, size) = (self.out.len() as u32, self.directory.len() as u32);
        self.out.extend(&self.directory);
        self.out.extend(b"PK\x05\x06\0\0\0\0");
        self.out.extend([self.files.to_le_bytes(), self.files.to_le_bytes()].concat());
        self.out.extend(size.to_le_bytes());
        self.out.extend(start.to_le_bytes());
        self.out.extend([0, 0]);
        self.out
    }
}

pub mod testing {
    //! A small made-up release.
    use super::*;

    pub fn put(dir: &Path, path: &str, data: &[u8]) {
        let p = at(dir, path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }

    /// Everything a release needs, every file with `mark` in it.
    pub fn files(dir: &Path, mark: &str) {
        for p in NEEDED.into_iter().chain([
            "runtime/mods/VodkaShop/theme.json",
            "runtime/mods/VodkaShop/images/sedan.png",
            "runtime/mods/VodkaShop/builds/b99f876b74d4a77f.json",
            "sdk/include/vmod/call.h",
            "docs/EDITOR.md",
            "docs/RELEASE_NOTES.md",
        ]) {
            put(dir, p, format!("{p} of {mark}").as_bytes());
        }
        put(dir, CAPABILITIES, br#"{"runtime": "0.2.0"}"#);
    }

    /// The same, packed, and then said to be of `version` for a game whose
    /// program has `program_bytes`.
    pub fn release(dir: &Path, mark: &str, version: &str, program_bytes: u64) -> Release {
        files(dir, mark);
        let mut m = pack(dir, &dir.with_extension("zip"), "0000000").unwrap();
        m.version = version.into();
        m.parts.runtime = version.into();
        m.game_builds[0].program_bytes = program_bytes;
        fs::write(dir.join(MANIFEST), serde_json::to_vec(&m).unwrap()).unwrap();
        Release::open(dir).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn only_what_is_named_may_be_in_a_release() {
        for p in NEEDED {
            assert!(is_expected(p), "{p}");
        }
        for p in [
            "gamefiles-world.exe",
            "runtime/mods/VodkaProbe.dll",
            "runtime/mods/VodkaShop/saves/ownership.json",
            "runtime/mods/VodkaShop/packages/a.mmgta",
            "runtime/mods/VodkaShop/images/premises-1.jpg",
            "runtime/mods/VodkaShop/builds/notes.json",
            "docs/PROGRESS.md",
            "sdk/src/proc.cpp",
            "sdk/include/vmod/../x.h",
            "levels.rpf",
            "LICENSE",
            "",
        ] {
            assert!(!is_expected(p), "{p}");
        }
        let d = tempfile::tempdir().unwrap();
        files(d.path(), "a");
        let zip = d.path().with_extension("zip");
        put(d.path(), "gamefiles-world.exe", b"x");
        assert!(pack(d.path(), &zip, "c").unwrap_err().contains("gamefiles-world.exe"));
        fs::remove_file(d.path().join("gamefiles-world.exe")).unwrap();
        fs::remove_file(d.path().join(STUDIO)).unwrap();
        assert!(pack(d.path(), &zip, "c").unwrap_err().contains("is missing"));
        assert!(!zip.exists(), "nothing is written before everything is checked");
    }

    #[test]
    fn the_same_files_give_the_same_zip() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        files(&a, "one");
        files(&b, "one");
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        fs::File::options().write(true).open(b.join(STUDIO)).unwrap().set_modified(old).unwrap();
        let (x, y) = (a.join("../x/R.zip"), b.join("../y/R.zip"));
        fs::create_dir_all(d.path().join("x")).unwrap();
        fs::create_dir_all(d.path().join("y")).unwrap();
        let m = pack(&a, &x, "c").unwrap();
        pack(&b, &y, "c").unwrap();
        // Packing again takes the manifest that is there for what it is.
        pack(&a, &x, "c").unwrap();
        assert_eq!(fs::read(&x).unwrap(), fs::read(&y).unwrap());
        assert_eq!((m.version.as_str(), m.parts.runtime.as_str()), (VERSION, "0.2.0"));
        assert!(m.files.windows(2).all(|w| w[0].path < w[1].path));

        // And the zip is one, with every file whole.
        let z = fs::read(&x).unwrap();
        let mut at = 0;
        let mut names = Vec::new();
        while z[at..].starts_with(b"PK\x03\x04") {
            let u32_at = |i: usize| u32::from_le_bytes(z[at + i..at + i + 4].try_into().unwrap()) as usize;
            let (packed, len, name) = (u32_at(18), u32_at(22), u16::from_le_bytes([z[at + 26], z[at + 27]]) as usize);
            let name_of = String::from_utf8(z[at + 30..at + 30 + name].to_vec()).unwrap();
            let mut data = Vec::new();
            io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&z[at + 30 + name..at + 30 + name + packed]), &mut data).unwrap();
            assert_eq!(data.len(), len);
            assert_eq!(data, fs::read(txn::at(&a, name_of.strip_prefix("R/").unwrap())).unwrap());
            names.push(name_of);
            at += 30 + name + packed;
        }
        assert_eq!(names.len(), m.files.len() + 1);
    }

    #[test]
    fn a_damaged_release_is_seen() {
        let d = tempfile::tempdir().unwrap();
        let r = release(d.path(), "a", "0.1.0", 10);
        assert!(r.damaged().is_empty());
        put(d.path(), STUDIO, b"something else");
        fs::remove_file(d.path().join("docs/INSTALL.md")).unwrap();
        assert_eq!(r.damaged(), [STUDIO, "docs/INSTALL.md"]);
        let mut m = r.manifest.clone();
        m.files[0].path = "../outside.txt".into();
        fs::write(d.path().join(MANIFEST), serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(Release::open(d.path()).err().unwrap().contains("does not belong"));
    }

    #[test]
    fn the_builds_are_those_the_parts_know() {
        use crate::gamedetect::{profile_for, BuildId};
        let caps = crate::capability::Table::built_in();
        for (id, bytes, _) in GAME_BUILDS {
            assert!(caps.builds.iter().any(|b| b.id == id), "{id}");
            assert!(profile_for(&BuildId { exe_len: bytes, label: String::new() }).supported, "{bytes}");
        }
        assert_eq!(caps.builds.len(), GAME_BUILDS.len());
    }

    #[test]
    fn versions_are_numbers() {
        use std::cmp::Ordering::*;
        for (a, b, o) in [("0.10.0", "0.9.9", Greater), ("1.0", "1.0.0", Equal), ("0.1.0-dev", "0.1.0", Equal), ("0.1.1", "0.2", Less)] {
            assert_eq!(compare(a, b), o, "{a} {b}");
        }
    }
}

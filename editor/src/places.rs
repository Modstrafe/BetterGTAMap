//! Where things are on this computer: the layer that runs the game, its `mods`
//! folder, the mod's own folder in it, and what is running.
//!
//! Only names of files are looked at. Nothing is opened, and no place of any
//! particular computer is written here.

use std::path::{Path, PathBuf};

/// The programs that run the game and load the mods.
pub const LAYERS: [&str; 2] = ["vodka.exe", "larp.exe"];
/// The mod's library in the `mods` folder, and its own folder beside it.
pub const MOD_DLL: &str = "VodkaShop.dll";
pub const MOD_FOLDER: &str = "VodkaShop";
/// Override: look for the layer in these folders only (separated as in PATH).
pub const SEARCH_ENV: &str = "MAPMASTER_SEARCH";
/// What an installed copy of the Studio knows about itself (see `setup`).
pub const RECORD: &str = "install.json";

/// The folders whose subfolders may hold the layer: the fixed drives, the usual
/// folders for programs on them, and where people unpack what they downloaded.
pub fn search_roots() -> Vec<PathBuf> {
    if let Some(list) = std::env::var_os(SEARCH_ENV) {
        return std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()).collect();
    }
    let mut out = Vec::new();
    for drive in fixed_drives() {
        for inner in ["", "Games", "Program Files"] {
            out.push(if inner.is_empty() { drive.clone() } else { drive.join(inner) });
        }
    }
    out.extend([dirs::desktop_dir(), dirs::download_dir(), dirs::document_dir()].into_iter().flatten());
    out
}

/// Drives that are part of the computer. A network drive that does not answer
/// would hold the search up.
#[cfg(windows)]
fn fixed_drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3;
    (b'A'..=b'Z')
        .map(|d| format!("{}:\\", d as char))
        .filter(|d| {
            let wide: Vec<u16> = d.encode_utf16().chain([0]).collect();
            // SAFETY: a string that ends in a zero, only read.
            unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
        })
        .map(PathBuf::from)
        .collect()
}

#[cfg(not(windows))]
fn fixed_drives() -> Vec<PathBuf> {
    vec![PathBuf::from("/")]
}

fn is_layer(dir: &Path) -> bool {
    LAYERS.iter().any(|l| dir.join(l).is_file())
}

/// The folders with a layer in them, among `roots` and what is right inside them.
pub fn layers(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in roots {
        let inner = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_file())).map(|e| e.path());
        for dir in std::iter::once(root.clone()).chain(inner) {
            if is_layer(&dir) && !out.contains(&dir) {
                out.push(dir);
            }
        }
    }
    out
}

/// The `mods` folder meant by a picked one: the layer's folder, the `mods`
/// folder itself, or the mod's folder in it. `None` for anything else.
pub fn mods_of(picked: &Path) -> Option<PathBuf> {
    if is_layer(picked) {
        return Some(picked.join("mods"));
    }
    let named = |p: &Path, name: &str| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name));
    if named(picked, MOD_FOLDER) && picked.parent().is_some_and(|p| named(p, "mods") || p.join(MOD_DLL).is_file()) {
        return picked.parent().map(Path::to_path_buf);
    }
    (picked.join(MOD_DLL).is_file() || named(picked, "mods")).then(|| picked.to_path_buf())
}

/// The folder of the mod meant by a picked one; what `folder::resolve` does,
/// and the same for a `mods` folder in which the mod has not run yet.
pub fn mod_folder_of(picked: &Path) -> PathBuf {
    let r = crate::folder::resolve(picked);
    if r.moved || picked.join("shop.json").is_file() || picked.join("packages").is_dir() {
        return r.folder;
    }
    mods_of(picked).map_or_else(|| picked.to_path_buf(), |m| m.join(MOD_FOLDER))
}

/// The mod's folder where this copy of the Studio was installed with a Runtime.
pub fn installed_mod_folder(program_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read(program_dir.join(RECORD)).ok()?;
    let doc: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let mods = PathBuf::from(doc.get("mods")?.as_str()?);
    Some(mods.join(MOD_FOLDER)).filter(|p| p.is_dir())
}

/// Every folder of the mod that can be found, the likeliest first.
pub fn mod_folders(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let own = std::env::current_exe().ok().and_then(|e| installed_mod_folder(e.parent()?));
    let found = layers(roots).into_iter().map(|l| l.join("mods").join(MOD_FOLDER)).filter(|p| p.is_dir());
    for p in own.into_iter().chain(found) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "").unwrap();
    }

    #[test]
    fn the_mod_is_found_by_the_layer_beside_it() {
        let d = tempfile::tempdir().unwrap();
        let at = |p: &str| d.path().join(p);
        touch(&at("drive/vodka/vodka.exe"));
        fs::create_dir_all(at("drive/vodka/mods/VodkaShop")).unwrap();
        touch(&at("drive/other/larp.exe"));
        touch(&at("drive/deep/er/vodka.exe"));
        touch(&at("drive/vodka.exe.txt"));
        let roots = [at("drive"), at("not there")];
        let mut found = layers(&roots);
        found.sort();
        assert_eq!(found, [at("drive/other"), at("drive/vodka")], "one level down and no more");
        assert_eq!(mod_folders(&roots), [at("drive/vodka/mods/VodkaShop")], "the mod is not in the other one");
        assert_eq!(layers(&[at("drive/vodka")]), [at("drive/vodka")]);
    }

    #[test]
    fn any_of_the_folders_may_be_picked() {
        let d = tempfile::tempdir().unwrap();
        let at = |p: &str| d.path().join(p);
        touch(&at("layer/vodka.exe"));
        let mods = at("layer").join("mods");
        assert_eq!(mods_of(&at("layer")), Some(mods.clone()));
        assert_eq!(mods_of(&mods), Some(mods.clone()));
        assert_eq!(mods_of(&mods.join("VodkaShop")), Some(mods.clone()));
        assert_eq!(mods_of(&at("layer").join("data")), None);
        touch(&at("plugins/VodkaShop.dll"));
        assert_eq!(mods_of(&at("plugins")), Some(at("plugins")));

        assert_eq!(mod_folder_of(&at("layer")), mods.join("VodkaShop"));
        assert_eq!(mod_folder_of(&at("elsewhere")), at("elsewhere"), "any folder may be used for trying things out");
        touch(&at("layer/mods/VodkaShop/shop.json"));
        for p in [at("layer"), mods.clone(), mods.join("VodkaShop")] {
            assert_eq!(mod_folder_of(&p), mods.join("VodkaShop"));
        }
    }

    #[test]
    fn an_installed_studio_knows_where_its_runtime_is() {
        let d = tempfile::tempdir().unwrap();
        let mods = d.path().join("mods");
        fs::create_dir_all(mods.join("VodkaShop")).unwrap();
        assert_eq!(installed_mod_folder(d.path()), None);
        fs::write(d.path().join(RECORD), serde_json::json!({"mods": mods}).to_string()).unwrap();
        assert_eq!(installed_mod_folder(d.path()), Some(mods.join("VodkaShop")));
        fs::write(d.path().join(RECORD), "{").unwrap();
        assert_eq!(installed_mod_folder(d.path()), None);
    }
}

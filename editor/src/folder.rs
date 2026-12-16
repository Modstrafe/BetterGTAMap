//! Finding the mod folder in what the user picked: people often pick the
//! game's folder (with `mods\VodkaShop` inside) instead of the mod's.

use std::path::{Path, PathBuf};

/// The folder to open for `picked`, and whether it differs from `picked`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub folder: PathBuf,
    /// The mod folder was found inside the picked one.
    pub moved: bool,
}

/// Where the mod folder may sit inside a picked folder, in this order.
pub const INSIDE: [&str; 2] = ["mods\\VodkaShop", "VodkaShop"];

/// Resolves `picked` with `exists` telling whether a path exists. A folder
/// with `premises` or `shop.json` is a mod folder; otherwise the first of
/// [`INSIDE`] that holds a `shop.json` is used; otherwise `picked`.
pub fn resolve_with(picked: &Path, exists: impl Fn(&Path) -> bool) -> Resolved {
    let same = Resolved { folder: picked.to_path_buf(), moved: false };
    if exists(&picked.join("premises")) || exists(&picked.join("shop.json")) {
        return same;
    }
    for inner in INSIDE {
        let mut cand = picked.to_path_buf();
        for part in inner.split('\\') {
            cand.push(part);
        }
        if exists(&cand.join("shop.json")) {
            return Resolved { folder: cand, moved: true };
        }
    }
    same
}

/// [`resolve_with`] on the real disk.
pub fn resolve(picked: &Path) -> Resolved {
    resolve_with(picked, |p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn fake(paths: &[&str]) -> impl Fn(&Path) -> bool {
        let set: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
        move |p: &Path| set.contains(p)
    }

    #[test]
    fn the_game_folder_leads_to_the_mod_inside() {
        let game = Path::new("D:\\Games\\layer");
        let r = resolve_with(game, fake(&["D:\\Games\\layer\\mods\\VodkaShop\\shop.json"]));
        assert_eq!(r, Resolved { folder: PathBuf::from("D:\\Games\\layer\\mods\\VodkaShop"), moved: true });
        // The mods folder itself: VodkaShop is right inside.
        let mods = Path::new("D:\\Games\\layer\\mods");
        let r = resolve_with(mods, fake(&["D:\\Games\\layer\\mods\\VodkaShop\\shop.json"]));
        assert_eq!(r.folder, PathBuf::from("D:\\Games\\layer\\mods\\VodkaShop"));
        assert!(r.moved);
    }

    #[test]
    fn a_mod_folder_stays_as_it_is() {
        let m = Path::new("D:\\Games\\layer\\mods\\VodkaShop");
        let r = resolve_with(m, fake(&["D:\\Games\\layer\\mods\\VodkaShop\\shop.json"]));
        assert_eq!(r, Resolved { folder: m.to_path_buf(), moved: false });
        // premises\ alone is enough, even with a VodkaShop inside.
        let t = Path::new("C:\\try");
        let r = resolve_with(t, fake(&["C:\\try\\premises", "C:\\try\\VodkaShop\\shop.json"]));
        assert!(!r.moved);
    }

    #[test]
    fn without_a_shop_json_inside_nothing_changes() {
        let game = Path::new("D:\\Games\\layer");
        // A VodkaShop folder without shop.json is not taken.
        let r = resolve_with(game, fake(&["D:\\Games\\layer\\mods\\VodkaShop", "D:\\Games\\layer\\mods\\VodkaShop\\premises"]));
        assert_eq!(r, Resolved { folder: game.to_path_buf(), moved: false });
        let r = resolve_with(game, fake(&[]));
        assert!(!r.moved);
    }

    #[test]
    fn on_the_real_disk() {
        let dir = std::env::temp_dir().join(format!("vodkaedit-folder-{}", std::process::id()));
        let inner = dir.join("mods").join("VodkaShop");
        std::fs::create_dir_all(&inner).unwrap();
        assert!(!resolve(&dir).moved);
        std::fs::write(inner.join("shop.json"), "{}").unwrap();
        let r = resolve(&dir);
        assert!(r.moved);
        assert_eq!(r.folder, inner);
        assert!(!resolve(&inner).moved);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

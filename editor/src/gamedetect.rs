//! Automatic discovery of the local GTA VI installation, its build, and the
//! MapMaster asset cache — so MapMaster Studio loads an authentic world without
//! the user typing paths, setting environment variables, or running CLI steps.
//!
//! Detection only LOCATES files on disk. It never opens or reads a game archive
//! (that is the separate, git-ignored reader's job, run with the owner's keys)
//! and never needs the game's keys. A found [`GameInstall`] is just the paths
//! plus a cheap [`BuildId`] used to key — and invalidate — the asset cache.

use std::path::{Path, PathBuf};

/// The game program whose presence marks a GTA VI `game` folder.
pub const GAME_EXE: &str = "game_scarlett_master.exe";
/// The world archive that must sit beside it.
pub const GAME_LEVELS: &str = "levels.rpf";
/// Override: point straight at the `game` folder (skips the path search).
pub const GAME_DIR_ENV: &str = "VODKA_GAME_DIR";
/// Override: where the asset cache (indices, scenes) lives.
pub const CACHE_DIR_ENV: &str = "VODKA_CACHE_DIR";

/// A located, validated GTA VI installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameInstall {
    /// The `.../game` folder holding the program and archives.
    pub root: PathBuf,
    /// The game program (`game_scarlett_master.exe`).
    pub exe: PathBuf,
    /// The world archive (`levels.rpf`).
    pub levels: PathBuf,
    /// A cheap build discriminator (see [`BuildId`]).
    pub build: BuildId,
}

/// A cheap, reproducible identifier for the installed build. The program's byte
/// length distinguishes builds without reading or hashing the whole 120 MB exe;
/// a game update changes it, which invalidates a stale cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildId {
    /// Byte length of the game program.
    pub exe_len: u64,
    /// A short, filesystem-safe label, e.g. `scarlett-120181760`.
    pub label: String,
}

impl BuildId {
    /// Read the build id from a game program's metadata (no file contents read).
    pub fn of_exe(exe: &Path) -> std::io::Result<BuildId> {
        let len = std::fs::metadata(exe)?.len();
        Ok(BuildId { exe_len: len, label: format!("scarlett-{len}") })
    }
}

/// Validate one candidate `game` folder: it must hold both the program and the
/// world archive. Returns the install (with its build id) or `None`.
pub fn validate_install(root: &Path) -> Option<GameInstall> {
    let exe = root.join(GAME_EXE);
    let levels = root.join(GAME_LEVELS);
    if !exe.is_file() || !levels.is_file() {
        return None;
    }
    let build = BuildId::of_exe(&exe).ok()?;
    Some(GameInstall { root: root.to_path_buf(), exe, levels, build })
}

/// Candidate `game` folders to probe, most specific first: the explicit
/// override, then common launcher install locations across the machine's drives.
/// Pure path construction — nothing is read here.
pub fn candidate_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os(GAME_DIR_ENV) {
        out.push(PathBuf::from(dir));
    }
    // Common install layouts, relative to a drive root or library folder.
    const SUFFIXES: &[&str] = &[
        "Program Files/Rockstar Games/Grand Theft Auto VI/game",
        "Program Files/Steam/steamapps/common/Grand Theft Auto VI/game",
        "Program Files (x86)/Steam/steamapps/common/Grand Theft Auto VI/game",
        "Program Files/Epic Games/GTAVI/game",
        "SteamLibrary/steamapps/common/Grand Theft Auto VI/game",
        "Games/Grand Theft Auto VI/game",
        "Grand Theft Auto VI/game",
    ];
    // Probe each suffix on every plausible Windows drive letter, plus the POSIX
    // root for non-Windows hosts and tests.
    let mut prefixes: Vec<PathBuf> = Vec::new();
    for d in b'C'..=b'Z' {
        prefixes.push(PathBuf::from(format!("{}:/", d as char)));
    }
    prefixes.push(PathBuf::from("/"));
    for p in &prefixes {
        for s in SUFFIXES {
            out.push(p.join(s));
        }
    }
    out
}

/// Find the installed game: the first candidate root that validates. Returns
/// `None` when no install is found (the caller shows guidance, not an error).
pub fn detect_game() -> Option<GameInstall> {
    candidate_roots().iter().find_map(|r| validate_install(r))
}

/// The default extracted-region scene name inside a build's cache.
pub const DEFAULT_SCENE: &str = "region.mmscene";

/// The path of an already-extracted authentic region for the detected build, if
/// one exists in that build's (current, non-stale) cache — so the editor can
/// load the world automatically, with no env var or manual file. Read-only: it
/// never builds or invalidates anything.
pub fn auto_scene_path() -> Option<PathBuf> {
    let g = detect_game()?;
    let dir = cache_dir_for(&g.build);
    if !AssetCache::is_fresh_for(&dir, &g.build) {
        return None; // a stale cache belongs to another build; don't load it
    }
    let scene = dir.join(DEFAULT_SCENE);
    scene.is_file().then_some(scene)
}

// --- Reader bridge ----------------------------------------------------------

/// Override: an explicit path to the archive reader binary (`gamefiles-toc`).
pub const READER_ENV: &str = "VODKA_READER";

/// The reader binary's file name on this platform.
pub const fn reader_name() -> &'static str {
    if cfg!(windows) { "gamefiles-toc.exe" } else { "gamefiles-toc" }
}

/// Locate the archive reader (`gamefiles-toc`), the separate, git-ignored tool
/// that extracts a region into the cache with the owner's keys. The editor does
/// not depend on the reader crate (CI builds without it); it runs the binary as
/// an external process when present. Checks the `VODKA_READER` override first,
/// then conventional build locations relative to the working directory and to
/// the editor binary. Returns `None` when the reader is not installed.
pub fn locate_reader() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(READER_ENV) {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let name = reader_name();
    let mut roots: Vec<PathBuf> = vec![
        PathBuf::from("editor/gamefiles/target/release"),
        PathBuf::from("gamefiles/target/release"),
        PathBuf::from("../gamefiles/target/release"),
        PathBuf::from("editor/gamefiles/target/debug"),
        PathBuf::from("gamefiles/target/debug"),
    ];
    // Also look beside, and one package up from, the running editor binary.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.join("../../../gamefiles/target/release"));
            roots.push(dir.to_path_buf());
        }
    }
    roots.into_iter().map(|r| r.join(name)).find(|p| p.is_file())
}

/// Ensure an extracted region for the detected build exists in the cache,
/// running the reader if needed, and return its `.mmscene` path. A fresh cached
/// region is reused as-is (no re-extraction). The reader's own progress and
/// errors stream through to the console. `min_resolved` is the reader's density
/// threshold; `idx_dir`, when given, lets the reader resolve textures.
///
/// Returns a human-readable error when the game is not found, the reader is not
/// installed, or extraction fails or produces no scene.
pub fn ensure_region(min_resolved: usize, idx_dir: Option<&Path>) -> Result<PathBuf, String> {
    let game = detect_game().ok_or_else(|| {
        format!("no GTA VI install found; set {} to the game folder", GAME_DIR_ENV)
    })?;
    // Reuse a fresh cached region if one is already extracted.
    if let Some(p) = auto_scene_path() {
        return Ok(p);
    }
    // Make (and stamp) the cache, clearing any stale older-build cache first.
    let dir = cache_dir_for(&game.build);
    AssetCache::invalidate_if_stale(&dir, &game.build)
        .map_err(|e| format!("could not clear stale cache {}: {e}", dir.display()))?;
    let cache = AssetCache::open(&game.build)
        .map_err(|e| format!("could not open cache {}: {e}", dir.display()))?;
    let out = cache.artifact(DEFAULT_SCENE);

    let reader = locate_reader().ok_or_else(|| {
        format!(
            "archive reader ({}) not installed; set {} to its path",
            reader_name(),
            READER_ENV
        )
    })?;
    let mut cmd = std::process::Command::new(&reader);
    cmd.arg("region-scene")
        .arg(&game.exe)
        .arg(&game.levels)
        .arg(&out)
        .arg(min_resolved.to_string());
    if let Some(d) = idx_dir {
        cmd.arg(d);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("could not run reader {}: {e}", reader.display()))?;
    if !status.success() {
        return Err(format!("reader exited with {status} extracting a region"));
    }
    if !out.is_file() {
        return Err(format!(
            "reader produced no scene at {} (no qualifying region found)",
            out.display()
        ));
    }
    Ok(out)
}

// --- Build compatibility profiles (PROD-03) ---------------------------------

/// Capability flags gated per build, so a game update never makes the tool
/// silently misread an archive it was not validated against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Caps {
    /// The world archive layout (RPF9 + CMapData/type-2) is validated here.
    pub world_read: bool,
    /// The texture index / decode path is validated here.
    pub textures: bool,
}

/// What a build is known to support. An unrecognised build runs in a safe,
/// degraded mode (all caps off) rather than assuming a single hard-coded build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildProfile {
    pub label: String,
    /// A known, validated build (true) or an unrecognised one in safe mode.
    pub supported: bool,
    /// Human-readable status for the UI / `--detect`.
    pub note: String,
    pub caps: Caps,
}

/// Builds this product has been validated against (keyed by program byte length,
/// the same discriminator [`BuildId`] uses). Extend as new builds are verified.
const KNOWN_BUILDS: &[(u64, Caps, &str)] = &[(
    120181760,
    Caps { world_read: true, textures: false },
    "GTA VI (Scarlett master) — world read validated; main-world textures in progress",
)];

/// The compatibility profile for a build: a validated profile when the build is
/// recognised, else a safe degraded profile (detection and caching still work,
/// but world reading is gated off until the build is validated).
pub fn profile_for(build: &BuildId) -> BuildProfile {
    for (len, caps, note) in KNOWN_BUILDS {
        if *len == build.exe_len {
            return BuildProfile {
                label: build.label.clone(),
                supported: true,
                note: (*note).into(),
                caps: *caps,
            };
        }
    }
    BuildProfile {
        label: build.label.clone(),
        supported: false,
        note: "unrecognised build — safe mode (world reading gated until this build is validated)".into(),
        caps: Caps::default(),
    }
}

// --- Asset cache ------------------------------------------------------------

/// The asset cache for one build: where the per-build texture indices and
/// extracted scenes live, with a stamp that invalidates it when the build moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetCache {
    /// The cache directory for this build.
    pub dir: PathBuf,
    /// The build this cache belongs to.
    pub build: BuildId,
}

/// The root under which per-build caches are created: the `VODKA_CACHE_DIR`
/// override, else a `MapMaster/cache` folder in the user's local data dir, else
/// a `.mapmaster-cache` beside the current directory as a last resort.
pub fn cache_root() -> PathBuf {
    if let Some(dir) = std::env::var_os(CACHE_DIR_ENV) {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
    match base {
        Some(b) => b.join("MapMaster").join("cache"),
        None => PathBuf::from(".mapmaster-cache"),
    }
}

/// The directory a given build's cache uses (one per build label, so a game
/// update is a clean new cache and the old one is simply stale).
pub fn cache_dir_for(build: &BuildId) -> PathBuf {
    cache_root().join(&build.label)
}

/// The stamp file inside a cache dir that records which build it is for.
fn stamp_path(dir: &Path) -> PathBuf {
    dir.join("build.stamp")
}

// The cache lifecycle (open / invalidate / artifact) is the write side of
// detection; `--detect` only reads status, and the automatic-world-load path
// (which runs the reader into this cache) is the first caller. Kept here, with
// tests, so that wiring is a pure addition.
#[allow(dead_code)]
impl AssetCache {
    /// Open (creating it on disk) the cache for `build`, writing/refreshing its
    /// stamp. Returns an error only if the directory cannot be created.
    pub fn open(build: &BuildId) -> std::io::Result<AssetCache> {
        let dir = cache_dir_for(build);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(stamp_path(&dir), build.exe_len.to_string())?;
        Ok(AssetCache { dir, build: build.clone() })
    }

    /// Whether a cache directory's stamp matches `build` (i.e. its contents are
    /// current). A missing or mismatched stamp means the cache is stale.
    pub fn is_fresh_for(dir: &Path, build: &BuildId) -> bool {
        match std::fs::read_to_string(stamp_path(dir)) {
            Ok(s) => s.trim().parse::<u64>().ok() == Some(build.exe_len),
            Err(_) => false,
        }
    }

    /// Remove a cache directory whose stamp does not match `build`, so stale
    /// indices and scenes from an older build are not reused. A fresh or absent
    /// cache is left untouched. Returns whether anything was removed.
    pub fn invalidate_if_stale(dir: &Path, build: &BuildId) -> std::io::Result<bool> {
        if dir.exists() && !Self::is_fresh_for(dir, build) {
            std::fs::remove_dir_all(dir)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The path of a named cache artifact (e.g. `textures.mmtexidx`).
    pub fn artifact(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests that mutate process environment variables must not run concurrently
    // with each other (set_var/remove_var are process-global).
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A unique scratch directory for one test, removed on drop.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let mut p = std::env::temp_dir();
            let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            p.push(format!("mapmaster-test-{tag}-{n}"));
            std::fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fake_install(root: &Path, exe_bytes: usize) {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join(GAME_EXE), vec![0u8; exe_bytes]).unwrap();
        std::fs::write(root.join(GAME_LEVELS), b"fake archive").unwrap();
    }

    #[test]
    fn validates_a_complete_install_and_reads_the_build() {
        let s = Scratch::new("install");
        let root = s.0.join("game");
        fake_install(&root, 1234);
        let got = validate_install(&root).expect("valid install");
        assert_eq!(got.root, root);
        assert_eq!(got.build.exe_len, 1234);
        assert_eq!(got.build.label, "scarlett-1234");
    }

    #[test]
    fn rejects_a_folder_missing_a_required_file() {
        let s = Scratch::new("partial");
        let root = s.0.join("game");
        std::fs::create_dir_all(&root).unwrap();
        // Only the exe, no levels.rpf.
        std::fs::write(root.join(GAME_EXE), b"x").unwrap();
        assert!(validate_install(&root).is_none());
    }

    #[test]
    fn env_override_is_the_first_candidate() {
        let _g = ENV_LOCK.lock().unwrap();
        // candidate_roots puts the override first when set.
        std::env::set_var(GAME_DIR_ENV, "Z:/custom/game");
        let roots = candidate_roots();
        std::env::remove_var(GAME_DIR_ENV);
        assert_eq!(roots.first(), Some(&PathBuf::from("Z:/custom/game")));
        // Built-in candidates follow and cover common layouts.
        assert!(roots.iter().any(|r| r.ends_with("Games/Grand Theft Auto VI/game")));
    }

    #[test]
    fn cache_stamp_tracks_the_build_and_invalidates_on_change() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("cache");
        std::env::set_var(CACHE_DIR_ENV, s.0.join("root"));
        let b1 = BuildId { exe_len: 100, label: "scarlett-100".into() };
        let c = AssetCache::open(&b1).unwrap();
        assert!(c.dir.ends_with("scarlett-100"));
        assert!(AssetCache::is_fresh_for(&c.dir, &b1), "freshly stamped");
        // Write an artifact, then simulate a game update (different build).
        std::fs::write(c.artifact("textures.mmtexidx"), b"idx").unwrap();
        let b2 = BuildId { exe_len: 200, label: "scarlett-100".into() }; // same dir, new len
        assert!(!AssetCache::is_fresh_for(&c.dir, &b2), "stale after build change");
        let removed = AssetCache::invalidate_if_stale(&c.dir, &b2).unwrap();
        assert!(removed, "stale cache removed");
        assert!(!c.dir.exists(), "stale cache dir gone");
        std::env::remove_var(CACHE_DIR_ENV);
    }

    #[test]
    fn auto_scene_path_needs_a_detected_build_a_fresh_cache_and_the_scene() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("autoscene");
        let root = s.0.join("game");
        fake_install(&root, 4242);
        std::env::set_var(GAME_DIR_ENV, &root);
        std::env::set_var(CACHE_DIR_ENV, s.0.join("cacheroot"));

        let build = detect_game().expect("install found").build;
        // No cache yet -> nothing to auto-load.
        assert!(auto_scene_path().is_none(), "no cache, no scene");

        // Open the cache (stamps it) and drop in an extracted region.
        let cache = AssetCache::open(&build).unwrap();
        std::fs::write(cache.artifact(DEFAULT_SCENE), b"MMSCENE").unwrap();
        assert_eq!(auto_scene_path(), Some(cache.artifact(DEFAULT_SCENE)), "fresh cache + scene");

        // A stale stamp (as after a game update) must not auto-load old data,
        // even though the scene file is still on disk.
        std::fs::write(stamp_path(&cache.dir), b"999999").unwrap();
        assert!(auto_scene_path().is_none(), "stale cache is not loaded");

        std::env::remove_var(GAME_DIR_ENV);
        std::env::remove_var(CACHE_DIR_ENV);
    }

    #[test]
    fn locate_reader_honors_the_explicit_override() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("reader");
        let bin = s.0.join(reader_name());
        std::fs::write(&bin, b"#!stub").unwrap();
        std::env::set_var(READER_ENV, &bin);
        let got = locate_reader();
        std::env::remove_var(READER_ENV);
        assert_eq!(got, Some(bin));
    }

    #[test]
    fn ensure_region_reuses_a_fresh_cached_scene_without_running_the_reader() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("ensure");
        let root = s.0.join("game");
        fake_install(&root, 7777);
        std::env::set_var(GAME_DIR_ENV, &root);
        std::env::set_var(CACHE_DIR_ENV, s.0.join("cacheroot"));
        // Point the reader override at a non-existent path: if ensure_region
        // tried to run it, this would fail — but the fresh cached scene must
        // make it return before any reader is consulted.
        std::env::set_var(READER_ENV, s.0.join("no-such-reader"));

        let build = detect_game().unwrap().build;
        let cache = AssetCache::open(&build).unwrap();
        let scene = cache.artifact(DEFAULT_SCENE);
        std::fs::write(&scene, b"MMSCENE").unwrap();

        let got = ensure_region(8, None);
        std::env::remove_var(GAME_DIR_ENV);
        std::env::remove_var(CACHE_DIR_ENV);
        std::env::remove_var(READER_ENV);
        assert_eq!(got, Ok(scene));
    }

    #[test]
    fn a_known_build_is_supported_and_an_unknown_one_is_safe() {
        // The validated reference build.
        let known = BuildId { exe_len: 120181760, label: "scarlett-120181760".into() };
        let p = profile_for(&known);
        assert!(p.supported);
        assert!(p.caps.world_read);
        // Any other length is unrecognised -> safe mode, no capabilities on.
        let unknown = BuildId { exe_len: 999, label: "scarlett-999".into() };
        let q = profile_for(&unknown);
        assert!(!q.supported);
        assert_eq!(q.caps, Caps::default());
        assert!(!q.caps.world_read && !q.caps.textures);
    }

    #[test]
    fn detect_game_finds_an_install_via_the_override() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("detect");
        let root = s.0.join("game");
        fake_install(&root, 55);
        std::env::set_var(GAME_DIR_ENV, &root);
        let got = detect_game();
        std::env::remove_var(GAME_DIR_ENV);
        assert_eq!(got.map(|g| g.build.exe_len), Some(55));
    }
}

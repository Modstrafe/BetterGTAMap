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

// --- Reader bridge ----------------------------------------------------------

/// Override: an explicit path to the archive reader binary (`gamefiles-world`).
pub const READER_ENV: &str = "VODKA_READER";

/// The reader binary's file name on this platform.
pub const fn reader_name() -> &'static str {
    if cfg!(windows) { "gamefiles-world.exe" } else { "gamefiles-world" }
}

/// Locate the archive reader (`gamefiles-world`), the separate, git-ignored tool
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

/// Version of what the reader writes for a region. Raising it makes every cached
/// region of an older reader be extracted again.
pub const REGION_VERSION: u32 = 8;
/// How large a region may be, metres.
pub const REGION_RADIUS: std::ops::RangeInclusive<u32> = 20..=250;
/// What the cache keeps of regions: at most this many, and this many bytes.
const KEEP_REGIONS: usize = 12;
const KEEP_BYTES: u64 = 8 << 30;

/// A round piece of the world that is extracted as one scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub radius: u32,
}

impl Region {
    /// The region around a position. Its middle lies on a grid of 10 m, so that
    /// places next to each other find the same file. `None` for a position that
    /// is no number or far outside any world.
    pub fn around(x: f64, y: f64, radius: f64) -> Option<Region> {
        if !(x.abs() < 1e6 && y.abs() < 1e6 && radius.is_finite()) {
            return None;
        }
        let snap = |v: f64| (v / 10.0).round() as i32 * 10;
        let radius = (radius.round() as i64).clamp(*REGION_RADIUS.start() as i64, *REGION_RADIUS.end() as i64) as u32;
        Some(Region { x: snap(x), y: snap(y), radius })
    }

    pub fn file_name(&self) -> String {
        format!("world_v{REGION_VERSION}_{}_{}_{}.mmscene", self.x, self.y, self.radius)
    }

    /// The region a file of the cache holds; `None` for other files and for
    /// regions of another version.
    pub fn of_file(name: &str) -> Option<Region> {
        let rest = name.strip_prefix(&format!("world_v{REGION_VERSION}_"))?.strip_suffix(".mmscene")?;
        let mut parts = rest.split('_');
        let r = Region { x: parts.next()?.parse().ok()?, y: parts.next()?.parse().ok()?, radius: parts.next()?.parse().ok()? };
        (parts.next().is_none() && r.file_name() == name).then_some(r)
    }

    /// Whether a place at this position has its surroundings in the region: it
    /// stands in the inner half.
    pub fn serves(&self, x: f64, y: f64) -> bool {
        (x - self.x as f64).hypot(y - self.y as f64) <= self.radius as f64 / 2.0
    }
}

/// The regions in a cache folder, the one used last first.
pub fn cached_regions(dir: &Path) -> Vec<(Region, PathBuf)> {
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let region = Region::of_file(e.file_name().to_str()?)?;
            let used = e.metadata().ok().filter(|m| m.is_file())?.modified().ok()?;
            Some((used, region, e.path()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
    found.into_iter().map(|(_, r, p)| (r, p)).collect()
}

/// Whether a file is a region that another version of the reader wrote.
fn is_older_region(name: &str) -> bool {
    let Some((version, place)) = name.strip_prefix("world_v").and_then(|n| n.strip_suffix(".mmscene")).and_then(|n| n.split_once('_')) else {
        return false;
    };
    let numbers = place.split('_').filter(|p| p.parse::<i32>().is_ok()).count();
    version.parse::<u32>().is_ok_and(|v| v < REGION_VERSION) && numbers == 3 && place.matches('_').count() == 2
}

/// Remove the regions of older versions, and those that were not used for the longest time, until no more
/// than `files` of them and `bytes` are left. `keep` always stays. Only region
/// files are touched.
fn trim_regions(dir: &Path, keep: &Path, files: usize, bytes: u64) {
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_str().is_some_and(is_older_region) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let (mut n, mut sum) = (1, size(keep));
    for (_, path) in cached_regions(dir) {
        if path == keep {
            continue;
        }
        let s = size(&path);
        if n < files && sum + s <= bytes {
            n += 1;
            sum += s;
        } else if let Err(e) = std::fs::remove_file(&path) {
            eprintln!("cache: {}: {e}", path.display());
        }
    }
}

/// Make sure the cache has `region` for the installed build, running the reader
/// when it has not, and return the file. `say` hears the reader's progress.
///
/// The error is a sentence for the person at the editor: no game, a build this
/// version does not know, no reader, or what the reader said.
pub fn ensure_region(region: Region, say: &mut dyn FnMut(&str)) -> Result<PathBuf, String> {
    let game = installed_game()?;
    let dir = cache_dir_for(&game.build);
    let out = dir.join(region.file_name());
    if AssetCache::is_fresh_for(&dir, &game.build) && out.is_file() {
        // Its time says when it was used last; trimming goes by that.
        let _ = std::fs::File::options().write(true).open(&out).and_then(|f| f.set_modified(std::time::SystemTime::now()));
        return Ok(out);
    }
    let reader = reader_for(&game, &dir)?;

    let mut cmd = std::process::Command::new(&reader);
    cmd.arg("region-scene").arg(&game.exe).arg(&game.levels).arg(&out);
    cmd.args([region.x.to_string(), region.y.to_string(), region.radius.to_string()]);
    run_reader(cmd, say)?;
    if !out.is_file() {
        return Err("the reader wrote no scene".into());
    }
    trim_regions(&dir, &out, KEEP_REGIONS, KEEP_BYTES);
    Ok(out)
}

/// The reader, for a build it may read, with that build's cache folder ready.
fn reader_for(game: &GameInstall, dir: &Path) -> Result<PathBuf, String> {
    let profile = profile_for(&game.build);
    if !profile.caps.world_read {
        return Err(format!("{}: {}", profile.label, profile.note));
    }
    let reader = locate_reader()
        .ok_or_else(|| format!("archive reader ({}) not installed; set {READER_ENV} to its path", reader_name()))?;
    AssetCache::invalidate_if_stale(dir, &game.build)
        .map_err(|e| format!("could not clear stale cache {}: {e}", dir.display()))?;
    AssetCache::open(&game.build).map_err(|e| format!("could not open cache {}: {e}", dir.display()))?;
    Ok(reader)
}

/// Where single models are cached; a new name when the reader writes them
/// another way.
const MODELS_FOLDER: &str = "models_v3";
const KEEP_MODEL_BYTES: u64 = 2 << 30;

/// Make sure the cache has these models, each as `<name>.mmscene` standing at
/// the origin, and return their folder. A name the game's archive does not have
/// gives a scene with nothing in it. The names must be valid model names.
pub fn ensure_models(names: &[String]) -> Result<PathBuf, String> {
    ensure_scenes(names, "models", MODELS_FOLDER, KEEP_MODEL_BYTES)
}

/// The same for whole vehicles: in full detail and with their wheels.
pub fn ensure_vehicle_models(names: &[String]) -> Result<PathBuf, String> {
    ensure_scenes(names, "vehicle-models", "vehicles_v2", 1 << 30)
}

/// The list of the game's vehicles ([`crate::vehicles::List`]) in the cache.
pub fn ensure_vehicle_list() -> Result<PathBuf, String> {
    ensure_list("vehicles", "vehicles_v1.list")
}

/// The list of the rooms there are ([`crate::rooms::List`]) in the cache. Takes
/// some twenty seconds the first time.
pub fn ensure_room_list() -> Result<PathBuf, String> {
    ensure_list("rooms", "rooms_v2.list")
}

fn ensure_list(command: &str, file: &str) -> Result<PathBuf, String> {
    let game = installed_game()?;
    let cache = cache_dir_for(&game.build);
    let out = cache.join(file);
    if !(AssetCache::is_fresh_for(&cache, &game.build) && out.is_file()) {
        let mut cmd = std::process::Command::new(reader_for(&game, &cache)?);
        cmd.arg(command).arg(&game.exe).arg(&game.levels).arg(&out);
        run_reader(cmd, &mut |_| ())?;
    }
    Ok(out)
}

/// Write the coarse models of vehicles into `dir`: not kept in the cache.
pub fn coarse_vehicles(names: &[String], dir: &Path) -> Result<(), String> {
    write_into("coarse-vehicles", names, dir)
}

/// The same for models of any kind, in full detail.
pub fn models_into(names: &[String], dir: &Path) -> Result<(), String> {
    write_into("models", names, dir)
}

fn write_into(command: &str, names: &[String], dir: &Path) -> Result<(), String> {
    let game = installed_game()?;
    let mut cmd = std::process::Command::new(reader_for(&game, &cache_dir_for(&game.build))?);
    cmd.arg(command).arg(&game.exe).arg(&game.levels).arg(dir).args(names);
    run_reader(cmd, &mut |_| ())
}

fn installed_game() -> Result<GameInstall, String> {
    detect_game().ok_or_else(|| format!("no GTA VI install found; set {GAME_DIR_ENV} to the game folder"))
}

/// Remove what an earlier version of the editor cached as `<name>_v<number>`
/// beside `keep`, which has a number too, and the same ending.
pub fn drop_older(keep: &Path) {
    fn parts(path: &Path) -> Option<(String, u32, String)> {
        let (stem, end) = (path.file_stem()?.to_str()?, path.extension().unwrap_or_default().to_str()?);
        let (name, version) = stem.rsplit_once("_v")?;
        Some((name.to_owned(), version.parse().ok()?, end.to_owned()))
    }
    let Some(((name, version, end), dir)) = parts(keep).zip(keep.parent()) else { return };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if parts(&path).is_some_and(|(n, v, x)| n == name && v < version && x == end) {
            let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            if let Err(e) = gone {
                eprintln!("cache: {}: {e}", path.display());
            }
        }
    }
}

/// Have the reader's `command` write those of `names` that `folder` of the
/// cache lacks, and keep no more than `bytes` there.
fn ensure_scenes(names: &[String], command: &str, folder: &str, bytes: u64) -> Result<PathBuf, String> {
    if let Some(bad) = names.iter().find(|n| !crate::library::model_name_is_valid(n)) {
        return Err(format!("\"{bad}\" is not a model name"));
    }
    let game = installed_game()?;
    let cache = cache_dir_for(&game.build);
    let dir = cache.join(folder);
    let file = |n: &String| dir.join(format!("{n}.mmscene"));
    let fresh = AssetCache::is_fresh_for(&cache, &game.build);
    let missing: Vec<&String> = names.iter().filter(|n| !(fresh && file(n).is_file())).collect();
    if missing.is_empty() {
        return Ok(dir);
    }
    let reader = reader_for(&game, &cache)?;
    drop_older(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut cmd = std::process::Command::new(&reader);
    cmd.arg(command).arg(&game.exe).arg(&game.levels).arg(&dir).args(missing);
    run_reader(cmd, &mut |_| ())?;
    trim_models(&dir, &names.iter().map(file).collect::<Vec<_>>(), bytes);
    Ok(dir)
}

/// Remove the models written longest ago until no more than `bytes` are left.
fn trim_models(dir: &Path, keep: &[PathBuf], bytes: u64) {
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "mmscene"))
        .filter_map(|e| e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len(), e.path()))))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut sum = 0;
    for (_, size, path) in found {
        sum += size;
        if sum > bytes && !keep.contains(&path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Run the reader to its end: no console window, below the priority of what the
/// person does meanwhile. Its lines go to `say`; the last one it wrote to
/// stderr explains a failure.
fn run_reader(mut cmd: std::process::Command, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run the reader: {e}"))?;
    let stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || BufReader::new(stderr).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).last());
    for line in BufReader::new(child.stdout.take().expect("piped")).lines().map_while(Result::ok) {
        say(line.trim());
    }
    let status = child.wait().map_err(|e| format!("the reader: {e}"))?;
    let last = errors.join().ok().flatten();
    if status.success() {
        return Ok(());
    }
    Err(match last {
        Some(l) => l.trim().to_string(),
        None => format!("the reader ended with {status}"),
    })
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
    Caps { world_read: true, textures: true },
    "GTA VI (Scarlett master) — world and textures validated; tint palettes not found yet",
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
    fn ensure_region_reuses_a_cached_scene_and_gates_unknown_builds() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("ensure");
        let root = s.0.join("game");
        fake_install(&root, 7777);
        std::env::set_var(GAME_DIR_ENV, &root);
        std::env::set_var(CACHE_DIR_ENV, s.0.join("cacheroot"));
        let region = Region::around(-2850.0, 750.0, 60.0).unwrap();
        // Nothing cached: the reader would have to run on a build nobody checked.
        let refused = ensure_region(region, &mut |_| ());
        let build = detect_game().unwrap().build;
        let made = cache_dir_for(&build).exists();
        let cache = AssetCache::open(&build).unwrap();
        let scene = cache.artifact(&region.file_name());
        std::fs::write(&scene, b"MMSCENE").unwrap();
        // Cached: no reader is asked for.
        let got = ensure_region(region, &mut |_| ());
        // Of another build: not used.
        std::fs::write(stamp_path(&cache.dir), b"1").unwrap();
        let stale = ensure_region(region, &mut |_| ());
        std::env::remove_var(GAME_DIR_ENV);
        std::env::remove_var(CACHE_DIR_ENV);
        assert!(refused.unwrap_err().contains("unrecognised build"));
        assert!(!made, "a refused build leaves no cache behind");
        assert_eq!(got, Ok(scene));
        assert!(stale.is_err());
    }

    #[test]
    fn cached_models_need_no_reader_and_old_ones_go_first() {
        let _g = ENV_LOCK.lock().unwrap();
        let s = Scratch::new("models");
        let root = s.0.join("game");
        fake_install(&root, 7777);
        std::env::set_var(GAME_DIR_ENV, &root);
        std::env::set_var(CACHE_DIR_ENV, s.0.join("cacheroot"));
        let names = ["a_chair".to_string(), "b_table".to_string()];
        let refused = ensure_models(&names);
        let build = detect_game().unwrap().build;
        let made = cache_dir_for(&build).exists();
        let dir = AssetCache::open(&build).unwrap().artifact(MODELS_FOLDER);
        std::fs::create_dir_all(&dir).unwrap();
        for (n, age) in names.iter().zip([100, 50]) {
            let p = dir.join(format!("{n}.mmscene"));
            std::fs::write(&p, [0; 10]).unwrap();
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        let got = ensure_models(&names);
        let outside = ensure_models(&["../b_table".to_string()]);
        std::env::remove_var(GAME_DIR_ENV);
        std::env::remove_var(CACHE_DIR_ENV);
        assert!(refused.unwrap_err().contains("unrecognised build"));
        assert!(!made, "a refused build leaves no cache behind");
        assert_eq!(got, Ok(dir.clone()));
        assert!(outside.unwrap_err().contains("not a model name"));
        trim_models(&dir, &[], 15);
        assert!(!dir.join("a_chair.mmscene").exists() && dir.join("b_table.mmscene").exists());
        trim_models(&dir, &[dir.join("b_table.mmscene")], 0);
        assert!(dir.join("b_table.mmscene").exists(), "what was asked for stays");
    }

    #[test]
    fn regions_have_names_that_read_back() {
        let r = Region::around(-2846.4, 753.0, 60.2).unwrap();
        assert_eq!(r, Region { x: -2850, y: 750, radius: 60 });
        assert_eq!(Region::of_file(&r.file_name()), Some(r));
        assert_eq!(Region::around(0.0, 0.0, 1e9).unwrap().radius, *REGION_RADIUS.end());
        assert_eq!(Region::around(f64::NAN, 0.0, 60.0), None);
        for other in ["world.index", "region.mmscene", "world_v0_1_2_60.mmscene", "world_v3_1_2.mmscene", "world_v3_1_2_60_4.mmscene", "world_v3_+1_2_60.mmscene"] {
            assert_eq!(Region::of_file(other), None, "{other}");
        }
        assert!(r.serves(-2830.0, 750.0));
        assert!(!r.serves(-2815.0, 750.0));
    }

    #[test]
    fn only_older_versions_of_the_same_thing_are_dropped() {
        let s = Scratch::new("older");
        let at = |n: &str| s.0.join(n);
        for d in ["cars_v1", "cars_v2", "cars_v3", "boats_v1", "cars_vx"] {
            std::fs::create_dir(at(d)).unwrap();
            std::fs::write(at(d).join("x"), "x").unwrap();
        }
        std::fs::write(at("cars_v1.list"), "x").unwrap();
        drop_older(&at("cars_v2"));
        let there = |n: &str| at(n).exists();
        assert!(!there("cars_v1"));
        assert!(["cars_v2", "cars_v3", "boats_v1", "cars_vx", "cars_v1.list"].iter().all(|n| there(n)));
        drop_older(&at("no version"));
    }

    #[test]
    fn trimming_removes_the_regions_used_longest_ago_and_nothing_else() {
        let s = Scratch::new("trim");
        let put = |x: i32, age: u64| {
            let p = s.0.join(Region { x, y: 0, radius: 60 }.file_name());
            std::fs::write(&p, [0; 10]).unwrap();
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
            p
        };
        let (a, b, c, d) = (put(10, 400), put(20, 300), put(30, 200), put(40, 100));
        let index = s.0.join("world.index");
        std::fs::write(&index, [0; 100]).unwrap();
        let (old, newer, own) = (s.0.join("world_v1_-10_20_60.mmscene"), s.0.join("world_v999_1_2_60.mmscene"), s.0.join("world_v1_my notes.mmscene"));
        for p in [&old, &newer, &own] {
            std::fs::write(p, b"x").unwrap();
        }
        assert_eq!(cached_regions(&s.0).iter().map(|r| r.0.x).collect::<Vec<_>>(), [40, 30, 20, 10]);
        // The oldest is the one just asked for.
        trim_regions(&s.0, &a, 3, 1000);
        assert_eq!([&a, &b, &c, &d].map(|p| p.exists()), [true, false, true, true]);
        trim_regions(&s.0, &a, 3, 20);
        assert_eq!([&a, &c, &d].map(|p| p.exists()), [true, false, true]);
        assert!(index.exists());
        assert_eq!([&old, &newer, &own].map(|p| p.exists()), [false, true, true]);
    }

    #[cfg(windows)]
    #[test]
    fn the_readers_words_are_passed_on() {
        let run = |script: &str| {
            let mut cmd = std::process::Command::new("cmd");
            cmd.args(["/c", script]);
            let mut heard = Vec::new();
            let r = run_reader(cmd, &mut |l| heard.push(l.to_string()));
            (r, heard)
        };
        assert_eq!(run("echo one&echo two"), (Ok(()), vec!["one".to_string(), "two".to_string()]));
        assert_eq!(run("echo nothing is placed here 1>&2&exit 3").0, Err("nothing is placed here".into()));
        assert!(run("exit 4").0.unwrap_err().contains('4'));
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

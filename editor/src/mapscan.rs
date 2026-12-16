//! The map scan as the editor uses it (`docs/MAP-SCAN.md`): where the tiles
//! are, a store that loads the tiles around the place off the UI thread, and
//! the request and answer files shared with the mod (`scan.json`,
//! `scan-state.json`).

use crate::live;
use crate::model::{pretty, write_atomic};
use crate::overview::{stamp_of, Overview};
use crate::terrain::{self, TileKey, TILE};
use serde_json::{Map, Number, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use vodka_view3d::{MeshData, MeshInstance};

/// Overrides the tile folder (for made-up tiles).
pub const MAP_DIR_ENV: &str = "VODKAEDIT_MAP_DIR";

/// `%LOCALAPPDATA%\VodkaEdit\map`, the folder the mod writes real tiles to.
pub fn default_map_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("VodkaEdit").join("map"))
}

/// The tile folder in use: [`MAP_DIR_ENV`] when set, else [`default_map_dir`].
pub fn map_dir() -> Option<PathBuf> {
    match std::env::var_os(MAP_DIR_ENV) {
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => default_map_dir(),
    }
}

fn comparable(p: &Path) -> String {
    let abs = std::fs::canonicalize(p).unwrap_or_else(|_| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
        }
    });
    let s = abs.to_string_lossy().replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).trim_end_matches('\\').to_string();
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// Whether `folder` is `real` or inside it.
pub fn is_inside(folder: &Path, real: &Path) -> bool {
    let (f, r) = (comparable(folder), comparable(real));
    f == r || f.starts_with(&format!("{r}\\"))
}

/// `--fake-map <folder> [x y z] [--tiles N]`: made-up tiles for trying the
/// view without the game: 3 by 3 tiles around the place, or a whole map of
/// `N` by `N` tiles. Never into the real tile folder. Returns the number of
/// files written.
pub fn fake_map(folder: &Path, place: [f64; 3], tiles: Option<u32>) -> Result<usize, String> {
    fake_map_beside(folder, default_map_dir().as_deref(), place, tiles)
}

/// The most tiles per side `--fake-map --tiles` writes (25.6 km).
pub const MAX_FAKE_TILES: u32 = 200;

/// [`fake_map`] with the real folder given (tests use a made-up one).
fn fake_map_beside(folder: &Path, real: Option<&Path>, place: [f64; 3], tiles: Option<u32>) -> Result<usize, String> {
    if let Some(real) = real {
        if is_inside(folder, real) {
            return Err(format!("{} is the folder for real tiles from the game; made-up tiles go elsewhere", real.display()));
        }
    }
    let written = match tiles {
        None => terrain::write_fake_tiles(folder, place).map(|f| f.len()),
        Some(n) if (1..=MAX_FAKE_TILES).contains(&n) => terrain::write_fake_world(folder, place, n),
        Some(n) => return Err(format!("--tiles must be 1 to {MAX_FAKE_TILES}, not {n}")),
    };
    let count = written.map_err(|e| format!("could not write to {}: {e}", folder.display()))?;
    let marker = folder.join(".synthetic");
    if !marker.exists() {
        std::fs::File::create_new(marker).map_err(|e| format!("Could not mark synthetic tiles: {e}"))?;
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// The ground, for picking

/// The ground's height from the tiles shown in full detail and, elsewhere,
/// from the overview.
#[derive(Clone, Default)]
pub struct MapGround {
    pub tiles: HashMap<TileKey, Arc<terrain::Tile>>,
    pub overview: Option<Arc<Overview>>,
}

impl MapGround {
    /// World z of the ground at a world point, if any tile knows it. Over
    /// the sea bed it is the water's surface, as drawn.
    pub fn height_at(&self, x: f64, y: f64) -> Option<f64> {
        if let Some(h) = self.tiles.get(&terrain::tile_index(x, y)).and_then(|t| t.height_at(x, y)) {
            return Some(h.max(terrain::SEA_LEVEL) as f64);
        }
        self.overview.as_ref()?.height_at(x, y).map(f64::from)
    }

    /// Nothing to pick against.
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && self.overview.as_ref().is_none_or(|o| o.tile_count() == 0)
    }

    /// The same ground in the scene of a place at `place` (scene z 0 is the
    /// ground under the place), for the 3D view.
    pub fn for_scene(self: &Arc<Self>, place: [f64; 3]) -> vodka_view3d::Ground {
        let g = self.clone();
        vodka_view3d::Ground::new(move |x, y| {
            g.height_at(place[0] + x as f64, place[1] + y as f64).map(|h| (h - place[2] + crate::model::GROUND_BELOW_POSITION) as f32)
        })
    }
}

// ---------------------------------------------------------------------------
// Tile store

/// Tiles within this distance of the camera are shown in full detail, metres.
pub const DEFAULT_RADIUS: f64 = 350.0;
/// The most tiles kept in full detail; the farthest go first.
pub const DEFAULT_MAX_TILES: usize = 64;
/// How often the folder is looked at again for new or changed tiles.
pub const CHECK_EVERY: Duration = Duration::from_secs(2);
/// The camera may move this far (metres) before the tiles around it are
/// looked at again.
pub const MOVE_CHECK: f64 = 16.0;

/// The tiles shown in full detail for a camera above `center` (world x, y),
/// `height` metres above the ground: those whose square is within `radius`
/// of the camera counting the height, nearest first, at most `max`.
pub fn detail_tiles(center: [f64; 2], height: f64, radius: f64, max: usize) -> Vec<TileKey> {
    let h = if height.is_finite() { height.max(0.0) } else { 0.0 };
    if h >= radius {
        return Vec::new();
    }
    let mut k = tiles_near(center, (radius * radius - h * h).sqrt());
    k.truncate(max);
    k
}

/// The tiles whose square comes within `radius` of `center`, nearest first.
pub fn tiles_near(center: [f64; 2], radius: f64) -> Vec<TileKey> {
    let lo = terrain::tile_index(center[0] - radius, center[1] - radius);
    let hi = terrain::tile_index(center[0] + radius, center[1] + radius);
    let mut out: Vec<(f64, TileKey)> = Vec::new();
    for iy in lo.1..=hi.1 {
        for ix in lo.0..=hi.0 {
            let d = tile_distance((ix, iy), center);
            if d <= radius {
                out.push((d, (ix, iy)));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    out.into_iter().map(|(_, k)| k).collect()
}

/// The distance from a point to the nearest point of a tile's square.
pub fn tile_distance(key: TileKey, p: [f64; 2]) -> f64 {
    let [x0, y0] = terrain::tile_origin(key);
    let dx = (x0 - p[0]).max(p[0] - (x0 + TILE)).max(0.0);
    let dy = (y0 - p[1]).max(p[1] - (y0 + TILE)).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

struct Job {
    key: TileKey,
    stamp: u64,
    path: PathBuf,
}

struct Built {
    key: TileKey,
    stamp: u64,
    result: Result<(Arc<terrain::Tile>, Arc<MeshData>), String>,
}

struct Loaded {
    stamp: u64,
    x0: f64,
    y0: f64,
    /// `None`: the file could not be read (not retried until it changes).
    mesh: Option<(Arc<terrain::Tile>, Arc<MeshData>)>,
}

/// The tiles around the camera, loaded and turned into meshes on a worker
/// thread. Call [`TileStore::update`] every frame the view is shown.
pub struct TileStore {
    dir: Option<PathBuf>,
    pub radius: f64,
    /// The camera's height above the ground (see [`detail_tiles`]).
    pub height: f64,
    pub max_tiles: usize,
    loaded: HashMap<TileKey, Loaded>,
    /// Sent to the worker, with the file time asked for.
    pending: HashMap<TileKey, u64>,
    worker: Option<(Sender<Job>, Receiver<Built>)>,
    checked: Option<(Instant, [f64; 2])>,
    errors: Vec<String>,
}

impl TileStore {
    pub fn new(dir: Option<PathBuf>) -> TileStore {
        TileStore {
            dir,
            radius: DEFAULT_RADIUS,
            height: 0.0,
            max_tiles: DEFAULT_MAX_TILES,
            loaded: HashMap::new(),
            pending: HashMap::new(),
            worker: None,
            checked: None,
            errors: Vec::new(),
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Look at the folder again on the next update (new tiles were written).
    pub fn refresh(&mut self) {
        self.checked = None;
    }

    /// Tiles still being read or built.
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Tiles with a mesh.
    pub fn count(&self) -> usize {
        self.loaded.values().filter(|l| l.mesh.is_some()).count()
    }

    /// Files that could not be read since the last call.
    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    /// Takes finished tiles, and now and then (or when the camera moved)
    /// looks for new, changed and gone files and drops far tiles. `center`
    /// is the camera's world x, y. Returns whether what is shown changed.
    pub fn update(&mut self, center: [f64; 2], now: Instant) -> bool {
        let mut changed = self.collect();
        let due = match self.checked {
            None => true,
            Some((t, c)) => {
                now.saturating_duration_since(t) >= CHECK_EVERY
                    || (c[0] - center[0]).abs() > MOVE_CHECK
                    || (c[1] - center[1]).abs() > MOVE_CHECK
                    || terrain::tile_index(c[0], c[1]) != terrain::tile_index(center[0], center[1])
            }
        };
        if due {
            self.checked = Some((now, center));
            changed |= self.check(center);
        }
        changed
    }

    fn collect(&mut self) -> bool {
        let mut changed = false;
        let mut done = Vec::new();
        if let Some((_, rx)) = &self.worker {
            while let Ok(b) = rx.try_recv() {
                done.push(b);
            }
        }
        for b in done {
            if self.pending.get(&b.key) != Some(&b.stamp) {
                continue; // asked again since, or dropped
            }
            self.pending.remove(&b.key);
            let l = match b.result {
                Ok((tile, mesh)) => Loaded { stamp: b.stamp, x0: tile.x0, y0: tile.y0, mesh: Some((tile, mesh)) },
                Err(e) => {
                    self.errors.push(e);
                    let [x0, y0] = terrain::tile_origin(b.key);
                    Loaded { stamp: b.stamp, x0, y0, mesh: None }
                }
            };
            self.loaded.insert(b.key, l);
            changed = true;
        }
        changed
    }

    fn check(&mut self, center: [f64; 2]) -> bool {
        let Some(dir) = self.dir.clone() else { return false };
        let mut changed = false;
        let near = detail_tiles(center, self.height, self.radius, self.max_tiles);
        let wanted: HashSet<TileKey> = near.iter().copied().collect();
        // Far tiles go; so do jobs for them that have not come back.
        let before = self.loaded.len();
        self.loaded.retain(|k, _| wanted.contains(k));
        changed |= self.loaded.len() != before;
        self.pending.retain(|k, _| wanted.contains(k));
        for key in near {
            let path = dir.join(terrain::file_name(key));
            match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() => {
                    let stamp = stamp_of(&meta);
                    let have = self.loaded.get(&key).map(|l| l.stamp);
                    if have != Some(stamp) && self.pending.get(&key) != Some(&stamp) {
                        self.pending.insert(key, stamp);
                        self.send(Job { key, stamp, path });
                    }
                }
                _ => {
                    changed |= self.loaded.remove(&key).is_some();
                    self.pending.remove(&key);
                }
            }
        }
        changed
    }

    fn send(&mut self, job: Job) {
        if self.worker.is_none() {
            let (job_tx, job_rx) = mpsc::channel::<Job>();
            let (done_tx, done_rx) = mpsc::channel::<Built>();
            let spawned = std::thread::Builder::new().name("map tiles".into()).spawn(move || {
                // Ends when the store is dropped.
                while let Ok(j) = job_rx.recv() {
                    let result = terrain::Tile::read(&j.path).map(|t| {
                        let mesh = Arc::new(terrain::tile_mesh(&t));
                        (Arc::new(t), mesh)
                    });
                    if done_tx.send(Built { key: j.key, stamp: j.stamp, result }).is_err() {
                        break;
                    }
                }
            });
            if spawned.is_err() {
                self.errors.push("could not start the map tile reader".into());
                self.pending.clear();
                return;
            }
            self.worker = Some((job_tx, done_rx));
        }
        if let Some((tx, _)) = &self.worker {
            let key = job.key;
            if tx.send(job).is_err() {
                self.pending.remove(&key);
            }
        }
    }

    /// One mesh per loaded tile, placed in the scene of a place at `place`.
    pub fn instances(&self, place: [f64; 3]) -> Vec<MeshInstance> {
        let mut keys: Vec<&TileKey> = self.loaded.keys().collect();
        keys.sort();
        keys.into_iter()
            .filter_map(|k| {
                let l = &self.loaded[k];
                let (_, mesh) = l.mesh.clone()?;
                Some(terrain::instance(*k, l.x0, l.y0, l.stamp, mesh, place))
            })
            .collect()
    }

    /// The tiles shown in full detail.
    pub fn detail_keys(&self) -> HashSet<TileKey> {
        self.loaded.iter().filter(|(_, l)| l.mesh.is_some()).map(|(k, _)| *k).collect()
    }

    /// The heights of the tiles shown in full detail.
    pub fn tiles(&self) -> HashMap<TileKey, Arc<terrain::Tile>> {
        self.loaded.iter().filter_map(|(k, l)| Some((*k, l.mesh.as_ref()?.0.clone()))).collect()
    }

    /// The loaded tile indices, sorted.
    #[cfg(test)]
    pub fn keys(&self) -> Vec<TileKey> {
        let mut k: Vec<TileKey> = self.loaded.iter().filter(|(_, l)| l.mesh.is_some()).map(|(k, _)| *k).collect();
        k.sort();
        k
    }
}

// ---------------------------------------------------------------------------
// scan.json

pub const FORMAT: i64 = 1;
pub const SCAN_FILE: &str = "scan.json";
pub const SCAN_STATE_FILE: &str = "scan-state.json";
pub const SCAN_RADIUS: f64 = 192.0;
pub const SCAN_STEP: f64 = 2.0;

fn float(x: f64) -> Value {
    let r = (x * 1000.0).round() / 1000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    Number::from_f64(r).map(Value::Number).unwrap_or(Value::Null)
}

/// The text of `scan.json`. `all`: the whole map (`"all": true`; `radius`
/// is then ignored by the mod and `center` is where it starts).
pub fn scan_text(seq: u64, active: bool, cache: &Path, center: [f64; 2], radius: f64, step: f64, all: bool) -> String {
    let mut m = Map::new();
    m.insert("format".into(), Value::from(FORMAT));
    m.insert("seq".into(), Value::from(seq));
    m.insert("active".into(), Value::Bool(active));
    m.insert("cache".into(), Value::String(cache.display().to_string()));
    m.insert("center".into(), Value::Array(vec![float(center[0]), float(center[1])]));
    m.insert("radius".into(), Value::from(radius.round() as i64));
    m.insert("step".into(), float(step));
    if all {
        m.insert("all".into(), Value::Bool(true));
    }
    pretty(&Value::Object(m))
}

/// Writes `scan.json` into one mod folder, `seq` growing by one per write.
#[derive(Debug)]
pub struct ScanRequest {
    folder: PathBuf,
    seq: u64,
    sent: bool,
    active: bool,
    /// The cache folder, the centre and whether the whole map was asked for.
    last: Option<(PathBuf, [f64; 2], bool)>,
}

impl ScanRequest {
    /// Nothing is written yet; `seq` continues after an old file's.
    pub fn new(folder: &Path) -> ScanRequest {
        let seq = std::fs::read_to_string(folder.join(SCAN_FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("seq").and_then(Value::as_u64))
            .unwrap_or(0);
        ScanRequest { folder: folder.to_path_buf(), seq, sent: false, active: false, last: None }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The `seq` of the last file written (0: none yet).
    pub fn seq(&self) -> u64 {
        if self.sent {
            self.seq
        } else {
            0
        }
    }

    /// Whether the last file written asks for a scan.
    pub fn active(&self) -> bool {
        self.active
    }

    fn write(&mut self, active: bool, cache: &Path, center: [f64; 2], all: bool) -> Result<(), String> {
        let seq = self.seq + 1;
        let path = self.folder.join(SCAN_FILE);
        write_atomic(&path, &scan_text(seq, active, cache, center, SCAN_RADIUS, SCAN_STEP, all))
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        self.seq = seq;
        self.sent = true;
        self.active = active;
        self.last = Some((cache.to_path_buf(), center, all));
        Ok(())
    }

    /// Asks for the tiles around `center` (radius 192 m, 2 m step).
    pub fn start(&mut self, cache: &Path, center: [f64; 2]) -> Result<(), String> {
        self.write(true, cache, center, false)
    }

    /// Asks for the whole map, starting at `center` (2 m step).
    pub fn start_all(&mut self, cache: &Path, center: [f64; 2]) -> Result<(), String> {
        self.write(true, cache, center, true)
    }

    /// Whether the last scan asked for was the whole map.
    pub fn whole_map(&self) -> bool {
        self.last.as_ref().is_some_and(|l| l.2)
    }

    /// Asks the mod to stop; nothing is written if no scan was asked for.
    pub fn stop(&mut self) -> Result<(), String> {
        match (self.active, self.last.clone()) {
            (true, Some((cache, center, all))) => self.write(false, &cache, center, all),
            _ => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// scan-state.json

#[derive(Clone, Debug, PartialEq)]
pub struct ScanState {
    pub seq: u64,
    pub active: bool,
    pub in_world: bool,
    pub tiles_total: u64,
    pub tiles_done: u64,
    pub last_tile: Option<TileKey>,
    pub note: String,
    /// Whole map: the stops the player is moved to, and how many are done.
    pub stops_total: u64,
    pub stops_done: u64,
    /// Whole map: the mod has moved the player away from where they stood.
    pub player_moved: bool,
}

/// Reads `scan-state.json`. Unknown fields are ignored; a file that is not
/// JSON, has another `format` or no `seq` gives `None`.
pub fn parse_state(text: &str) -> Option<ScanState> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let o = v.as_object()?;
    if let Some(f) = o.get("format") {
        if f.as_i64() != Some(FORMAT) {
            return None;
        }
    }
    let seq = o.get("seq")?.as_u64()?;
    let count = |k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0);
    let last_tile = o.get("last_tile").and_then(Value::as_array).and_then(|a| {
        let ix = a.first()?.as_i64()?;
        let iy = a.get(1)?.as_i64()?;
        Some((i32::try_from(ix).ok()?, i32::try_from(iy).ok()?))
    });
    Some(ScanState {
        seq,
        active: o.get("active").and_then(Value::as_bool).unwrap_or(false),
        in_world: o.get("in_world").and_then(Value::as_bool).unwrap_or(false),
        tiles_total: count("tiles_total"),
        tiles_done: count("tiles_done"),
        last_tile,
        note: o.get("note").and_then(Value::as_str).unwrap_or("").to_string(),
        stops_total: count("stops_total"),
        stops_done: count("stops_done"),
        player_moved: o.get("player_moved").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// `Err(())`: the file is there but could not be read (keep what you had);
/// `Ok(None)`: no file.
pub fn read_state(folder: &Path) -> Result<Option<ScanState>, ()> {
    match std::fs::read_to_string(folder.join(SCAN_STATE_FILE)) {
        Ok(t) => parse_state(&t).map(Some).ok_or(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// The scan as the toolbar shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum ScanStatus {
    /// No scan asked for in this session.
    Idle,
    Stopped,
    GameNotRunning,
    NoAnswer,
    NotInWorld,
    Scanning {
        done: u64,
        total: u64,
    },
    /// The whole map: stops done of all stops, and tiles written so far.
    ScanningAll {
        stops_done: u64,
        stops_total: u64,
        tiles: u64,
    },
    Done {
        total: u64,
    },
    DoneAll {
        tiles: u64,
    },
}

impl ScanStatus {
    pub fn text(&self) -> String {
        match self {
            ScanStatus::Idle => String::new(),
            ScanStatus::Stopped => "Scan stopped".into(),
            ScanStatus::GameNotRunning => "Game not running".into(),
            ScanStatus::NoAnswer => "No answer from the mod yet".into(),
            ScanStatus::NotInWorld => "Player not in the world yet".into(),
            ScanStatus::Scanning { done, total } => format!("Scanning {done} of {total} tiles"),
            ScanStatus::ScanningAll { stops_done, stops_total, tiles } => {
                format!("Whole map: stop {stops_done} of {stops_total}, {tiles} tiles done")
            }
            ScanStatus::Done { total } => format!("Scan done: {total} tiles"),
            ScanStatus::DoneAll { tiles } => format!("Whole map done: {tiles} tiles"),
        }
    }

    pub fn running(&self) -> bool {
        matches!(self, ScanStatus::Scanning { .. } | ScanStatus::ScanningAll { .. })
    }

    pub fn done(&self) -> bool {
        matches!(self, ScanStatus::Done { .. } | ScanStatus::DoneAll { .. })
    }
}

/// The mod's answer counts only while `live.json` is fresh and only when it
/// answers the last `seq` written.
pub fn combine(live: &live::Status, state: Option<&ScanState>, sent_seq: u64, sent_active: bool) -> ScanStatus {
    if sent_seq == 0 {
        return ScanStatus::Idle;
    }
    if !sent_active {
        return ScanStatus::Stopped;
    }
    if matches!(live, live::Status::Missing | live::Status::Stale) {
        return ScanStatus::GameNotRunning;
    }
    let Some(s) = state.filter(|s| s.seq == sent_seq) else { return ScanStatus::NoAnswer };
    if !s.in_world {
        return ScanStatus::NotInWorld;
    }
    if s.stops_total > 0 {
        if s.stops_done >= s.stops_total {
            return ScanStatus::DoneAll { tiles: s.tiles_done };
        }
        if !s.active {
            return ScanStatus::Stopped;
        }
        return ScanStatus::ScanningAll { stops_done: s.stops_done, stops_total: s.stops_total, tiles: s.tiles_done };
    }
    if s.tiles_total > 0 && s.tiles_done >= s.tiles_total {
        return ScanStatus::Done { total: s.tiles_total };
    }
    if !s.active {
        return ScanStatus::Stopped;
    }
    ScanStatus::Scanning { done: s.tiles_done, total: s.tiles_total }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{file_name, test_dir, Tile};

    #[test]
    fn tiles_near_a_place_nearest_first() {
        // The place in the middle of tile (0, 0): with a small radius only it.
        assert_eq!(tiles_near([64.0, 64.0], 10.0), vec![(0, 0)]);
        // Near the corner of four tiles, all four.
        let mut k = tiles_near([1.0, -1.0], 5.0);
        assert_eq!(k[0], (0, -1), "the one the point is in comes first");
        k.sort();
        assert_eq!(k, vec![(-1, -1), (-1, 0), (0, -1), (0, 0)]);
        // A circle, not a square: the diagonal corner tiles of a 3 by 3 block
        // are out when the radius only just reaches the sides.
        let k = tiles_near([64.0, 64.0], 70.0);
        assert_eq!(k.len(), 5);
        assert!(!k.contains(&(1, 1)) && k.contains(&(1, 0)) && k.contains(&(0, -1)));
        // 400 m around a place: every tile within the distance, none beyond.
        let c = [-461.0, 1223.5];
        let k = tiles_near(c, 400.0);
        assert!(k.iter().all(|t| tile_distance(*t, c) <= 400.0));
        assert!(k.windows(2).all(|w| tile_distance(w[0], c) <= tile_distance(w[1], c)));
        assert!(k.len() > 30 && k.len() < 49, "{}", k.len());
        assert_eq!(tile_distance((-4, 9), c), 0.0);
    }

    fn settle(store: &mut TileStore, center: [f64; 2]) {
        let t0 = Instant::now();
        store.refresh();
        store.update(center, Instant::now());
        while store.busy() {
            assert!(t0.elapsed() < Duration::from_secs(20), "tiles never came back");
            std::thread::sleep(Duration::from_millis(5));
            store.update(center, t0);
        }
    }

    #[test]
    fn store_loads_tiles_around_the_place_and_drops_far_ones() {
        let dir = test_dir("store");
        let place = [-461.0, 1223.5, 3.1];
        // Made-up tiles: the 3 by 3 block around the place, one far away,
        // and one broken file.
        terrain::write_fake_tiles(&dir, place).unwrap();
        Tile::from_fn((20, 20), 5, |_, _| 0.0).write(&dir.join(file_name((20, 20)))).unwrap();
        std::fs::write(dir.join(file_name((-3, 10))), b"VMT1 broken").unwrap();
        let mut s = TileStore::new(Some(dir.clone()));
        s.radius = 200.0;
        settle(&mut s, [place[0], place[1]]);
        assert_eq!(s.keys(), vec![(-5, 8), (-5, 9), (-5, 10), (-4, 8), (-4, 9), (-4, 10), (-3, 8), (-3, 9)]);
        assert_eq!(s.take_errors().len(), 1, "the broken tile is reported once");
        let inst = s.instances(place);
        assert_eq!(inst.len(), 8);
        assert!(inst.iter().all(|i| i.data.validate().is_ok() && !i.data.indices.is_empty()));
        let ids: HashSet<u64> = inst.iter().map(|i| i.id).collect();
        assert_eq!(ids.len(), 8);
        // Unchanged files are not loaded again.
        assert!(!s.update([place[0], place[1]], Instant::now() + CHECK_EVERY));
        assert!(!s.busy());

        // A tile written again (a finer scan) gets a new version.
        let before = inst.iter().find(|i| i.id == terrain::mesh_id((-4, 9))).unwrap().version;
        std::thread::sleep(Duration::from_millis(20));
        Tile::from_fn((-4, 9), 129, |_, _| 2.1).write(&dir.join(file_name((-4, 9)))).unwrap();
        settle(&mut s, [place[0], place[1]]);
        let after = s.instances(place).into_iter().find(|i| i.id == terrain::mesh_id((-4, 9))).unwrap();
        assert_ne!(after.version, before);
        // Flat: one vertex per cell corner, and the curtains round the edge.
        assert_eq!(after.data.positions.len(), 130 * 130 + 4 * 129 * 4);

        // Moving far away drops them all and picks up the far tile.
        settle(&mut s, [20.0 * 128.0 + 10.0, 20.0 * 128.0 + 10.0]);
        assert_eq!(s.keys(), vec![(20, 20)]);
        // A deleted file goes too.
        std::fs::remove_file(dir.join(file_name((20, 20)))).unwrap();
        settle(&mut s, [20.0 * 128.0 + 10.0, 20.0 * 128.0 + 10.0]);
        assert!(s.keys().is_empty() && s.instances(place).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_without_a_folder_shows_nothing() {
        let mut s = TileStore::new(None);
        assert!(!s.update([0.0, 0.0], Instant::now()));
        assert!(s.instances([0.0; 3]).is_empty() && !s.busy());
        let mut s = TileStore::new(Some(test_dir("empty-store").join("missing")));
        assert!(!s.update([0.0, 0.0], Instant::now()));
        assert_eq!(s.count(), 0);
    }

    #[test]
    fn scan_json_text() {
        let cache = PathBuf::from(r"C:\Users\me\AppData\Local\VodkaEdit\map");
        let t = scan_text(3, true, &cache, [-461.0, 1223.5], 192.0, 2.0, false);
        assert!(!t.contains("\"all\""), "an area scan does not mention the whole map");
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(v["format"], 1);
        assert_eq!(v["seq"], 3);
        assert_eq!(v["active"], true);
        assert_eq!(v["cache"], r"C:\Users\me\AppData\Local\VodkaEdit\map");
        assert_eq!(v["center"][0].as_f64(), Some(-461.0));
        assert_eq!(v["center"][1].as_f64(), Some(1223.5));
        assert_eq!(v["radius"], 192);
        assert_eq!(v["step"].as_f64(), Some(2.0));
        assert!(t.contains(r#""cache": "C:\\Users\\me\\AppData\\Local\\VodkaEdit\\map""#));
        assert!(t.contains("\"center\": [-461.0, 1223.5]"), "{t}");
        assert!(t.contains("\"step\": 2.0"));
        let order = ["\"format\"", "\"seq\"", "\"active\"", "\"cache\"", "\"center\"", "\"radius\"", "\"step\""];
        let pos: Vec<usize> = order.iter().map(|f| t.find(f).unwrap()).collect();
        assert!(pos.windows(2).all(|w| w[0] < w[1]));
        let off: Value = serde_json::from_str(&scan_text(4, false, &cache, [1.23456, 0.0], 192.0, 2.0, false)).unwrap();
        assert_eq!(off["active"], false);
        assert_eq!(off["center"][0].as_f64(), Some(1.235));
    }

    #[test]
    fn scan_json_for_the_whole_map() {
        let cache = PathBuf::from(r"C:\Users\me\AppData\Local\VodkaEdit\map");
        let t = scan_text(5, true, &cache, [-461.0, 1223.5], 192.0, 2.0, true);
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(v["all"], true);
        assert_eq!(v["active"], true);
        assert_eq!(v["center"][1].as_f64(), Some(1223.5), "where it starts");
        assert!(t.contains("\"all\": true"), "{t}");
        assert!(t.find("\"step\"").unwrap() < t.find("\"all\"").unwrap(), "after the documented fields");
        // Asked for and stopped through the request: "all" stays in the stop.
        let dir = test_dir("scan-all");
        let mut r = ScanRequest::new(&dir);
        r.start_all(&dir.join("map"), [10.0, 20.0]).unwrap();
        assert!(r.whole_map() && r.active());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(SCAN_FILE)).unwrap()).unwrap();
        assert_eq!((v["seq"].as_u64(), v["all"].as_bool()), (Some(1), Some(true)));
        r.stop().unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(SCAN_FILE)).unwrap()).unwrap();
        assert_eq!((v["active"].as_bool(), v["all"].as_bool()), (Some(false), Some(true)));
        // An area scan afterwards is not the whole map.
        r.start(&dir.join("map"), [10.0, 20.0]).unwrap();
        assert!(!r.whole_map());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(SCAN_FILE)).unwrap()).unwrap();
        assert!(v.get("all").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whole_map_status_shows_stops_and_tiles() {
        let fresh = live::Status::Fresh(live::Live { time: String::new(), in_world: true, position: [0.0; 3], heading: 0.0 });
        let s = parse_state(
            r#"{ "format": 1, "seq": 8, "active": true, "in_world": true, "tiles_total": 0, "tiles_done": 450,
                 "stops_total": 120, "stops_done": 3, "player_moved": true, "note": "" }"#,
        )
        .unwrap();
        assert_eq!((s.stops_total, s.stops_done, s.player_moved), (120, 3, true));
        let st = combine(&fresh, Some(&s), 8, true);
        assert_eq!(st, ScanStatus::ScanningAll { stops_done: 3, stops_total: 120, tiles: 450 });
        assert_eq!(st.text(), "Whole map: stop 3 of 120, 450 tiles done");
        assert!(st.running() && !st.done());
        let mut done = s.clone();
        done.stops_done = 120;
        done.tiles_done = 9012;
        let st = combine(&fresh, Some(&done), 8, true);
        assert_eq!(st.text(), "Whole map done: 9012 tiles");
        assert!(st.done());
        let mut stopped = s.clone();
        stopped.active = false;
        assert_eq!(combine(&fresh, Some(&stopped), 8, true), ScanStatus::Stopped);
        // An old answer without stops still reads.
        assert_eq!(parse_state(GOOD).unwrap().stops_total, 0);
    }

    #[test]
    fn detail_follows_the_camera() {
        // On the ground: every tile within 350 m, nearest first, at most 64.
        let c = [1000.0, -500.0];
        let k = detail_tiles(c, 2.0, 350.0, 64);
        assert!(!k.is_empty() && k.len() <= 64);
        assert_eq!(k[0], terrain::tile_index(c[0], c[1]));
        assert!(k.iter().all(|t| tile_distance(*t, c) <= 350.0));
        assert!(k.windows(2).all(|w| tile_distance(w[0], c) <= tile_distance(w[1], c)));
        // A small limit keeps the nearest and drops the farthest.
        let few = detail_tiles(c, 2.0, 350.0, 5);
        assert_eq!(few, k[..5].to_vec());
        // Higher up the circle shrinks; above the radius nothing is detailed.
        let high = detail_tiles(c, 300.0, 350.0, 64);
        assert!(high.len() < k.len() && high.iter().all(|t| tile_distance(*t, c) <= (350.0f64.powi(2) - 300.0f64.powi(2)).sqrt()));
        assert!(detail_tiles(c, 400.0, 350.0, 64).is_empty());
        assert_eq!(detail_tiles(c, f64::NAN, 350.0, 64), k);
    }

    #[test]
    fn ground_from_detail_tiles_then_the_overview() {
        let dir = test_dir("ground");
        // The overview knows tiles (0, 0) and (1, 0) at 5 m; the detail of
        // (0, 0) says 6 m (a finer scan).
        for k in [(0, 0), (1, 0)] {
            Tile::from_fn(k, 65, |_, _| 5.0).write(&dir.join(file_name(k))).unwrap();
        }
        let mut b = crate::overview::Built::default();
        crate::overview::refresh(&dir, &mut b, true, &mut 0).unwrap();
        let mut g = MapGround { tiles: HashMap::new(), overview: Some(b.overview.clone()) };
        g.tiles.insert((0, 0), Arc::new(Tile::from_fn((0, 0), 65, |x, _| 6.0 + (x / 128.0) as f32)));
        assert!(!g.is_empty());
        assert!((g.height_at(64.0, 10.0).unwrap() - 6.5).abs() < 1e-5);
        assert_eq!(g.height_at(200.0, 10.0), Some(5.0));
        assert_eq!(g.height_at(300.0, 10.0), None);
        // In a place's scene: ground at 5 under a place at z 3.1 is at 2.9.
        let g = Arc::new(g);
        let place = [190.0, 20.0, 3.1];
        let sg = g.for_scene(place);
        assert!((sg.height(10.0, -10.0).unwrap() - 2.9).abs() < 1e-5);
        // A ray from 50 m above the place, straight down, meets it there.
        let ray = vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(10.0, -10.0, 50.0), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
        let hit = vodka_view3d::pick::ray_ground(&ray, &*sg.0, 1000.0).unwrap();
        assert!((hit.z - 2.9).abs() < 1e-4 && hit.x == 10.0);
        assert!(MapGround::default().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_request_counts_seq_and_stops() {
        let dir = test_dir("scan");
        let cache = dir.join("map");
        let mut r = ScanRequest::new(&dir);
        assert_eq!(r.seq(), 0);
        assert_eq!(r.stop(), Ok(()));
        assert!(!dir.join(SCAN_FILE).exists(), "stop before a start writes nothing");
        r.start(&cache, [10.0, 20.0]).unwrap();
        assert_eq!((r.seq(), r.active()), (1, true));
        r.start(&cache, [11.0, 20.0]).unwrap();
        assert_eq!(r.seq(), 2);
        r.stop().unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(SCAN_FILE)).unwrap()).unwrap();
        assert_eq!(v["seq"], 3);
        assert_eq!(v["active"], false);
        assert_eq!(v["center"][0].as_f64(), Some(11.0));
        assert!(!r.active());
        assert_eq!(r.stop(), Ok(()));
        assert_eq!(r.seq(), 3);
        // A new session continues after the old file.
        let mut r2 = ScanRequest::new(&dir);
        r2.start(&cache, [0.0, 0.0]).unwrap();
        assert_eq!(r2.seq(), 4);
        assert!(!dir.join("scan.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    const GOOD: &str = r#"{ "format": 1, "seq": 3, "active": true, "in_world": true,
  "tiles_total": 16, "tiles_done": 5, "last_tile": [-4, 9], "note": "" }"#;

    #[test]
    fn scan_state_parsing() {
        let s = parse_state(GOOD).unwrap();
        assert_eq!(s.seq, 3);
        assert!(s.active && s.in_world);
        assert_eq!((s.tiles_done, s.tiles_total), (5, 16));
        assert_eq!(s.last_tile, Some((-4, 9)));
        assert_eq!(s.note, "");
        // Broken or foreign files.
        assert!(parse_state("").is_none());
        assert!(parse_state("{ \"seq\": 3,").is_none());
        assert!(parse_state("[3]").is_none());
        assert!(parse_state(r#"{"format":1}"#).is_none());
        assert!(parse_state(r#"{"format":2,"seq":3}"#).is_none());
        assert!(parse_state(r#"{"seq":-1}"#).is_none());
        // Missing fields have plain defaults; unknown ones are ignored.
        let s = parse_state(r#"{"seq":7,"last_tile":[1],"extra":{"a":1},"note":"Player in a car"}"#).unwrap();
        assert_eq!((s.seq, s.tiles_done, s.tiles_total, s.in_world), (7, 0, 0, false));
        assert_eq!(s.last_tile, None);
        assert_eq!(s.note, "Player in a car");

        let dir = test_dir("scan-state");
        assert_eq!(read_state(&dir), Ok(None));
        std::fs::write(dir.join(SCAN_STATE_FILE), GOOD).unwrap();
        assert_eq!(read_state(&dir).unwrap().unwrap().tiles_done, 5);
        std::fs::write(dir.join(SCAN_STATE_FILE), "{ half").unwrap();
        assert_eq!(read_state(&dir), Err(()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_status_texts() {
        let fresh = live::Status::Fresh(live::Live { time: String::new(), in_world: true, position: [0.0; 3], heading: 0.0 });
        let s = parse_state(GOOD).unwrap();
        assert_eq!(combine(&fresh, Some(&s), 0, false), ScanStatus::Idle);
        assert_eq!(ScanStatus::Idle.text(), "");
        assert_eq!(combine(&fresh, Some(&s), 3, true).text(), "Scanning 5 of 16 tiles");
        assert_eq!(combine(&fresh, Some(&s), 4, true).text(), "No answer from the mod yet");
        assert_eq!(combine(&fresh, None, 3, true), ScanStatus::NoAnswer);
        assert_eq!(combine(&live::Status::Stale, Some(&s), 3, true).text(), "Game not running");
        assert_eq!(combine(&fresh, Some(&s), 4, false).text(), "Scan stopped");
        let mut away = s.clone();
        away.in_world = false;
        assert_eq!(combine(&fresh, Some(&away), 3, true), ScanStatus::NotInWorld);
        let mut done = s.clone();
        done.tiles_done = 16;
        assert_eq!(combine(&fresh, Some(&done), 3, true).text(), "Scan done: 16 tiles");
    }

    #[test]
    fn fake_map_never_goes_into_the_real_folder() {
        // A stand-in for the real folder, under target\.
        let dir = test_dir("fake-map");
        let real = dir.join("VodkaEdit").join("map");
        std::fs::create_dir_all(&real).unwrap();
        assert!(is_inside(&real, &real));
        assert!(is_inside(&real.join("sub"), &real));
        assert!(is_inside(&real.join("sub").join(".."), &real));
        if cfg!(windows) {
            let upper = PathBuf::from(real.display().to_string().to_uppercase());
            assert!(is_inside(&upper, &real));
        }
        assert!(!is_inside(&real.with_file_name("map2"), &real));
        assert!(!is_inside(&dir, &real));
        assert!(fake_map_beside(&real, Some(&real), [0.0, 0.0, 1.0], None).is_err());
        assert!(fake_map_beside(&real.join("x"), Some(&real), [0.0, 0.0, 1.0], None).is_err());
        assert!(fake_map_beside(&real, Some(&real), [0.0, 0.0, 1.0], Some(4)).is_err());
        assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0, "nothing written there");
        let other = dir.join("fake");
        assert_eq!(fake_map_beside(&other, Some(&real), [0.0, 0.0, 1.0], None).unwrap(), 9);
        // A whole made-up map of 6 by 6 tiles.
        let whole = dir.join("whole");
        assert_eq!(fake_map_beside(&whole, Some(&real), [0.0, 0.0, 1.0], Some(6)).unwrap(), 36);
        assert!(fake_map_beside(&whole, Some(&real), [0.0, 0.0, 1.0], Some(0)).is_err());
        assert!(fake_map_beside(&whole, Some(&real), [0.0, 0.0, 1.0], Some(MAX_FAKE_TILES + 1)).is_err());
        let listed = crate::overview::list_tiles(&whole).unwrap();
        assert_eq!(listed.len(), 36);
        assert_eq!((listed[0].0, listed[35].0), ((-3, -3), (2, 2)));
        // The real folder's name is the documented one.
        if let Some(d) = default_map_dir() {
            assert!(d.ends_with(Path::new("VodkaEdit").join("map")));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! The overview of the whole map (`docs/MAP-SCAN.md`, "The overview"): one
//! cell every 16 m with a height and a look (ground, buildings, plants or
//! water, and a colour) worked out from the tiles' full detail, kept in
//! `overview.vmo` in the tile folder with an index of the tiles it was made
//! from, updated when tiles are added, changed or removed, and drawn as a few
//! large meshes of blocks (built cells stand apart with walls, the rest joins
//! smoothly), with the sea around and between the tiles.
//!
//! The file (little-endian; the editor's own, see `editor/README.md`):
//!
//! | Offset | Type | Meaning |
//! |---|---|---|
//! | 0 | 4 bytes | `VMO2` (`VMO1`, heights only, is built again) |
//! | 4 | u32 | cells per tile side, 8 (one every 16 m) |
//! | 8 | i32, i32 | the tile index of the grid's south-west tile |
//! | 16 | u32, u32 | the grid's width and height in tiles |
//! | 24 | u32 | `m`: entries in the tile index |
//! | 28 | u32 | the look's version ([`LOOK_VERSION`]); another one is built again |
//! | 32 | `m` * 20 bytes | per tile: i32 ix, i32 iy, u64 file stamp, u32 flags (1: read) |
//! | then | `(w*8) * (h*8)` * 8 bytes | per cell, row by row from the south: f32 height (NaN: none), u32 look (bytes r, g, b, kind) |

use crate::terrain::{self, Blocky, Cells, Kind, Tile, TileKey, SEA_LEVEL, TILE};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};
use vodka_view3d::{MeshData, MeshInstance};

pub const FILE_NAME: &str = "overview.vmo";
pub const MAGIC: &[u8; 4] = b"VMO2";
/// Cells per tile side: one every 16 m.
pub const CELLS: u32 = 8;
/// The side of a cell, metres.
pub const STEP: f64 = TILE / CELLS as f64;
/// Tiles per side of one overview mesh (128 by 128 cells).
pub const CHUNK_TILES: i32 = 16;
/// How far the sea reaches beyond the map's box, metres (the view sees 20 km).
pub const SEA_MARGIN: f64 = 12_000.0;
/// Built cells stand apart from neighbours further than this in height.
const BUILT_STEP: f32 = 1.5;
/// Everything else joins smoothly.
const SMOOTH: f32 = 1.0e9;
const HEADER: usize = 32;
const ENTRY: usize = 20;
const CELL_BYTES: usize = 8;
/// How the cells are worked out from the tiles ([`terrain::look`]); a file
/// made another way is built again. Raise it when the look changes.
pub const LOOK_VERSION: u32 = 6;

/// One tile in the overview's index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The file's time and length when it was read (see [`stamp_of`]).
    pub stamp: u64,
    /// The file could be read (a broken file is remembered so it is not read
    /// again until it changes).
    pub ok: bool,
}

/// A file's time and length as one number; it changes when the file does.
pub fn stamp_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ meta.len().rotate_left(48)
}

/// A cell's look in four bytes: r, g, b (sRGB) and the kind.
pub fn pack(kind: Kind, c: [f32; 3]) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) | (b(c[1]) << 8) | (b(c[2]) << 16) | ((kind.to_u8() as u32) << 24)
}

pub fn kind_of(look: u32) -> Kind {
    Kind::from_u8((look >> 24) as u8)
}

pub fn color_of(look: u32) -> [f32; 3] {
    [(look & 255) as f32 / 255.0, ((look >> 8) & 255) as f32 / 255.0, ((look >> 16) & 255) as f32 / 255.0]
}

/// One cell of the overview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// The height drawn: a roof for built cells, the sea for water, else the
    /// ground (lifted a little under trees). NaN: nothing.
    pub z: f32,
    pub look: u32,
}

impl Cell {
    pub const NONE: Cell = Cell { z: f32::NAN, look: 0 };
}

/// The overview's cells of a tile, 8 by 8 row by row from the south, worked
/// out from its full-detail look: a cell that is mostly water is water, one
/// that is a good part built is the roof (the middle height of the built
/// samples), anything else the bare ground with its plants; the colour is the
/// mean of the samples of that sort.
pub fn tile_cells(t: &Tile) -> Vec<Cell> {
    let l = terrain::look(t);
    let n = l.n;
    let c = CELLS as usize;
    let mut out = Vec::with_capacity(c * c);
    let mut built_z: Vec<f32> = Vec::new();
    for b in 0..c {
        for a in 0..c {
            let (i0, i1) = (a * (n - 1) / c, (a + 1) * (n - 1) / c);
            let (j0, j1) = (b * (n - 1) / c, (b + 1) * (n - 1) / c);
            let mut count = [0u32; 5];
            let mut col = [[0.0f32; 3]; 5];
            let mut land_col = [0.0f32; 3];
            let mut ground_sum = 0.0f32;
            let mut plant_rise = 0.0f32;
            built_z.clear();
            for j in j0..j1.max(j0 + 1) {
                for i in i0..i1.max(i0 + 1) {
                    let k = j * n + i;
                    let kind = l.kind[k];
                    let ki = kind.to_u8() as usize;
                    count[ki] += 1;
                    for e in 0..3 {
                        col[ki][e] += l.top[k][e];
                    }
                    match kind {
                        Kind::None | Kind::Water => {}
                        _ => {
                            for e in 0..3 {
                                land_col[e] += l.top[k][e];
                            }
                            ground_sum += l.ground[k];
                            if kind == Kind::Built {
                                built_z.push(l.z[k]);
                            }
                            if kind == Kind::Plant {
                                plant_rise += l.z[k] - l.ground[k];
                            }
                        }
                    }
                }
            }
            let (water, built, plant) = (count[4], count[2], count[3]);
            let known = count.iter().sum::<u32>() - count[0];
            let land = known - water;
            let mean = |s: [f32; 3], k: u32| terrain::scale3(s, 1.0 / k.max(1) as f32);
            let cell = if known == 0 {
                Cell::NONE
            } else if water * 2 >= known {
                Cell { z: SEA_LEVEL, look: pack(Kind::Water, mean(col[4], water)) }
            } else if built as f32 >= 0.35 * known as f32 {
                built_z.sort_by(f32::total_cmp);
                let z = built_z[built_z.len() / 2];
                Cell { z, look: pack(Kind::Built, mean(col[2], built)) }
            } else {
                let lift = 0.5 * plant_rise / land.max(1) as f32;
                let kind = if plant * 2 >= land { Kind::Plant } else { Kind::Ground };
                Cell { z: ground_sum / land as f32 + lift, look: pack(kind, mean(land_col, land)) }
            };
            out.push(cell);
        }
    }
    out
}

/// The cells of every tile there is.
#[derive(Clone, Debug)]
pub struct Overview {
    /// The tile index of the south-west tile of the grid.
    pub origin: TileKey,
    /// Width and height of the grid in tiles.
    pub w: u32,
    pub h: u32,
    pub tiles: BTreeMap<TileKey, Entry>,
    /// `(w * 8) * (h * 8)` cells, row by row from the south.
    pub cells: Vec<Cell>,
    /// One flag per tile of the grid (row by row): a readable tile is in it.
    present: Vec<bool>,
}

/// Equal when everything is, heights bit for bit (so NaN equals NaN).
impl PartialEq for Overview {
    fn eq(&self, o: &Overview) -> bool {
        (self.origin, self.w, self.h) == (o.origin, o.w, o.h)
            && self.tiles == o.tiles
            && self.present == o.present
            && self.cells.len() == o.cells.len()
            && self.cells.iter().zip(&o.cells).all(|(a, b)| a.z.to_bits() == b.z.to_bits() && a.look == b.look)
    }
}

impl Default for Overview {
    fn default() -> Self {
        Overview { origin: (0, 0), w: 0, h: 0, tiles: BTreeMap::new(), cells: Vec::new(), present: Vec::new() }
    }
}

/// What one update did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    /// Files that could not be read.
    pub errors: Vec<String>,
    /// The tiles whose cells changed (added, changed or removed).
    pub touched: Vec<TileKey>,
}

impl Update {
    pub fn is_empty(&self) -> bool {
        self.touched.is_empty()
    }
}

/// Reads and works out the cells of tiles, on several threads.
fn read_cells(dir: &Path, keys: &[TileKey]) -> Vec<Result<Vec<Cell>, String>> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8).min(keys.len().max(1));
    let one = |key: TileKey| Tile::read(&dir.join(terrain::file_name(key))).map(|t| tile_cells(&t));
    if threads <= 1 {
        return keys.iter().map(|k| one(*k)).collect();
    }
    let mut out: Vec<Option<Result<Vec<Cell>, String>>> = (0..keys.len()).map(|_| None).collect();
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let one = &one;
                s.spawn(move || keys.iter().enumerate().skip(t).step_by(threads).map(|(i, k)| (i, one(*k))).collect::<Vec<_>>())
            })
            .collect();
        for h in handles {
            for (i, r) in h.join().unwrap_or_default() {
                out[i] = Some(r);
            }
        }
    });
    out.into_iter().map(|r| r.unwrap_or_else(|| Err("a map overview thread failed".into()))).collect()
}

impl Overview {
    /// Cells per row.
    pub fn stride(&self) -> usize {
        (self.w * CELLS) as usize
    }

    /// Rows of cells.
    pub fn rows(&self) -> usize {
        (self.h * CELLS) as usize
    }

    /// The tiles that were read.
    pub fn tile_count(&self) -> usize {
        self.tiles.values().filter(|e| e.ok).count()
    }

    fn slot(&self, key: TileKey) -> Option<usize> {
        let (i, j) = (key.0 - self.origin.0, key.1 - self.origin.1);
        (i >= 0 && j >= 0 && (i as u32) < self.w && (j as u32) < self.h).then(|| j as usize * self.w as usize + i as usize)
    }

    /// Whether a readable tile is in the overview.
    pub fn has(&self, key: TileKey) -> bool {
        self.slot(key).is_some_and(|s| self.present[s])
    }

    /// The cell at grid cell (gi, gj).
    pub fn cell(&self, gi: usize, gj: usize) -> Cell {
        self.cells[gj * self.stride() + gi]
    }

    /// Makes the grid cover the tiles `lo..=hi` as well (a new grid, the old
    /// cells copied over).
    fn cover(&mut self, lo: TileKey, hi: TileKey) {
        let (lo, hi) = if self.w == 0 {
            (lo, hi)
        } else {
            let old_hi = (self.origin.0 + self.w as i32 - 1, self.origin.1 + self.h as i32 - 1);
            ((lo.0.min(self.origin.0), lo.1.min(self.origin.1)), (hi.0.max(old_hi.0), hi.1.max(old_hi.1)))
        };
        let (w, h) = ((hi.0 - lo.0 + 1) as u32, (hi.1 - lo.1 + 1) as u32);
        if (lo, w, h) == (self.origin, self.w, self.h) {
            return;
        }
        let mut next = Overview {
            origin: lo,
            w,
            h,
            tiles: std::mem::take(&mut self.tiles),
            cells: vec![Cell::NONE; ((w * CELLS) * (h * CELLS)) as usize],
            present: vec![false; (w * h) as usize],
        };
        if self.w > 0 {
            let (di, dj) = (
                ((self.origin.0 - lo.0) as u32 * CELLS) as usize,
                ((self.origin.1 - lo.1) as u32 * CELLS) as usize,
            );
            let (os, ns) = (self.stride(), next.stride());
            for r in 0..self.rows() {
                let at = (r + dj) * ns + di;
                next.cells[at..at + os].copy_from_slice(&self.cells[r * os..(r + 1) * os]);
            }
            for j in 0..self.h as i32 {
                for i in 0..self.w as i32 {
                    if self.present[j as usize * self.w as usize + i as usize] {
                        let s = next.slot((self.origin.0 + i, self.origin.1 + j)).unwrap();
                        next.present[s] = true;
                    }
                }
            }
        }
        *self = next;
    }

    /// The first cell of a tile in the grid.
    fn base(&self, key: TileKey) -> (usize, usize) {
        (((key.0 - self.origin.0) as u32 * CELLS) as usize, ((key.1 - self.origin.1) as u32 * CELLS) as usize)
    }

    /// Puts a tile's cells in (the grid must cover it).
    fn put(&mut self, key: TileKey, cells: &[Cell]) {
        let Some(slot) = self.slot(key) else { return };
        let stride = self.stride();
        let (bi, bj) = self.base(key);
        let c = CELLS as usize;
        for b in 0..c {
            self.cells[(bj + b) * stride + bi..(bj + b) * stride + bi + c].copy_from_slice(&cells[b * c..(b + 1) * c]);
        }
        self.present[slot] = true;
    }

    /// Takes a tile out: its cells go.
    fn take_out(&mut self, key: TileKey) {
        let Some(slot) = self.slot(key) else { return };
        self.present[slot] = false;
        let stride = self.stride();
        let (bi, bj) = self.base(key);
        let c = CELLS as usize;
        for b in 0..c {
            self.cells[(bj + b) * stride + bi..(bj + b) * stride + bi + c].fill(Cell::NONE);
        }
    }

    /// Brings the overview in line with `listing` (every tile file there is,
    /// with its stamp): reads new and changed tiles from `dir`, takes out
    /// gone ones. Tiles whose stamp did not change are not read.
    pub fn update(&mut self, dir: &Path, listing: &[(TileKey, u64)]) -> Update {
        let mut u = Update::default();
        let now: HashMap<TileKey, u64> = listing.iter().copied().collect();
        let gone: Vec<TileKey> = self.tiles.keys().filter(|k| !now.contains_key(k)).copied().collect();
        for k in gone {
            if self.tiles.remove(&k).is_some_and(|e| e.ok) {
                self.take_out(k);
                u.removed += 1;
                u.touched.push(k);
            }
        }
        let todo: Vec<(TileKey, u64)> = listing.iter().filter(|(k, s)| self.tiles.get(k).map(|e| e.stamp) != Some(*s)).copied().collect();
        if todo.is_empty() {
            return u;
        }
        let lo = todo.iter().fold(todo[0].0, |a, (k, _)| (a.0.min(k.0), a.1.min(k.1)));
        let hi = todo.iter().fold(todo[0].0, |a, (k, _)| (a.0.max(k.0), a.1.max(k.1)));
        self.cover(lo, hi);
        let keys: Vec<TileKey> = todo.iter().map(|(k, _)| *k).collect();
        for ((key, stamp), result) in todo.into_iter().zip(read_cells(dir, &keys)) {
            let had = self.tiles.get(&key).is_some_and(|e| e.ok);
            match result {
                Ok(cells) => {
                    self.put(key, &cells);
                    self.tiles.insert(key, Entry { stamp, ok: true });
                    if had {
                        u.changed += 1;
                    } else {
                        u.added += 1;
                    }
                    u.touched.push(key);
                }
                Err(e) => {
                    if had {
                        self.take_out(key);
                        u.touched.push(key);
                    }
                    self.tiles.insert(key, Entry { stamp, ok: false });
                    u.errors.push(e);
                }
            }
        }
        u
    }

    /// The height drawn at a world point (the cell it is in: a roof, the
    /// ground or the sea's surface); `None` outside the tiles it has.
    pub fn height_at(&self, x: f64, y: f64) -> Option<f32> {
        if !self.has(terrain::tile_index(x, y)) {
            return None;
        }
        let [ox, oy] = terrain::tile_origin(self.origin);
        let (gi, gj) = (((x - ox) / STEP).floor() as usize, ((y - oy) / STEP).floor() as usize);
        let z = self.cell(gi.min(self.stride() - 1), gj.min(self.rows() - 1)).z;
        z.is_finite().then_some(z)
    }

    /// Cells that have something.
    pub fn sample_count(&self) -> usize {
        self.cells.iter().filter(|c| c.z.is_finite()).count()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(HEADER + self.tiles.len() * ENTRY + self.cells.len() * CELL_BYTES);
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&CELLS.to_le_bytes());
        b.extend_from_slice(&self.origin.0.to_le_bytes());
        b.extend_from_slice(&self.origin.1.to_le_bytes());
        b.extend_from_slice(&self.w.to_le_bytes());
        b.extend_from_slice(&self.h.to_le_bytes());
        b.extend_from_slice(&(self.tiles.len() as u32).to_le_bytes());
        b.extend_from_slice(&LOOK_VERSION.to_le_bytes());
        for (k, e) in &self.tiles {
            b.extend_from_slice(&k.0.to_le_bytes());
            b.extend_from_slice(&k.1.to_le_bytes());
            b.extend_from_slice(&e.stamp.to_le_bytes());
            b.extend_from_slice(&(e.ok as u32).to_le_bytes());
        }
        for c in &self.cells {
            b.extend_from_slice(&c.z.to_le_bytes());
            b.extend_from_slice(&c.look.to_le_bytes());
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<Overview, String> {
        if b.len() < HEADER || &b[0..4] != MAGIC {
            return Err("not an overview (no VMO2)".into());
        }
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let i32_at = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        if u32_at(4) != CELLS {
            return Err(format!("{} cells per tile, expected {CELLS}", u32_at(4)));
        }
        if u32_at(28) != LOOK_VERSION {
            return Err(format!("made with look {}, this is look {LOOK_VERSION}", u32_at(28)));
        }
        let origin = (i32_at(8), i32_at(12));
        let (w, h, m) = (u32_at(16), u32_at(20), u32_at(24) as usize);
        if w > 100_000 || h > 100_000 || (w == 0) != (h == 0) {
            return Err(format!("bad size {w} by {h} tiles"));
        }
        let count = (w as usize * CELLS as usize) * (h as usize * CELLS as usize);
        let want = HEADER + m * ENTRY + count * CELL_BYTES;
        if b.len() != want {
            return Err(format!("{} bytes, expected {want}", b.len()));
        }
        let mut ov = Overview { origin, w, h, tiles: BTreeMap::new(), cells: Vec::with_capacity(count), present: vec![false; (w * h) as usize] };
        for k in 0..m {
            let o = HEADER + k * ENTRY;
            let key = (i32_at(o), i32_at(o + 4));
            let stamp = u64::from_le_bytes(b[o + 8..o + 16].try_into().unwrap());
            let ok = u32_at(o + 16) & 1 == 1;
            if ok {
                let s = ov.slot(key).ok_or_else(|| format!("tile {key:?} outside the grid"))?;
                ov.present[s] = true;
            }
            ov.tiles.insert(key, Entry { stamp, ok });
        }
        let base = HEADER + m * ENTRY;
        ov.cells.extend((0..count).map(|k| {
            let o = base + k * CELL_BYTES;
            Cell { z: f32::from_le_bytes(b[o..o + 4].try_into().unwrap()), look: u32_at(o + 4) }
        }));
        Ok(ov)
    }

    /// Reads `overview.vmo` from `dir`; a missing, old or broken file gives
    /// an empty overview (it is then built again from the tiles).
    pub fn load(dir: &Path) -> Overview {
        std::fs::read(dir.join(FILE_NAME)).ok().and_then(|b| Overview::from_bytes(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        terrain::write_replacing(&dir.join(FILE_NAME), &self.to_bytes(), false)
    }
}

/// Every tile file in `dir` with its stamp, sorted.
pub fn list_tiles(dir: &Path) -> std::io::Result<Vec<(TileKey, u64)>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let Ok(e) = e else { continue };
        let name = e.file_name();
        let Some(key) = name.to_str().and_then(terrain::parse_file_name) else { continue };
        if let Ok(meta) = e.metadata() {
            if meta.is_file() {
                out.push((key, stamp_of(&meta)));
            }
        }
    }
    out.sort();
    Ok(out)
}

// ---------------------------------------------------------------------------
// Meshes

/// The chunk (one mesh) a tile belongs to.
pub fn chunk_of(key: TileKey) -> (i32, i32) {
    (key.0.div_euclid(CHUNK_TILES), key.1.div_euclid(CHUNK_TILES))
}

/// One overview mesh: the blocks of its square of tiles, the triangles
/// grouped by tile so that tiles drawn in full detail can be left out.
#[derive(Clone, Debug)]
pub struct Chunk {
    pub key: (i32, i32),
    /// World x, y of the mesh's origin (the chunk's south-west corner).
    pub x0: f64,
    pub y0: f64,
    /// Every triangle of the chunk.
    pub full: Arc<MeshData>,
    /// Each tile's triangles: a range of `full.indices`. The walls on a
    /// tile's edges are in both tiles' ranges, so they stay when one of the
    /// two is drawn in full detail.
    pub tiles: Vec<(TileKey, std::ops::Range<usize>)>,
    /// Changes whenever the chunk is built again.
    pub build: u64,
}

impl Chunk {
    /// The mesh without the triangles of the tiles in `skip`.
    pub fn mesh_without(&self, skip: &HashSet<TileKey>) -> Arc<MeshData> {
        if !self.tiles.iter().any(|(k, _)| skip.contains(k)) {
            return self.full.clone();
        }
        let mut indices = Vec::with_capacity(self.full.indices.len());
        for (k, r) in &self.tiles {
            if !skip.contains(k) {
                indices.extend_from_slice(&self.full.indices[r.clone()]);
            }
        }
        Arc::new(MeshData {
            positions: self.full.positions.clone(),
            normals: self.full.normals.clone(),
            colors: self.full.colors.clone(),
            uvs: self.full.uvs.clone(),
            layers: None,
            indices,
        })
    }

    /// The tiles of `skip` this chunk has, sorted (they make the mesh's version).
    pub fn skipped(&self, skip: &HashSet<TileKey>) -> Vec<TileKey> {
        let mut k: Vec<TileKey> = self.tiles.iter().map(|(k, _)| *k).filter(|k| skip.contains(k)).collect();
        k.sort();
        k
    }
}

/// How a grid cell is drawn: its height, how far it joins its neighbours
/// and its colour. Cells of tiles that are not there are open sea.
fn draw_cell(ov: &Overview, gi: i64, gj: i64) -> (f32, f32, [f32; 3], Kind) {
    let sea = (SEA_LEVEL, 0.0, terrain::DEEP, Kind::Water);
    if gi < 0 || gj < 0 || gi >= ov.stride() as i64 || gj >= ov.rows() as i64 {
        return sea;
    }
    let c = CELLS as i64;
    if !ov.has((ov.origin.0 + (gi / c) as i32, ov.origin.1 + (gj / c) as i32)) {
        return sea;
    }
    let cell = ov.cell(gi as usize, gj as usize);
    let kind = kind_of(cell.look);
    let tol = if kind == Kind::Built { BUILT_STEP } else { SMOOTH };
    (cell.z, tol, color_of(cell.look), kind)
}

/// A tile drawn as one flat square of sea: not there, or all water.
fn all_sea(ov: &Overview, key: TileKey) -> bool {
    if !ov.has(key) {
        return true;
    }
    let (bi, bj) = ov.base(key);
    let c = CELLS as usize;
    (0..c).all(|b| (0..c).all(|a| kind_of(ov.cell(bi + a, bj + b).look) == Kind::Water))
}

/// Builds the mesh of one chunk from the overview: positions relative to
/// the chunk's south-west corner, z the world height; blocks with walls for
/// built cells, smooth ground, water at sea level and one square per tile of
/// open sea (see [`terrain::Blocky`]; the cells around the chunk count, so
/// neighbouring chunks meet). `None` when the chunk is outside the grid.
pub fn build_chunk(ov: &Overview, key: (i32, i32), build: u64) -> Option<Chunk> {
    if ov.w == 0 {
        return None;
    }
    let t_lo = (key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
    // The part of the chunk inside the grid, in tiles.
    let lo = (t_lo.0.max(ov.origin.0), t_lo.1.max(ov.origin.1));
    let hi = ((t_lo.0 + CHUNK_TILES).min(ov.origin.0 + ov.w as i32), (t_lo.1 + CHUNK_TILES).min(ov.origin.1 + ov.h as i32));
    if lo.0 >= hi.0 || lo.1 >= hi.1 {
        return None;
    }
    let c = CELLS as i64;
    // The cells drawn and one more all round, in grid cells.
    let gi0 = (lo.0 - ov.origin.0) as i64 * c - 1;
    let gj0 = (lo.1 - ov.origin.1) as i64 * c - 1;
    let w = ((hi.0 - lo.0) as i64 * c + 2) as usize;
    let h = ((hi.1 - lo.1) as i64 * c + 2) as usize;
    let [x0, y0] = terrain::tile_origin(t_lo);
    let [gx, gy] = terrain::tile_origin(ov.origin);
    let xs: Vec<f32> = (0..=w).map(|a| (gx + (gi0 + a as i64) as f64 * STEP - x0) as f32).collect();
    let ys: Vec<f32> = (0..=h).map(|b| (gy + (gj0 + b as i64) as f64 * STEP - y0) as f32).collect();
    let mut z = vec![f32::NAN; w * h];
    let mut tol = vec![0.0; w * h];
    let mut top = vec![[0.0; 3]; w * h];
    let mut side = vec![[0.0; 3]; w * h];
    let tiles: Vec<TileKey> = (lo.1..hi.1).flat_map(|j| (lo.0..hi.0).map(move |i| (i, j))).collect();
    let sea_tiles: HashSet<TileKey> = tiles.iter().copied().filter(|k| all_sea(ov, *k)).collect();
    for j in 0..h {
        for i in 0..w {
            let (gi, gj) = (gi0 + i as i64, gj0 + j as i64);
            let (cz, ct, col, kind) = draw_cell(ov, gi, gj);
            let k = j * w + i;
            let tile = (ov.origin.0 + gi.div_euclid(c) as i32, ov.origin.1 + gj.div_euclid(c) as i32);
            // Cells of a tile drawn as one square of sea join nothing else.
            let flat = !ov.has(tile) || sea_tiles.contains(&tile);
            z[k] = cz;
            tol[k] = if flat { 0.0 } else { ct };
            top[k] = col;
            side[k] = terrain::side_color(kind, col);
        }
    }
    let mut b = Blocky::new(Cells { w, h, xs: &xs, ys: &ys, z: &z, tol: &tol, top: &top, side: &side });
    let mut m = MeshData::default();
    let mut ranges = Vec::with_capacity(tiles.len());
    for key in tiles {
        let start = m.indices.len();
        let i0 = ((key.0 - lo.0) as i64 * c + 1) as usize;
        let j0 = ((key.1 - lo.1) as i64 * c + 1) as usize;
        let (i1, j1) = (i0 + c as usize, j0 + c as usize);
        if sea_tiles.contains(&key) {
            // One square at sea level, the mean colour of its cells.
            let mut col = [0.0; 3];
            for j in j0..j1 {
                for i in i0..i1 {
                    for e in 0..3 {
                        col[e] += top[j * w + i][e];
                    }
                }
            }
            let col = terrain::scale3(col, 1.0 / (c * c) as f32);
            let base = m.positions.len() as u32;
            for (x, y) in [(xs[i0], ys[j0]), (xs[i1], ys[j0]), (xs[i1], ys[j1]), (xs[i0], ys[j1])] {
                m.positions.push([x, y, SEA_LEVEL]);
                m.normals.push([0.0, 0.0, 1.0]);
                m.colors.push(col);
            }
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            b.tops(&mut m, i0, i1, j0, j1);
            b.walls(&mut m, i0, i1, j0, j1);
        }
        ranges.push((key, start..m.indices.len()));
    }
    Some(Chunk { key, x0, y0, full: Arc::new(m), tiles: ranges, build })
}

/// Every chunk the grid touches (tiles that are not there are sea).
pub fn chunk_keys(ov: &Overview) -> Vec<(i32, i32)> {
    if ov.w == 0 {
        return Vec::new();
    }
    let lo = chunk_of(ov.origin);
    let hi = chunk_of((ov.origin.0 + ov.w as i32 - 1, ov.origin.1 + ov.h as i32 - 1));
    (lo.1..=hi.1).flat_map(|j| (lo.0..=hi.0).map(move |i| (i, j))).collect()
}

/// The chunks whose meshes change when `touched` tiles changed: their own
/// and those next to them (corners and walls look one cell across).
pub fn chunks_touched(touched: &[TileKey]) -> HashSet<(i32, i32)> {
    let mut out = HashSet::new();
    for k in touched {
        for dj in -1..=1 {
            for di in -1..=1 {
                out.insert(chunk_of((k.0 + di, k.1 + dj)));
            }
        }
    }
    out
}

/// The sea around the grid: four flat strips [`SEA_MARGIN`] wide at sea
/// level, in a frame whose origin is the grid's south-west corner. `None`
/// for an empty overview.
pub fn sea_frame(ov: &Overview) -> Option<MeshData> {
    if ov.w == 0 {
        return None;
    }
    let (w, h) = (ov.w as f64 * TILE, ov.h as f64 * TILE);
    let m = SEA_MARGIN;
    let rects = [(-m, -m, w + m, 0.0), (-m, h, w + m, h + m), (-m, 0.0, 0.0, h), (w, 0.0, w + m, h)];
    let mut out = MeshData::default();
    for (xa, ya, xb, yb) in rects {
        let base = out.positions.len() as u32;
        for (x, y) in [(xa, ya), (xb, ya), (xb, yb), (xa, yb)] {
            out.positions.push([x as f32, y as f32, SEA_LEVEL]);
            out.normals.push([0.0, 0.0, 1.0]);
            out.colors.push(terrain::DEEP);
        }
        out.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Some(out)
}

/// The 3D view's mesh id of a chunk.
pub fn mesh_id(key: (i32, i32)) -> u64 {
    const TAG: u64 = 0x4F << 56;
    TAG | (((key.0 as u32 as u64) & 0x0FFF_FFFF) << 28) | ((key.1 as u32 as u64) & 0x0FFF_FFFF)
}

/// The 3D view's mesh id of the sea around the map.
pub const SEA_ID: u64 = 0x53 << 56;

/// A small hash of a chunk's build and the tiles left out of it.
pub fn version_of(build: u64, skipped: &[TileKey]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ build;
    for k in skipped {
        for v in [k.0 as u32 as u64, k.1 as u32 as u64] {
            h ^= v;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
    h
}

// ---------------------------------------------------------------------------
// Building, in one go (console) or on a worker thread (the editor)

/// The overview with its meshes, as the view uses it.
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub overview: Arc<Overview>,
    pub chunks: Vec<Arc<Chunk>>,
    /// The sea around the grid (origin: the grid's south-west corner).
    pub sea: Option<Arc<MeshData>>,
}

impl Built {
    pub fn vertex_count(&self) -> usize {
        self.chunks.iter().map(|c| c.full.positions.len()).sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.chunks.iter().map(|c| c.full.indices.len() / 3).sum()
    }

    /// Roughly the bytes held: cells and meshes.
    pub fn bytes(&self) -> usize {
        self.overview.cells.len() * CELL_BYTES
            + self.chunks.iter().map(|c| c.full.positions.len() * 36 + c.full.indices.len() * 4).sum::<usize>()
    }
}

/// How long the steps took.
#[derive(Clone, Debug, Default)]
pub struct Timing {
    pub list: Duration,
    pub read: Duration,
    pub meshes: Duration,
    pub save: Duration,
}

/// Brings `built` up to date with the folder: loads `overview.vmo` the first
/// time (`built` empty), reads the tiles that are new or changed, rebuilds the
/// meshes that changed and saves the file when anything changed. Returns
/// what changed and the times.
pub fn refresh(dir: &Path, built: &mut Built, first: bool, next_build: &mut u64) -> Result<(Update, Timing), String> {
    refresh_with(dir, built, first, first, next_build)
}

/// [`refresh`]; `use_file`: start from `overview.vmo` (else from nothing).
fn refresh_with(dir: &Path, built: &mut Built, first: bool, use_file: bool, next_build: &mut u64) -> Result<(Update, Timing), String> {
    let mut timing = Timing::default();
    let t = Instant::now();
    let listing = match list_tiles(dir) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    timing.list = t.elapsed();
    let t = Instant::now();
    let mut ov = if use_file {
        Overview::load(dir)
    } else if first {
        Overview::default()
    } else {
        (*built.overview).clone()
    };
    let from_file = first && ov.w > 0;
    let grid = (ov.origin, ov.w, ov.h);
    let u = ov.update(dir, &listing);
    timing.read = t.elapsed();
    let t = Instant::now();
    if first || !u.is_empty() {
        // A grown grid moves the sea at its edges: everything is built again.
        let regrid = grid != (ov.origin, ov.w, ov.h);
        let dirty: Option<HashSet<(i32, i32)>> = if first || regrid { None } else { Some(chunks_touched(&u.touched)) };
        let old: HashMap<(i32, i32), Arc<Chunk>> = built.chunks.iter().map(|c| (c.key, c.clone())).collect();
        let keys = chunk_keys(&ov);
        let mut chunks = Vec::with_capacity(keys.len());
        for k in keys {
            let keep = dirty.as_ref().is_some_and(|d| !d.contains(&k));
            match (keep, old.get(&k)) {
                (true, Some(c)) => chunks.push(c.clone()),
                _ => {
                    *next_build += 1;
                    if let Some(c) = build_chunk(&ov, k, *next_build) {
                        chunks.push(Arc::new(c));
                    }
                }
            }
        }
        built.chunks = chunks;
        built.sea = sea_frame(&ov).map(Arc::new);
    }
    timing.meshes = t.elapsed();
    let t = Instant::now();
    // Saved when anything changed, or the first time without a file.
    if !u.is_empty() || (first && !from_file && !listing.is_empty()) || (!u.errors.is_empty()) {
        if let Err(e) = ov.save(dir) {
            built.overview = Arc::new(ov);
            return Err(format!("could not save {}: {e}", dir.join(FILE_NAME).display()));
        }
    }
    timing.save = t.elapsed();
    built.overview = Arc::new(ov);
    Ok((u, timing))
}

/// The full-detail meshes of some tiles, for `--map-stats`: the 32 tiles
/// with the most built cells (the densest town) and every 64th tile, each
/// read, looked at and meshed; the counts the earlier smooth mesh (one vertex
/// per sample, two triangles per square) had for the same tiles beside them.
fn detail_stats(dir: &Path, ov: &Overview) -> Vec<String> {
    let mut by_built: Vec<(usize, TileKey)> = ov
        .tiles
        .iter()
        .filter(|(k, e)| e.ok && ov.has(**k))
        .map(|(k, _)| {
            let (bi, bj) = ov.base(*k);
            let c = CELLS as usize;
            let built = (0..c * c).filter(|q| kind_of(ov.cell(bi + q % c, bj + q / c).look) == Kind::Built).count();
            (built, *k)
        })
        .collect();
    let every: Vec<TileKey> = by_built.iter().map(|(_, k)| *k).step_by(64).collect();
    by_built.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let town: Vec<TileKey> = by_built.iter().take(32).map(|(_, k)| *k).collect();
    let mut out = Vec::new();
    for (name, keys) in [("densest town", town), ("every 64th tile", every)] {
        let (mut v, mut t, mut vmax, mut tmax, mut ov_v, mut ov_t, mut secs, mut slowest) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0f64, 0f64);
        let mut count = 0usize;
        for k in &keys {
            let Ok(tile) = Tile::read(&dir.join(terrain::file_name(*k))) else { continue };
            let start = Instant::now();
            let m = terrain::tile_mesh(&tile);
            let s = start.elapsed().as_secs_f64();
            secs += s;
            slowest = slowest.max(s);
            v += m.positions.len();
            t += m.indices.len() / 3;
            vmax = vmax.max(m.positions.len());
            tmax = tmax.max(m.indices.len() / 3);
            let n = tile.n as usize;
            let ok = |i: usize, j: usize| tile.heights[j * n + i].is_finite();
            ov_v += tile.heights.iter().filter(|h| h.is_finite()).count();
            for j in 0..n - 1 {
                for i in 0..n - 1 {
                    ov_t += (ok(i, j) && ok(i + 1, j) && ok(i + 1, j + 1)) as usize + (ok(i, j) && ok(i + 1, j + 1) && ok(i, j + 1)) as usize;
                }
            }
            count += 1;
        }
        if count == 0 {
            continue;
        }
        out.push(format!(
            "Detail meshes, {name} ({count} tiles): {} vertices, {} triangles a tile on average (at most {vmax}, {tmax}); the smooth mesh had {}, {}; {:.2} ms a tile to work out and mesh (slowest {:.2} ms)",
            v / count,
            t / count,
            ov_v / count,
            ov_t / count,
            secs * 1000.0 / count as f64,
            slowest * 1000.0
        ));
    }
    out
}

/// `--map-stats`: the tiles in `dir`, the box they cover, and the overview
/// built from them (from nothing with `fresh`, else brought up to date from
/// `overview.vmo`), with times and sizes, and the full-detail meshes of some
/// tiles. The overview file is written.
pub fn stats(dir: &Path, fresh: bool) -> Result<Vec<String>, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }
    let mut out = Vec::new();
    let mut built = Built::default();
    let mut next = 0;
    let t = Instant::now();
    let (u, timing) = refresh_with(dir, &mut built, true, !fresh, &mut next)?;
    let total = t.elapsed();
    let ov = &built.overview;
    let read: Vec<&TileKey> = ov.tiles.iter().filter(|(_, e)| e.ok).map(|(k, _)| k).collect();
    out.push(format!("Tiles: {} in {} ({} could not be read)", ov.tiles.len(), dir.display(), ov.tiles.len() - read.len()));
    if let (Some(lo), Some(hi)) = (
        read.iter().map(|k| (k.0, k.1)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))),
        read.iter().map(|k| (k.0, k.1)).reduce(|a, b| (a.0.max(b.0), a.1.max(b.1))),
    ) {
        let [x0, y0] = terrain::tile_origin(lo);
        let [x1, y1] = terrain::tile_origin((hi.0 + 1, hi.1 + 1));
        out.push(format!(
            "Box: x {x0} to {x1}, y {y0} to {y1} ({:.1} by {:.1} km, {} by {} tiles)",
            (x1 - x0) / 1000.0,
            (y1 - y0) / 1000.0,
            hi.0 - lo.0 + 1,
            hi.1 - lo.1 + 1
        ));
    }
    let how = if fresh { "built from nothing" } else { "brought up to date from overview.vmo" };
    out.push(format!(
        "Overview {how} in {:.2} s: listing {:.0} ms, reading {} tiles {:.0} ms, meshes {:.0} ms, saving {:.0} ms",
        total.as_secs_f64(),
        timing.list.as_secs_f64() * 1000.0,
        u.added + u.changed,
        timing.read.as_secs_f64() * 1000.0,
        timing.meshes.as_secs_f64() * 1000.0,
        timing.save.as_secs_f64() * 1000.0
    ));
    let mut kinds = [0usize; 5];
    for c in &ov.cells {
        if c.z.is_finite() {
            kinds[kind_of(c.look).to_u8() as usize] += 1;
        }
    }
    out.push(format!(
        "Cells: {} by {} (one per {STEP} m), {} with something: ground {}, built {}, plants {}, water {}",
        ov.stride(),
        ov.rows(),
        ov.sample_count(),
        kinds[1],
        kinds[2],
        kinds[3],
        kinds[4]
    ));
    let largest = built.chunks.iter().map(|c| c.full.positions.len()).max().unwrap_or(0);
    out.push(format!(
        "Meshes: {} of up to {CHUNK_TILES} by {CHUNK_TILES} tiles, {} vertices, {} triangles, the largest {} vertices",
        built.chunks.len(),
        built.vertex_count(),
        built.triangle_count(),
        largest
    ));
    out.push(format!("Overview in memory: about {:.0} MB (cells and meshes)", built.bytes() as f64 / 1_048_576.0));
    let file = std::fs::metadata(dir.join(FILE_NAME)).map(|m| m.len()).unwrap_or(0);
    out.push(format!("{FILE_NAME}: {:.1} MB", file as f64 / 1_048_576.0));
    out.extend(detail_stats(dir, ov));
    Ok(out)
}

enum Msg {
    Built(Built, Update),
    /// Looked, nothing changed.
    Unchanged,
    Failed(String),
}

/// The overview for the editor: built and updated on a worker thread, drawn
/// with the tiles that are shown in full detail left out.
pub struct OverviewStore {
    dir: Option<PathBuf>,
    worker: Option<(Sender<()>, Receiver<Msg>)>,
    busy: bool,
    built: Built,
    /// When the folder was last looked at.
    asked: Option<Instant>,
    /// Asked to look again as soon as the worker is free.
    again: bool,
    /// Per chunk: the version and mesh last handed out.
    meshes: HashMap<(i32, i32), (u64, Arc<MeshData>)>,
    errors: Vec<String>,
}

/// How often the folder is looked at again for new tiles.
pub const CHECK_EVERY: Duration = Duration::from_secs(20);

impl OverviewStore {
    pub fn new(dir: Option<PathBuf>) -> OverviewStore {
        OverviewStore { dir, worker: None, busy: false, built: Built::default(), asked: None, again: false, meshes: HashMap::new(), errors: Vec::new() }
    }

    /// Look at the folder again soon (tiles were written).
    pub fn refresh(&mut self) {
        self.again = true;
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn overview(&self) -> Arc<Overview> {
        self.built.overview.clone()
    }

    pub fn take_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.errors)
    }

    /// Takes a finished build and asks for the next one when due. Returns
    /// whether the overview changed.
    pub fn update(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if let Some((_, rx)) = &self.worker {
            while let Ok(m) = rx.try_recv() {
                self.busy = false;
                match m {
                    Msg::Built(b, u) => {
                        self.built = b;
                        self.errors.extend(u.errors);
                        changed = true;
                    }
                    Msg::Unchanged => {}
                    Msg::Failed(e) => self.errors.push(e),
                }
            }
        }
        let due = match self.asked {
            None => true,
            Some(t) => now.saturating_duration_since(t) >= CHECK_EVERY || (self.again && now.saturating_duration_since(t) >= Duration::from_secs(3)),
        };
        if due && !self.busy && self.dir.is_some() {
            self.asked = Some(now);
            self.again = false;
            self.ask();
        }
        changed
    }

    fn ask(&mut self) {
        if self.worker.is_none() {
            let Some(dir) = self.dir.clone() else { return };
            let (tx, job_rx) = mpsc::channel::<()>();
            let (done_tx, rx) = mpsc::channel::<Msg>();
            let spawned = std::thread::Builder::new().name("map overview".into()).spawn(move || {
                let mut built = Built::default();
                let mut first = true;
                let mut next_build = 0u64;
                // Ends when the store is dropped.
                while job_rx.recv().is_ok() {
                    let msg = match refresh(&dir, &mut built, first, &mut next_build) {
                        Ok((u, _)) if first || !u.is_empty() || !u.errors.is_empty() => Msg::Built(built.clone(), u),
                        Ok(_) => Msg::Unchanged,
                        Err(e) => Msg::Failed(e),
                    };
                    first = false;
                    if done_tx.send(msg).is_err() {
                        break;
                    }
                }
            });
            if spawned.is_err() {
                self.errors.push("could not start the map overview builder".into());
                self.dir = None;
                return;
            }
            self.worker = Some((tx, rx));
        }
        if let Some((tx, _)) = &self.worker {
            self.busy = tx.send(()).is_ok();
        }
    }

    /// One mesh per chunk and one for the sea around the map, placed in the
    /// scene of a place at `place`, without the tiles in `skip` (they are
    /// drawn in full detail).
    pub fn instances(&mut self, place: [f64; 3], skip: &HashSet<TileKey>) -> Vec<MeshInstance> {
        let mut out = Vec::with_capacity(self.built.chunks.len() + 1);
        let mut keep = HashSet::new();
        for c in &self.built.chunks {
            let version = version_of(c.build, &c.skipped(skip));
            let mesh = match self.meshes.get(&c.key) {
                Some((v, m)) if *v == version => m.clone(),
                _ => {
                    let m = c.mesh_without(skip);
                    self.meshes.insert(c.key, (version, m.clone()));
                    m
                }
            };
            keep.insert(c.key);
            out.push(MeshInstance {
                id: mesh_id(c.key),
                version,
                data: mesh,
                offset: terrain::tile_offset(c.x0, c.y0, place),
                heading: 0.0,
                basis: None,
                surface: vodka_view3d::Surface::StandIn,
                color: eframe::egui::Color32::WHITE,
                texture: None,
            });
        }
        self.meshes.retain(|k, _| keep.contains(k));
        if let Some(sea) = &self.built.sea {
            let ov = &self.built.overview;
            let [x0, y0] = terrain::tile_origin(ov.origin);
            out.push(MeshInstance {
                id: SEA_ID,
                version: version_of(ov.w as u64 | ((ov.h as u64) << 32), &[ov.origin]),
                data: sea.clone(),
                offset: terrain::tile_offset(x0, y0, place),
                heading: 0.0,
                basis: None,
                surface: Default::default(),
                color: eframe::egui::Color32::WHITE,
                texture: None,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{file_name, test_dir};

    fn write(dir: &Path, key: TileKey, f: impl FnMut(f64, f64) -> f32) {
        Tile::from_fn(key, 65, f).write(&dir.join(file_name(key))).unwrap();
    }

    fn build(dir: &Path) -> (Built, Update) {
        let mut b = Built::default();
        let mut n = 0;
        let (u, _) = refresh(dir, &mut b, true, &mut n).unwrap();
        (b, u)
    }

    #[test]
    fn cells_come_from_the_tiles_every_16_m() {
        let dir = test_dir("ov-build");
        // A slope z = 5 + x / 10 + y / 100 over two tiles, and one far tile with a hole.
        let slope = |x: f64, y: f64| (5.0 + x / 10.0 + y / 100.0) as f32;
        write(&dir, (0, 0), slope);
        write(&dir, (1, 0), slope);
        write(&dir, (3, -2), |x, y| if (x - 448.0).abs() < 30.0 && (y + 192.0).abs() < 30.0 { f32::NAN } else { 7.0 });
        std::fs::write(dir.join("t_9_9.vmt"), b"VMT1 broken").unwrap();
        std::fs::write(dir.join("notes.txt"), b"not a tile").unwrap();
        let (b, u) = build(&dir);
        let ov = &b.overview;
        assert_eq!((u.added, u.changed, u.removed, u.errors.len()), (3, 0, 0, 1));
        assert_eq!(ov.tile_count(), 3);
        assert_eq!(ov.origin, (0, -2));
        assert_eq!((ov.w, ov.h), (10, 12), "the broken tile still widens the box");
        assert_eq!(ov.stride(), 80);
        assert!(ov.has((0, 0)) && ov.has((3, -2)) && !ov.has((9, 9)) && !ov.has((2, 0)));
        // A cell is the mean ground of its 8 by 8 samples: the slope at the
        // middle of the first seven sample steps (16 a + 7).
        for (x, y) in [(0.0, 0.0), (16.0, 32.0), (130.0, 64.0), (200.0, 100.0), (255.9, 127.9), (37.5, 5.25)] {
            let h = ov.height_at(x, y).unwrap();
            let (cx, cy) = ((x / 16.0f64).floor() * 16.0 + 7.0, (y / 16.0f64).floor() * 16.0 + 7.0);
            assert!((h - slope(cx, cy)).abs() < 1e-3, "{x} {y}: {h}");
            assert_eq!(kind_of(ov.cell((x / 16.0) as usize, (y / 16.0) as usize + 16).look), Kind::Ground);
        }
        assert_eq!(ov.height_at(300.0, 10.0), None, "no tile there");
        assert_eq!(ov.height_at(400.0, -250.0), Some(7.0));
        // The 60 m hole: its middle cells have nothing (the edges are filled).
        assert_eq!(ov.height_at(448.0, -192.0), None);
        // The file is there and reads back the same.
        let back = Overview::load(&dir);
        assert_eq!(&back, &**ov);
        assert!(b.vertex_count() > 0 && b.triangle_count() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cells_know_water_buildings_and_plants() {
        // Sea bed in the west, a 30 m building in the middle, a wood of
        // rough 8 m trees in the east.
        let t = Tile::from_fn((0, 0), 65, |x, y| {
            if x < 32.0 {
                -6.0
            } else if (48.0..80.0).contains(&x) && (48.0..80.0).contains(&y) {
                32.0
            } else if x >= 96.0 && y >= 64.0 {
                let r = terrain::hash2((x / 2.0) as i64, (y / 2.0) as i64);
                2.0 + if r % 3 == 0 { 0.0 } else { 4.0 + (r % 7) as f32 }
            } else {
                2.0
            }
        });
        let cells = tile_cells(&t);
        let at = |a: usize, b: usize| cells[b * 8 + a];
        assert_eq!(kind_of(at(0, 0).look), Kind::Water);
        assert_eq!(at(0, 0).z, SEA_LEVEL, "water is drawn at sea level, not at the bed");
        assert_eq!(kind_of(at(3, 3).look), Kind::Built);
        assert_eq!(at(3, 3).z, 32.0, "a built cell is the roof");
        assert_eq!(kind_of(at(7, 6).look), Kind::Plant);
        assert!(at(7, 6).z > 2.0 && at(7, 6).z < 8.0, "plants lift the ground a little: {}", at(7, 6).z);
        assert_eq!(kind_of(at(3, 0).look), Kind::Ground);
        assert!((at(3, 0).z - 2.0).abs() < 1e-4);
        // Colours: water blue, roofs light, plants green.
        let c = |k: Cell| color_of(k.look);
        assert!(c(at(0, 0))[2] > c(at(0, 0))[0]);
        assert!(c(at(3, 3)).iter().sum::<f32>() > c(at(3, 0)).iter().sum::<f32>());
        assert!(c(at(7, 6))[1] > c(at(7, 6))[0] && c(at(7, 6))[1] > c(at(7, 6))[2]);
        assert_eq!(pack(Kind::Plant, [1.0, 0.5, 0.0]) >> 24, 3);
        assert_eq!(color_of(pack(Kind::Ground, [1.0, 0.0, 0.2]))[0], 1.0);
    }

    #[test]
    fn updates_read_only_what_changed() {
        let dir = test_dir("ov-update");
        for k in [(0, 0), (1, 0), (0, 1)] {
            write(&dir, k, |_, _| 5.0);
        }
        let mut b = Built::default();
        let mut n = 0;
        let (u, _) = refresh(&dir, &mut b, true, &mut n).unwrap();
        assert_eq!(u.added, 3);
        let chunk_build = b.chunks[0].build;
        // Nothing changed: nothing read, the meshes stay.
        let (u, _) = refresh(&dir, &mut b, false, &mut n).unwrap();
        assert!(u.is_empty() && u.errors.is_empty());
        assert_eq!(b.chunks[0].build, chunk_build);
        // A new start loads the file and reads nothing either.
        let mut fresh = Built::default();
        let (u, _) = refresh(&dir, &mut fresh, true, &mut n).unwrap();
        assert!(u.is_empty(), "{u:?}");
        assert_eq!(fresh.overview.tile_count(), 3);
        assert_eq!(fresh.vertex_count(), b.vertex_count());
        // One tile changes, one is new far away (the grid grows), one goes.
        std::thread::sleep(Duration::from_millis(20));
        write(&dir, (1, 0), |_, _| 9.0);
        write(&dir, (-40, 25), |_, _| 1.0);
        std::fs::remove_file(dir.join(file_name((0, 1)))).unwrap();
        let (u, _) = refresh(&dir, &mut b, false, &mut n).unwrap();
        assert_eq!((u.added, u.changed, u.removed), (1, 1, 1));
        let ov = &b.overview;
        assert_eq!(ov.origin, (-40, 0));
        assert_eq!(ov.height_at(200.0, 60.0), Some(9.0));
        assert_eq!(ov.height_at(60.0, 60.0), Some(5.0), "kept through the re-layout");
        assert_eq!(ov.height_at(60.0, 200.0), None, "gone");
        assert_eq!(ov.height_at(-40.0 * 128.0 + 3.0, 25.0 * 128.0 + 3.0), Some(1.0));
        // Every chunk of the grid is there (the rest is sea), all built again.
        assert_eq!(b.chunks.len(), chunk_keys(ov).len());
        assert_eq!(b.chunks.len(), 4 * 2, "tiles -40..1 by 0..25: chunks -3..0 by 0..1");
        assert!(b.chunks.iter().all(|c| c.build != chunk_build));
        assert_eq!(&Overview::load(&dir), &**ov);
        // A broken overview file (or the old VMO1) is built again from the tiles.
        std::fs::write(dir.join(FILE_NAME), b"VMO1 old heights").unwrap();
        let (again, u) = build(&dir);
        assert_eq!(u.added, 3);
        assert_eq!(&*again.overview, &**ov);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_layout() {
        let mut ov = Overview::default();
        ov.cover((-2, 3), (-1, 3));
        let mut cells = vec![Cell { z: 2.5, look: pack(Kind::Ground, [0.5, 0.5, 0.5]) }; 64];
        cells[9] = Cell { z: 30.0, look: pack(Kind::Built, [0.8, 0.8, 0.7]) };
        ov.put((-2, 3), &cells);
        ov.tiles.insert((-2, 3), Entry { stamp: 77, ok: true });
        ov.tiles.insert((-1, 3), Entry { stamp: 78, ok: false });
        let b = ov.to_bytes();
        assert_eq!(&b[0..4], b"VMO2");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 8);
        assert_eq!(i32::from_le_bytes(b[8..12].try_into().unwrap()), -2);
        assert_eq!(i32::from_le_bytes(b[12..16].try_into().unwrap()), 3);
        assert_eq!(u32::from_le_bytes(b[16..20].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(b[20..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 2);
        assert_eq!(b.len(), 32 + 2 * 20 + 16 * 8 * 8);
        // The first entry: (-2, 3), stamp 77, read.
        assert_eq!(i32::from_le_bytes(b[32..36].try_into().unwrap()), -2);
        assert_eq!(u64::from_le_bytes(b[40..48].try_into().unwrap()), 77);
        assert_eq!(u32::from_le_bytes(b[48..52].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(b[68..72].try_into().unwrap()), 0);
        // Cell (1, 1) of the grid (16 cells a row): height, then the look.
        let o = 72 + (16 + 1) * 8;
        assert_eq!(f32::from_le_bytes(b[o..o + 4].try_into().unwrap()), 30.0);
        assert_eq!(b[o + 7], 2, "kind: built");
        let back = Overview::from_bytes(&b).unwrap();
        assert_eq!(back, ov);
        assert!(back.has((-2, 3)) && !back.has((-1, 3)));
        assert!(Overview::from_bytes(&b[..b.len() - 4]).is_err());
        assert!(Overview::from_bytes(b"VMT1").is_err());
        assert_eq!(u32::from_le_bytes(b[28..32].try_into().unwrap()), LOOK_VERSION);
        let mut old = b.clone();
        old[3] = b'1';
        assert!(Overview::from_bytes(&old).is_err(), "VMO1 is built again");
        let mut other = b.clone();
        other[28..32].copy_from_slice(&(LOOK_VERSION + 1).to_le_bytes());
        assert!(Overview::from_bytes(&other).is_err(), "cells made with another look are built again");
    }

    fn town_overview(w: i32, h: i32) -> Overview {
        // Ground at 3 m with a 12 m block on cells (2..4, 2..4) of every tile.
        let mut ov = Overview::default();
        ov.cover((0, 0), (w - 1, h - 1));
        let mut cells = vec![Cell { z: 3.0, look: pack(Kind::Ground, [0.5, 0.55, 0.4]) }; 64];
        for b in 2..4 {
            for a in 2..4 {
                cells[b * 8 + a] = Cell { z: 15.0, look: pack(Kind::Built, [0.8, 0.78, 0.74]) };
            }
        }
        for j in 0..h {
            for i in 0..w {
                ov.put((i, j), &cells);
                ov.tiles.insert((i, j), Entry { stamp: 1, ok: true });
            }
        }
        ov
    }

    #[test]
    fn chunks_have_blocks_and_leave_out_detailed_tiles() {
        // 20 by 3 tiles: two chunks side by side (16 + 4 tiles wide).
        let ov = town_overview(20, 3);
        assert_eq!(chunk_keys(&ov), vec![(0, 0), (1, 0)]);
        let a = build_chunk(&ov, (0, 0), 1).unwrap();
        let b = build_chunk(&ov, (1, 0), 2).unwrap();
        assert!(a.full.validate().is_ok() && b.full.validate().is_ok());
        assert_eq!((a.x0, a.y0, b.x0), (0.0, 0.0, 2048.0));
        assert_eq!(a.tiles.len(), 16 * 3);
        // Every block has a flat roof at 15 m and vertical walls down to 3 m.
        let roofs = a.full.positions.iter().filter(|p| p[2] == 15.0).count();
        assert!(roofs >= 16 * 3 * 9, "{roofs}");
        let walls = a.full.normals.iter().filter(|n| n[2] == 0.0).count();
        assert!(walls >= 16 * 3 * 4 * 2 * 4, "{walls}");
        for tri in a.full.indices.chunks_exact(3) {
            let n = a.full.normals[tri[0] as usize];
            if n[2] == 0.0 {
                // A wall: its corners share x (a wall facing east or west) or y.
                let p = [tri[0], tri[1], tri[2]].map(|i| a.full.positions[i as usize]);
                assert!((p[0][0] == p[1][0] && p[1][0] == p[2][0]) || (p[0][1] == p[1][1] && p[1][1] == p[2][1]), "{p:?}");
            }
        }
        // Positions are relative to the chunk; the shared edge meets.
        let edge_a: Vec<[f32; 3]> = a.full.positions.iter().filter(|p| p[0] == 2048.0 && p[2] == 3.0).copied().collect();
        assert!(!edge_a.is_empty());
        for p in &edge_a {
            assert!(b.full.positions.iter().any(|q| q[0] == 0.0 && q[1] == p[1] && q[2] == p[2]), "{p:?}");
        }
        // Leaving out two tiles drops their triangles, nothing else.
        let skip: HashSet<TileKey> = [(3, 1), (4, 1), (30, 30)].into_iter().collect();
        let m = a.mesh_without(&skip);
        let dropped: usize = a.tiles.iter().filter(|(k, _)| skip.contains(k)).map(|(_, r)| r.len()).sum();
        assert_eq!(m.indices.len(), a.full.indices.len() - dropped);
        assert!(dropped >= 2 * 64 * 2 * 3);
        assert!(m.validate().is_ok());
        assert_eq!(a.skipped(&skip), vec![(3, 1), (4, 1)]);
        assert!(Arc::ptr_eq(&b.mesh_without(&skip), &b.full), "nothing to leave out: the same mesh");
        // Versions change with what is left out and with a rebuild.
        assert_ne!(version_of(1, &[]), version_of(1, &[(3, 1)]));
        assert_ne!(version_of(1, &[]), version_of(2, &[]));
        assert_ne!(mesh_id((0, 0)), mesh_id((1, 0)));
        assert_ne!(mesh_id((-1, 0)), crate::terrain::mesh_id((-1, 0)));
        assert_ne!(SEA_ID, mesh_id((0, 0)));
        assert_eq!(chunk_of((-1, 15)), (-1, 0));
        assert_eq!(chunk_of((16, -16)), (1, -1));
        assert!(chunks_touched(&[(15, 0)]).contains(&(1, -1)));
        // A whole chunk of 16 by 16 town tiles stays a reasonable size.
        let big = town_overview(16, 16);
        let c = build_chunk(&big, (0, 0), 1).unwrap();
        assert!(c.full.positions.len() < 70_000, "{}", c.full.positions.len());
    }

    #[test]
    fn the_sea_fills_missing_tiles_and_surrounds_the_map() {
        // Two land tiles with a gap (a missing tile) and an all-water tile.
        let mut ov = town_overview(1, 1);
        ov.cover((0, 0), (3, 0));
        ov.put((2, 0), &vec![Cell { z: 3.0, look: pack(Kind::Ground, [0.5, 0.5, 0.4]) }; 64]);
        ov.tiles.insert((2, 0), Entry { stamp: 1, ok: true });
        ov.put((3, 0), &vec![Cell { z: SEA_LEVEL, look: pack(Kind::Water, terrain::SHALLOW) }; 64]);
        ov.tiles.insert((3, 0), Entry { stamp: 1, ok: true });
        let c = build_chunk(&ov, (0, 0), 1).unwrap();
        assert!(c.full.validate().is_ok());
        let range = |k: TileKey| c.tiles.iter().find(|(t, _)| *t == k).unwrap().1.clone();
        // The missing tile and the water tile are one square of sea each.
        for k in [(1, 0), (3, 0)] {
            let r = range(k);
            assert_eq!(r.len(), 6, "{k:?}");
            for i in &c.full.indices[r] {
                assert_eq!(c.full.positions[*i as usize][2], SEA_LEVEL);
            }
        }
        // Land next to the sea ends in a wall down to it, so no gap shows.
        let r = range((2, 0));
        let down = c.full.indices[r].iter().any(|i| {
            let p = c.full.positions[*i as usize];
            p[0] == 256.0 && p[2] == SEA_LEVEL && c.full.normals[*i as usize] == [-1.0, 0.0, 0.0]
        });
        assert!(down, "a wall at the west edge of tile (2, 0) facing the sea");
        // Around the grid: four strips of sea, not over the grid.
        let s = sea_frame(&ov).unwrap();
        assert!(s.validate().is_ok());
        assert_eq!(s.indices.len(), 4 * 6);
        assert!(s.positions.iter().all(|p| p[2] == SEA_LEVEL));
        let (lo, hi) = s.bounds().unwrap();
        assert_eq!((lo[0], lo[1]), (-SEA_MARGIN as f32, -SEA_MARGIN as f32));
        assert_eq!((hi[0], hi[1]), (512.0 + SEA_MARGIN as f32, 128.0 + SEA_MARGIN as f32));
        for tri in s.indices.chunks_exact(3) {
            let cx = tri.iter().map(|i| s.positions[*i as usize][0]).sum::<f32>() / 3.0;
            let cy = tri.iter().map(|i| s.positions[*i as usize][1]).sum::<f32>() / 3.0;
            assert!(!(cx > 0.0 && cx < 512.0 && cy > 0.0 && cy < 128.0), "a strip over the grid");
        }
        assert!(sea_frame(&Overview::default()).is_none());
    }

    #[test]
    fn the_store_skips_detailed_tiles_and_caches_meshes() {
        let dir = test_dir("ov-store");
        for k in [(0, 0), (1, 0)] {
            write(&dir, k, |_, _| 3.0);
        }
        let mut s = OverviewStore::new(Some(dir.clone()));
        let t0 = Instant::now();
        while !s.update(Instant::now()) {
            assert!(t0.elapsed() < Duration::from_secs(20), "the overview never came");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(s.take_errors().is_empty());
        let place = [10.0, 20.0, 4.0];
        let none = HashSet::new();
        let all = s.instances(place, &none);
        assert_eq!(all.len(), 2, "one chunk and the sea around");
        assert_eq!(all[1].id, SEA_ID);
        // Ground at 3 is at view height 3 - 4 + 1 = 0 for this place.
        assert!((all[0].offset[2] + 3.0).abs() < 1e-6 && all[0].offset[0] == -10.0);
        let skip: HashSet<TileKey> = [(1, 0)].into_iter().collect();
        let part = s.instances(place, &skip);
        assert_ne!(part[0].version, all[0].version);
        assert_eq!(part[0].data.indices.len() * 2, all[0].data.indices.len());
        let again = s.instances(place, &skip);
        assert!(Arc::ptr_eq(&again[0].data, &part[0].data), "the same mesh while nothing changes");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

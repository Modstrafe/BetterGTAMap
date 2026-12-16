//! Map scan tiles (`docs/MAP-SCAN.md`): the tile file, tile indices, and a
//! triangle mesh of one tile for the 3D view. No GL and no threads here.
//!
//! A tile is a square of [`TILE`] metres with `n * n` ground heights. The mesh
//! keeps the tile's own frame (x and y from the tile's south-west corner,
//! z = world height) so it does not depend on the place; [`instance`] puts it
//! into a place's scene (`scene = world - place.position + [0, 0, 1]`).

use crate::model::GROUND_BELOW_POSITION;
use eframe::egui::Color32;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vodka_view3d::{MeshData, MeshInstance};

/// The side of a tile in metres.
pub const TILE: f64 = 128.0;
pub const MAGIC: &[u8; 4] = b"VMT1";
pub const HEADER: usize = 32;
/// The most samples along a side this reader accepts (a 0.125 m grid).
pub const MAX_N: u32 = 1025;

/// A tile index: `(floor(x / 128), floor(y / 128))`.
pub type TileKey = (i32, i32);

/// The tile a world point is in.
pub fn tile_index(x: f64, y: f64) -> TileKey {
    ((x / TILE).floor() as i32, (y / TILE).floor() as i32)
}

/// The world x, y of a tile's sample (0, 0) (its south-west corner).
pub fn tile_origin(key: TileKey) -> [f64; 2] {
    [key.0 as f64 * TILE, key.1 as f64 * TILE]
}

/// `t_<ix>_<iy>.vmt`
pub fn file_name(key: TileKey) -> String {
    format!("t_{}_{}.vmt", key.0, key.1)
}

/// The tile index in a file name made by [`file_name`].
pub fn parse_file_name(name: &str) -> Option<TileKey> {
    let rest = name.strip_prefix("t_")?.strip_suffix(".vmt")?;
    // The first number may be negative, so split at the "_" after it.
    let cut = rest.char_indices().skip(1).find(|(_, c)| *c == '_')?.0;
    let ix = rest[..cut].parse().ok()?;
    let iy = rest[cut + 1..].parse().ok()?;
    Some((ix, iy))
}

/// One tile as stored in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// Samples along one side.
    pub n: u32,
    /// Metres between samples; `(n - 1) * step` is 128.
    pub step: f32,
    /// World x, y of sample (0, 0).
    pub x0: f64,
    pub y0: f64,
    /// World z, row by row: `heights[j * n + i]` is at `x0 + i * step`,
    /// `y0 + j * step`. NaN: no ground there.
    pub heights: Vec<f32>,
}

impl Tile {
    /// A tile for `key` with `n` samples per side, filled by `f(world x, world y)`.
    pub fn from_fn(key: TileKey, n: u32, mut f: impl FnMut(f64, f64) -> f32) -> Tile {
        let step = TILE / (n - 1) as f64;
        let [x0, y0] = tile_origin(key);
        let mut heights = Vec::with_capacity((n * n) as usize);
        for j in 0..n {
            for i in 0..n {
                heights.push(f(x0 + i as f64 * step, y0 + j as f64 * step));
            }
        }
        Tile { n, step: step as f32, x0, y0, heights }
    }

    #[cfg(test)]
    pub fn height(&self, i: u32, j: u32) -> f32 {
        self.heights[(j * self.n + i) as usize]
    }

    /// The ground's height at a world point inside the tile (see [`grid_height`]).
    pub fn height_at(&self, x: f64, y: f64) -> Option<f32> {
        grid_height(&self.heights, self.n as usize, self.n as usize, (x - self.x0) / self.step as f64, (y - self.y0) / self.step as f64)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(HEADER + self.heights.len() * 4);
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&self.n.to_le_bytes());
        b.extend_from_slice(&self.step.to_le_bytes());
        b.extend_from_slice(&0f32.to_le_bytes());
        b.extend_from_slice(&self.x0.to_le_bytes());
        b.extend_from_slice(&self.y0.to_le_bytes());
        for h in &self.heights {
            b.extend_from_slice(&h.to_le_bytes());
        }
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<Tile, String> {
        if b.len() < HEADER {
            return Err(format!("too short ({} bytes)", b.len()));
        }
        if &b[0..4] != MAGIC {
            return Err("not a map tile (no VMT1)".into());
        }
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let f32_at = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let f64_at = |o: usize| f64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let n = u32_at(4);
        if !(2..=MAX_N).contains(&n) {
            return Err(format!("bad sample count {n}"));
        }
        let step = f32_at(8);
        if !step.is_finite() || ((n - 1) as f64 * step as f64 - TILE).abs() > 0.01 {
            return Err(format!("{n} samples of {step} m do not make 128 m"));
        }
        let (x0, y0) = (f64_at(16), f64_at(24));
        if !x0.is_finite() || !y0.is_finite() {
            return Err("bad tile corner".into());
        }
        let count = (n * n) as usize;
        if b.len() != HEADER + count * 4 {
            return Err(format!("{} bytes, expected {}", b.len(), HEADER + count * 4));
        }
        let heights = (0..count).map(|k| f32_at(HEADER + k * 4)).collect();
        Ok(Tile { n, step, x0, y0, heights })
    }

    pub fn read(path: &Path) -> Result<Tile, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Tile::from_bytes(&b).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Writes the tile to a temporary name and renames it over `path`.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        write_replacing(path, &self.to_bytes(), true)
    }
}

/// Writes `bytes` to `path` + ".tmp" and renames it over `path`; `sync`
/// waits until the bytes are on the disk first (made-up maps skip that).
pub fn write_replacing(path: &Path, bytes: &[u8], sync: bool) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        if sync {
            f.sync_all()?;
        }
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// The height at grid coordinates `(fx, fy)` (in samples) of a `w` by `h`
/// grid stored row by row: between four samples it is interpolated; where
/// one of them has no ground, the nearest of the four counts. `None` outside
/// the grid or where that sample has no ground either.
pub fn grid_height(heights: &[f32], w: usize, h: usize, fx: f64, fy: f64) -> Option<f32> {
    if w < 2 || h < 2 || !(fx >= 0.0 && fy >= 0.0 && fx <= (w - 1) as f64 && fy <= (h - 1) as f64) {
        return None;
    }
    let i = (fx.floor() as usize).min(w - 2);
    let j = (fy.floor() as usize).min(h - 2);
    let (tx, ty) = ((fx - i as f64) as f32, (fy - j as f64) as f32);
    let at = |a: usize, b: usize| heights[b * w + a];
    let (h00, h10, h01, h11) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
    if h00.is_finite() && h10.is_finite() && h01.is_finite() && h11.is_finite() {
        let south = h00 + (h10 - h00) * tx;
        let north = h01 + (h11 - h01) * tx;
        return Some(south + (north - south) * ty);
    }
    let near = at(i + (tx >= 0.5) as usize, j + (ty >= 0.5) as usize);
    near.is_finite().then_some(near)
}

// ---------------------------------------------------------------------------
// The look and the mesh
//
// The look: each sample is a cell of ground, building, plants or water with
// a colour (`look`), and the cells become a mesh of flat tops and vertical
// walls (`Blocky`). The overview uses the same look for its 16 m cells.

/// The sea's surface, world z. The tiles hold the sea bed (the scan looks
/// for the first surface, and water is not one); everything below this is
/// drawn as water at this height. Found from the tiles, see docs/MAP-SCAN.md.
pub const SEA_LEVEL: f32 = 0.0;
/// Neighbouring samples further apart in height than this stand apart: a
/// vertical wall between them, flat tops on both (2 m samples).
pub const WALL_STEP: f32 = 1.2;
/// Ground meets ground as a slope up to this step (steep hills stay hills).
const GROUND_STEP: f32 = 2.5;
/// How far around a sample the bare ground is looked for, metres: the
/// ground under anything narrower than about twice this.
const GROUND_RADIUS: f32 = 24.0;
/// Holes (no answer) are filled from their edges this many samples deep.
const FILL_PASSES: usize = 3;
/// A cell is part of a plane (a roof, a road) when the heights on both
/// sides of it are in line within this, metres.
const PLANAR: f32 = 0.35;
/// How far around a sample buildings make the ground a paved one, metres.
const TOWN_RADIUS: f32 = 36.0;
/// How near water low ground must be to be a beach, metres.
const SHORE_RADIUS: f32 = 40.0;

/// What a sample of a tile, or a cell of the overview, shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// No answer: nothing drawn.
    #[default]
    None,
    Ground,
    Built,
    /// Trees, bushes and other small rough things above the ground.
    Plant,
    Water,
}

impl Kind {
    pub fn to_u8(self) -> u8 {
        match self {
            Kind::None => 0,
            Kind::Ground => 1,
            Kind::Built => 2,
            Kind::Plant => 3,
            Kind::Water => 4,
        }
    }

    pub fn from_u8(v: u8) -> Kind {
        match v {
            1 => Kind::Ground,
            2 => Kind::Built,
            3 => Kind::Plant,
            4 => Kind::Water,
            _ => Kind::None,
        }
    }
}

// Colours (sRGB 0..1), restrained so they read under the view's light and fog.
const GRASS: [f32; 3] = [0.50, 0.57, 0.38];
const DRY: [f32; 3] = [0.61, 0.57, 0.45];
const ROCK: [f32; 3] = [0.56, 0.54, 0.51];
const PAVED: [f32; 3] = [0.55, 0.55, 0.54];
const SAND: [f32; 3] = [0.81, 0.75, 0.59];
const PLANT_LOW: [f32; 3] = [0.37, 0.49, 0.28];
const PLANT_HIGH: [f32; 3] = [0.24, 0.37, 0.21];
pub const SHALLOW: [f32; 3] = [0.34, 0.51, 0.58];
pub const DEEP: [f32; 3] = [0.18, 0.33, 0.45];
/// Roofs: one per building, picked by its height.
const ROOFS: [[f32; 3]; 8] = [
    [0.80, 0.79, 0.76],
    [0.73, 0.72, 0.70],
    [0.82, 0.77, 0.68],
    [0.68, 0.67, 0.66],
    [0.75, 0.66, 0.59],
    [0.66, 0.68, 0.71],
    [0.87, 0.85, 0.81],
    [0.73, 0.70, 0.62],
];

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// The side (wall) colour of a cell from its top colour.
pub fn side_color(kind: Kind, top: [f32; 3]) -> [f32; 3] {
    match kind {
        Kind::Built => scale3(top, 0.9),
        Kind::Plant => scale3(top, 0.82),
        _ => scale3(mix3(top, ROCK, 0.5), 0.88),
    }
}

/// A tile as the view shows it: per sample the height drawn, the bare
/// ground under it, what it is and its colours.
#[derive(Clone, Debug)]
pub struct Look {
    pub n: usize,
    pub step: f32,
    /// The height drawn: the sample, water at [`SEA_LEVEL`], small holes
    /// filled. NaN: nothing drawn.
    pub z: Vec<f32>,
    /// The bare ground estimated under the sample (NaN where `z` is).
    pub ground: Vec<f32>,
    pub kind: Vec<Kind>,
    pub top: Vec<[f32; 3]>,
    pub side: Vec<[f32; 3]>,
}

/// Fills holes (NaN) from their edges: each pass gives a hole sample next to
/// ground the lowest height around it.
fn fill_holes(h: &mut [f32], n: usize, passes: usize) {
    for _ in 0..passes {
        let src = h.to_vec();
        let mut any = false;
        for j in 0..n {
            for i in 0..n {
                if src[j * n + i].is_finite() {
                    continue;
                }
                let mut m = f32::INFINITY;
                for b in j.saturating_sub(1)..=(j + 1).min(n - 1) {
                    for a in i.saturating_sub(1)..=(i + 1).min(n - 1) {
                        let v = src[b * n + a];
                        if v.is_finite() && v < m {
                            m = v;
                        }
                    }
                }
                if m.is_finite() {
                    h[j * n + i] = m;
                    any = true;
                }
            }
        }
        if !any {
            break;
        }
    }
}

/// The lowest (`min`) or highest finite value within `r` of each element of
/// a row, in a few steps per element (van Herk / Gil-Werman). NaN where the
/// window has none.
fn run_extreme(src: &[f32], r: usize, min: bool) -> Vec<f32> {
    let len = src.len();
    let k = 2 * r + 1;
    let none = if min { f32::INFINITY } else { f32::NEG_INFINITY };
    let pick = |a: f32, b: f32| if min { a.min(b) } else { a.max(b) };
    // Padded with `none` by r on both sides, to whole blocks of k.
    let total = (len + 2 * r).div_ceil(k) * k;
    let at = |p: usize| -> f32 {
        if p < r || p >= r + len {
            none
        } else {
            let v = src[p - r];
            if v.is_finite() {
                v
            } else {
                none
            }
        }
    };
    let mut fwd = vec![none; total];
    let mut back = vec![none; total];
    for p in 0..total {
        fwd[p] = if p % k == 0 { at(p) } else { pick(fwd[p - 1], at(p)) };
    }
    for p in (0..total).rev() {
        back[p] = if p % k == k - 1 || p + 1 == total { at(p) } else { pick(back[p + 1], at(p)) };
    }
    (0..len)
        .map(|i| {
            // Window in padded positions: i ..= i + 2r.
            let v = pick(back[i], fwd[i + 2 * r]);
            if v.is_finite() {
                v
            } else {
                f32::NAN
            }
        })
        .collect()
}

/// A square-window min or max over an `n` by `n` grid, one pass per axis.
fn square_extreme(h: &[f32], n: usize, r: usize, min: bool) -> Vec<f32> {
    let mut rows = vec![f32::NAN; n * n];
    for j in 0..n {
        rows[j * n..(j + 1) * n].copy_from_slice(&run_extreme(&h[j * n..(j + 1) * n], r, min));
    }
    let mut out = vec![f32::NAN; n * n];
    let mut col = vec![0.0; n];
    for i in 0..n {
        for j in 0..n {
            col[j] = rows[j * n + i];
        }
        for (j, v) in run_extreme(&col, r, min).into_iter().enumerate() {
            out[j * n + i] = v;
        }
    }
    out
}

/// The bare ground: the heights with everything narrower than the window
/// taken off (a min filter, then a max filter, of radius `r` samples). The
/// tile is first carried on past its edges by its edge samples, so a plane
/// (flat or sloping) comes back as it was right up to the edges.
fn bare_ground(h: &[f32], n: usize, r: usize) -> Vec<f32> {
    let m = n + 2 * r;
    let mut padded = vec![f32::NAN; m * m];
    for j in 0..m {
        let sj = j.saturating_sub(r).min(n - 1);
        for i in 0..m {
            padded[j * m + i] = h[sj * n + i.saturating_sub(r).min(n - 1)];
        }
    }
    let low = square_extreme(&padded, m, r, true);
    let wide = square_extreme(&low, m, r, false);
    let mut g = vec![f32::NAN; n * n];
    for j in 0..n {
        g[j * n..(j + 1) * n].copy_from_slice(&wide[(j + r) * m + r..(j + r) * m + r + n]);
    }
    for (g, h) in g.iter_mut().zip(h) {
        if !h.is_finite() {
            *g = f32::NAN;
        } else if !g.is_finite() || *g > *h {
            *g = *h;
        }
    }
    g
}

/// What one patch of samples joined without walls has.
#[derive(Clone, Copy, Debug, Default)]
struct Patch {
    size: u32,
    sum_z: f64,
    sum_rise: f64,
    /// Sides to a lower / higher neighbour outside the patch.
    drops: u32,
    rises: u32,
    drop_sum: f64,
    /// Cells whose neighbours on both sides are in the patch, and of them
    /// the ones in line (planar).
    measured: u32,
    planar: u32,
}

impl Patch {
    /// A building (or a bridge, a pier): planar, not tiny, and standing
    /// above the ground or ending in drops all round.
    fn built(&self) -> bool {
        let size = self.size as f64;
        let mean_rise = self.sum_rise / size;
        let sides = (self.drops + self.rises).max(1) as f64;
        let mean_drop = self.drop_sum / self.drops.max(1) as f64;
        self.size >= 6
            && self.measured > 0
            && self.planar as f64 >= 0.6 * self.measured as f64
            && (mean_rise >= 2.5 || (self.drops as f64 >= 0.6 * sides && mean_drop >= 3.0))
    }
}

/// A small integer hash (for made-up buildings, holes and roof colours).
pub fn hash2(a: i64, b: i64) -> u64 {
    let mut z = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The roof colour of a building whose top is on average `mean_z` high:
/// neighbours of different heights differ, and a building cut by a tile
/// edge has the same colour on both sides.
pub fn roof_color(mean_z: f32) -> [f32; 3] {
    let r = hash2((mean_z * 2.0).round() as i64, 0x5EED);
    let base = ROOFS[(r % ROOFS.len() as u64) as usize];
    scale3(base, 0.95 + 0.1 * ((r >> 16) % 64) as f32 / 63.0)
}

/// Height above the bare ground from which a sample stands on it.
const RAISED: f32 = 2.0;

/// Things standing on the ground: samples at least [`RAISED`] above the
/// bare ground, joined side by side whatever their heights.
#[derive(Clone, Debug)]
struct Blob {
    kind: Kind,
    /// The most common height (to 1 m).
    main_z: f32,
}

/// Labels the blobs (`u32::MAX`: none) and decides what each is: a swell
/// with no walls round it is ground (a hill top the window cut off); with
/// walls round it, a blob that is largely flat patches, or smooth on top
/// (pitched roofs, domes), or taller than trees grow is a building; the
/// rest (rough canopies, small things) is plants. Measured on the real map:
/// towers with busy roofs are 50 to 95 % flat patches, woods 0 to 25 %.
fn raised_blobs(z: &[f32], ground: &[f32], water: &[bool], n: usize, in_built: impl Fn(usize) -> bool) -> (Vec<u32>, Vec<Blob>) {
    let raised = |k: usize| z[k].is_finite() && !water[k] && z[k] - ground[k] >= RAISED;
    let mut label = vec![u32::MAX; n * n];
    let mut members: Vec<Vec<usize>> = Vec::new();
    let mut stack = Vec::new();
    for s in 0..n * n {
        if label[s] != u32::MAX || !raised(s) {
            continue;
        }
        let id = members.len() as u32;
        let mut m = Vec::new();
        label[s] = id;
        stack.push(s);
        while let Some(k) = stack.pop() {
            m.push(k);
            let (i, j) = (k % n, k / n);
            for (ok, nb) in [(i > 0, k.wrapping_sub(1)), (i + 1 < n, k + 1), (j > 0, k.wrapping_sub(n)), (j + 1 < n, k + n)] {
                if ok && label[nb] == u32::MAX && raised(nb) {
                    label[nb] = id;
                    stack.push(nb);
                }
            }
        }
        members.push(m);
    }
    let blobs = members
        .iter()
        .enumerate()
        .map(|(id, m)| {
            let id = id as u32;
            let (mut pairs, mut smooth, mut edges, mut walls, mut built) = (0u32, 0u32, 0u32, 0u32, 0u32);
            let mut rise = 0.0f64;
            let mut heights: Vec<i32> = Vec::with_capacity(m.len());
            for &k in m {
                let (i, j) = (k % n, k / n);
                rise += (z[k] - ground[k]) as f64;
                built += in_built(k) as u32;
                heights.push(z[k].round() as i32);
                for (ok, nb, inner) in
                    [(i > 0, k.wrapping_sub(1), false), (i + 1 < n, k + 1, true), (j > 0, k.wrapping_sub(n), false), (j + 1 < n, k + n, true)]
                {
                    if !ok || !z[nb].is_finite() {
                        continue;
                    }
                    let step_ok = (z[nb] - z[k]).abs() <= WALL_STEP;
                    if label[nb] == id {
                        if inner {
                            pairs += 1;
                            smooth += step_ok as u32;
                        }
                    } else {
                        edges += 1;
                        walls += !step_ok as u32;
                    }
                }
            }
            heights.sort_unstable();
            let (mut main, mut best, mut run) = (heights[0], 0, 0);
            for w in 0..heights.len() {
                run = if w > 0 && heights[w] == heights[w - 1] { run + 1 } else { 1 };
                if run > best {
                    best = run;
                    main = heights[w];
                }
            }
            let area = m.len() as u32;
            let s = smooth as f32 / pairs.max(1) as f32;
            let wl = walls as f32 / edges.max(1) as f32;
            let b = built as f32 / area as f32;
            let mean_rise = (rise / area as f64) as f32;
            let kind = if (edges > 0 && wl < 0.3) || (edges == 0 && b < 0.4 && s >= 0.9) {
                Kind::Ground
            } else if b >= 0.4
                || (s >= 0.85 && area >= 12)
                || mean_rise >= 25.0
                // Trees are seldom this tall in a block this big; a tall block with
                // some flat roof in it is a building with a busy top.
                || (mean_rise >= 15.0 && area >= 40 && b >= 0.3)
            {
                Kind::Built
            } else {
                Kind::Plant
            };
            Blob { kind, main_z: main as f32 }
        })
        .collect();
    (label, blobs)
}

/// Works out what every sample of a tile shows (see [`Look`]).
pub fn look(t: &Tile) -> Look {
    let n = t.n as usize;
    let step = t.step;
    let mut raw = t.heights.clone();
    fill_holes(&mut raw, n, FILL_PASSES);
    let water: Vec<bool> = raw.iter().map(|v| v.is_finite() && *v < SEA_LEVEL).collect();
    let z: Vec<f32> = raw.iter().zip(&water).map(|(v, w)| if *w { SEA_LEVEL } else { *v }).collect();
    let mut ground = bare_ground(&z, n, ((GROUND_RADIUS / step).round() as usize).max(1));
    let nb4 = |k: usize| -> [Option<usize>; 4] {
        let (i, j) = (k % n, k / n);
        [(i > 0).then(|| k - 1), (i + 1 < n).then(|| k + 1), (j > 0).then(|| k - n), (j + 1 < n).then(|| k + n)]
    };

    // Patches: land samples joined where the step between them is small.
    let mut patch = vec![u32::MAX; n * n];
    let mut patches: Vec<Patch> = Vec::new();
    let mut stack = Vec::new();
    for s in 0..n * n {
        if patch[s] != u32::MAX || !z[s].is_finite() || water[s] {
            continue;
        }
        let id = patches.len() as u32;
        let mut p = Patch::default();
        patch[s] = id;
        stack.push(s);
        while let Some(k) = stack.pop() {
            p.size += 1;
            p.sum_z += z[k] as f64;
            p.sum_rise += (z[k] - ground[k]).max(0.0) as f64;
            for nb in nb4(k).into_iter().flatten() {
                if patch[nb] == u32::MAX && z[nb].is_finite() && !water[nb] && (z[nb] - z[k]).abs() <= WALL_STEP {
                    patch[nb] = id;
                    stack.push(nb);
                }
            }
        }
        patches.push(p);
    }
    for k in 0..n * n {
        let id = patch[k];
        if id == u32::MAX {
            continue;
        }
        let p = &mut patches[id as usize];
        for nb in nb4(k).into_iter().flatten() {
            if patch[nb] != id && z[nb].is_finite() {
                if z[nb] < z[k] {
                    p.drops += 1;
                    p.drop_sum += (z[k] - z[nb]) as f64;
                } else {
                    p.rises += 1;
                }
            }
        }
        let (i, j) = (k % n, k / n);
        let mut worst: Option<f32> = None;
        if i > 0 && i + 1 < n && patch[k - 1] == id && patch[k + 1] == id {
            worst = Some((z[k - 1] - 2.0 * z[k] + z[k + 1]).abs());
        }
        if j > 0 && j + 1 < n && patch[k - n] == id && patch[k + n] == id {
            let d = (z[k - n] - 2.0 * z[k] + z[k + n]).abs();
            worst = Some(worst.map_or(d, |w| w.max(d)));
        }
        if let Some(w) = worst {
            p.measured += 1;
            if w <= PLANAR {
                p.planar += 1;
            }
        }
    }
    let built: Vec<bool> = patches.iter().map(Patch::built).collect();
    let (blob, blobs) = raised_blobs(&z, &ground, &water, n, |k| built[patch[k] as usize]);
    // A building's colour: from its most common height (the main roof),
    // which is the same on both sides of a tile edge that cuts it.
    let blob_roof: Vec<[f32; 3]> = blobs.iter().map(|b| roof_color(b.main_z)).collect();
    let roof: Vec<[f32; 3]> = patches.iter().map(|p| roof_color((p.sum_z / p.size as f64) as f32)).collect();

    let mut kind = vec![Kind::None; n * n];
    for k in 0..n * n {
        let b = blob[k];
        kind[k] = if !z[k].is_finite() {
            Kind::None
        } else if water[k] {
            Kind::Water
        } else if b != u32::MAX {
            blobs[b as usize].kind
        } else if built[patch[k] as usize] {
            Kind::Built
        } else {
            Kind::Ground
        };
        if matches!(kind[k], Kind::Ground | Kind::Water) {
            // Ground is its own bare ground (also where the window cut it).
            ground[k] = z[k];
        }
    }

    // How much of the area around a sample is built, or water (summed-area tables).
    let table = |f: &dyn Fn(usize) -> bool| -> Vec<u32> {
        let mut sum = vec![0u32; (n + 1) * (n + 1)];
        for j in 0..n {
            for i in 0..n {
                sum[(j + 1) * (n + 1) + i + 1] = f(j * n + i) as u32 + sum[j * (n + 1) + i + 1] + sum[(j + 1) * (n + 1) + i] - sum[j * (n + 1) + i];
            }
        }
        sum
    };
    let share = |sum: &[u32], r: usize, i: usize, j: usize| -> f32 {
        let (i0, j0, i1, j1) = (i.saturating_sub(r), j.saturating_sub(r), (i + r + 1).min(n), (j + r + 1).min(n));
        let s = sum[j1 * (n + 1) + i1] + sum[j0 * (n + 1) + i0] - sum[j0 * (n + 1) + i1] - sum[j1 * (n + 1) + i0];
        s as f32 / ((i1 - i0) * (j1 - j0)) as f32
    };
    let built_sum = table(&|k| kind[k] == Kind::Built);
    let water_sum = table(&|k| kind[k] == Kind::Water);
    let tr = ((TOWN_RADIUS / step).round() as usize).max(1);
    let town = |i: usize, j: usize| share(&built_sum, tr, i, j);
    // Sand: low ground with water near it.
    let wr = ((SHORE_RADIUS / step).round() as usize).max(1);
    let shore = |i: usize, j: usize| smoothstep(0.0, 0.05, share(&water_sum, wr, i, j));

    let mut top = vec![[0.0; 3]; n * n];
    let mut side = vec![[0.0; 3]; n * n];
    for j in 0..n {
        for i in 0..n {
            let k = j * n + i;
            let c = match kind[k] {
                Kind::None => [0.0; 3],
                Kind::Water => mix3(SHALLOW, DEEP, smoothstep(0.0, 8.0, SEA_LEVEL - raw[k])),
                Kind::Built if blob[k] != u32::MAX => blob_roof[blob[k] as usize],
                Kind::Built => roof[patch[k] as usize],
                Kind::Plant => mix3(PLANT_LOW, PLANT_HIGH, smoothstep(2.0, 12.0, z[k] - ground[k])),
                Kind::Ground => {
                    // The slope from neighbours that are not across a wall.
                    let d = |a: Option<usize>, b: Option<usize>| -> f32 {
                        let g = |o: Option<usize>| o.filter(|&o| z[o].is_finite() && (z[o] - z[k]).abs() <= GROUND_STEP).map(|o| z[o]);
                        match (g(a), g(b)) {
                            (Some(a), Some(b)) => (b - a) / (2.0 * step),
                            (Some(a), None) => (z[k] - a) / step,
                            (None, Some(b)) => (b - z[k]) / step,
                            (None, None) => 0.0,
                        }
                    };
                    let [w, e, s, nn] = nb4(k);
                    let slope = d(w, e).hypot(d(s, nn));
                    let mut c = mix3(GRASS, DRY, smoothstep(0.2, 0.55, slope));
                    c = mix3(c, ROCK, smoothstep(0.7, 1.2, slope));
                    let sand = smoothstep(2.2, 0.8, z[k] - SEA_LEVEL) * shore(i, j);
                    c = mix3(c, SAND, sand);
                    mix3(c, PAVED, smoothstep(0.02, 0.09, town(i, j)) * (1.0 - 0.6 * sand))
                }
            };
            top[k] = c;
            side[k] = side_color(kind[k], c);
        }
    }
    Look { n, step, z, ground, kind, top, side }
}

/// How far a cell of this kind joins its neighbours without a wall, in
/// the full-detail tiles.
fn tile_tolerance(kind: Kind) -> f32 {
    match kind {
        Kind::Ground => GROUND_STEP,
        _ => WALL_STEP,
    }
}

// ---------------------------------------------------------------------------
// Blocky mesh

/// A grid of cells for [`Blocky`]: cell (i, j) spans `xs[i]..xs[i + 1]` by
/// `ys[j]..ys[j + 1]`, row by row from the south.
pub struct Cells<'a> {
    pub w: usize,
    pub h: usize,
    pub xs: &'a [f32],
    pub ys: &'a [f32],
    /// The height of each cell's top; NaN: no cell.
    pub z: &'a [f32],
    /// Two neighbours join without a wall when their heights differ by at
    /// most the smaller of their tolerances.
    pub tol: &'a [f32],
    pub top: &'a [[f32; 3]],
    pub side: &'a [[f32; 3]],
}

/// Unset vertex or group.
const NONE: u32 = u32::MAX;

/// Flat-topped cells that meet as one smooth surface where their heights
/// are close and stand apart with vertical walls where they are not.
///
/// At each corner the (up to four) cells around it are sorted by height and
/// split where two in a row are too far apart; each group shares one vertex
/// at its mean height. Cells of one group meet without a gap; between cells
/// of different groups a wall fills the gap. Groups are runs of the sorted
/// heights, so a higher cell's corner is never below a lower one's and the
/// walls never twist.
pub struct Blocky<'a> {
    c: Cells<'a>,
    /// Per corner (`b * (w + 1) + a`), per slot (the cells to the SW, SE, NW
    /// and NE of the corner): the corner's height for that cell, and its group.
    val: Vec<[f32; 4]>,
    grp: Vec<[u8; 4]>,
    /// Per corner and group: the summed normals of the tops around it.
    nrm: Vec<[[f32; 3]; 4]>,
    /// Per corner and group: the vertex made for it.
    vid: Vec<[u32; 4]>,
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Which diagonal splits a top: `true` for corner 00 to 11 (the one whose
/// ends are closer in height, so a ridge is not cut across).
fn split_00_11(v00: f32, v10: f32, v01: f32, v11: f32) -> bool {
    (v00 - v11).abs() <= (v10 - v01).abs()
}

impl<'a> Blocky<'a> {
    pub fn new(c: Cells<'a>) -> Blocky<'a> {
        let (w, h) = (c.w, c.h);
        let corners = (w + 1) * (h + 1);
        let mut val = vec![[f32::NAN; 4]; corners];
        let mut grp = vec![[u8::MAX; 4]; corners];
        for b in 0..=h {
            for a in 0..=w {
                let ci = b * (w + 1) + a;
                // Slots: SW, SE, NW, NE of the corner.
                let mut cells: [(usize, f32, f32); 4] = [(0, 0.0, 0.0); 4];
                let mut count = 0;
                for (slot, (da, db)) in [(0usize, 0usize), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
                    if a + da == 0 || b + db == 0 || a + da > w || b + db > h {
                        continue;
                    }
                    let k = (b + db - 1) * w + (a + da - 1);
                    let z = c.z[k];
                    if z.is_finite() {
                        cells[count] = (slot, z, c.tol[k]);
                        count += 1;
                    }
                }
                let cells = &mut cells[..count];
                cells.sort_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
                let mut g = 0u8;
                let mut start = 0;
                for e in 1..=count {
                    let cut = e == count || cells[e].1 - cells[e - 1].1 > cells[e].2.min(cells[e - 1].2);
                    if cut {
                        let run = &cells[start..e];
                        let mean = run.iter().map(|x| x.1).sum::<f32>() / run.len() as f32;
                        for x in run {
                            val[ci][x.0] = mean;
                            grp[ci][x.0] = g;
                        }
                        g += 1;
                        start = e;
                    }
                }
            }
        }
        let mut me = Blocky { c, val, grp, nrm: vec![[[0.0; 3]; 4]; corners], vid: vec![[NONE; 4]; corners] };
        // Normals: every top adds its triangles' (area-weighted) normals to its corners.
        for j in 0..h {
            for i in 0..w {
                if !me.c.z[j * w + i].is_finite() {
                    continue;
                }
                let q = me.quad(i, j);
                let p = q.map(|(ci, slot)| me.corner_pos(ci, slot));
                let tris: [[usize; 3]; 2] = if split_00_11(p[0][2], p[1][2], p[2][2], p[3][2]) { [[0, 1, 3], [0, 3, 2]] } else { [[0, 1, 2], [1, 3, 2]] };
                for t in tris {
                    let n = cross(sub(p[t[1]], p[t[0]]), sub(p[t[2]], p[t[0]]));
                    for v in t {
                        let (ci, slot) = q[v];
                        let g = me.grp[ci][slot] as usize;
                        for k in 0..3 {
                            me.nrm[ci][g][k] += n[k];
                        }
                    }
                }
            }
        }
        me
    }

    /// The corners of cell (i, j) as (corner, slot): 00, 10, 01, 11.
    fn quad(&self, i: usize, j: usize) -> [(usize, usize); 4] {
        let w1 = self.c.w + 1;
        [(j * w1 + i, 3), (j * w1 + i + 1, 2), ((j + 1) * w1 + i, 1), ((j + 1) * w1 + i + 1, 0)]
    }

    fn corner_pos(&self, ci: usize, slot: usize) -> [f32; 3] {
        let w1 = self.c.w + 1;
        [self.c.xs[ci % w1], self.c.ys[ci / w1], self.val[ci][slot]]
    }

    /// The vertex of a corner for the cell in `slot`, made the first time.
    fn vertex(&mut self, m: &mut MeshData, ci: usize, slot: usize) -> u32 {
        let g = self.grp[ci][slot] as usize;
        if self.vid[ci][g] != NONE {
            return self.vid[ci][g];
        }
        let w = self.c.w;
        let (a, b) = (ci % (w + 1), ci / (w + 1));
        // The colour: the mean of the cells in the group.
        let mut col = [0.0; 3];
        let mut k = 0.0;
        for (s, (da, db)) in [(0usize, 0usize), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
            if self.grp[ci][s] as usize == g {
                let cell = (b + db - 1) * w + (a + da - 1);
                for c in 0..3 {
                    col[c] += self.c.top[cell][c];
                }
                k += 1.0;
            }
        }
        let n = self.nrm[ci][g];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let normal = if len > 1e-12 { [n[0] / len, n[1] / len, n[2] / len] } else { [0.0, 0.0, 1.0] };
        let id = m.positions.len() as u32;
        m.positions.push(self.corner_pos(ci, slot));
        m.normals.push(normal);
        m.colors.push(scale3(col, 1.0 / k));
        self.vid[ci][g] = id;
        id
    }

    /// The tops of the cells `i0..i1` by `j0..j1`, counter-clockwise seen from above.
    pub fn tops(&mut self, m: &mut MeshData, i0: usize, i1: usize, j0: usize, j1: usize) {
        for j in j0..j1 {
            for i in i0..i1 {
                if !self.c.z[j * self.c.w + i].is_finite() {
                    continue;
                }
                let q = self.quad(i, j);
                let v = q.map(|(ci, slot)| self.vertex(m, ci, slot));
                let z = q.map(|(ci, slot)| self.val[ci][slot]);
                if split_00_11(z[0], z[1], z[2], z[3]) {
                    m.indices.extend([v[0], v[1], v[3], v[0], v[3], v[2]]);
                } else {
                    m.indices.extend([v[0], v[1], v[2], v[1], v[3], v[2]]);
                }
            }
        }
    }

    /// The walls between cells: on the east and north sides of the cells
    /// `i0..i1` by `j0..j1`, and on the west and south sides of the range.
    pub fn walls(&mut self, m: &mut MeshData, i0: usize, i1: usize, j0: usize, j1: usize) {
        let (w, h) = (self.c.w, self.c.h);
        for j in j0..j1 {
            for i in i0..i1 {
                if i + 1 < w {
                    self.east_wall(m, i, j);
                }
                if j + 1 < h {
                    self.north_wall(m, i, j);
                }
                if i == i0 && i > 0 {
                    self.east_wall(m, i - 1, j);
                }
                if j == j0 && j > 0 {
                    self.north_wall(m, i, j - 1);
                }
            }
        }
    }

    fn east_wall(&mut self, m: &mut MeshData, i: usize, j: usize) {
        let w1 = self.c.w + 1;
        let (a, b) = (j * self.c.w + i, j * self.c.w + i + 1);
        self.wall(m, a, b, (j * w1 + i + 1, 2, 3), ((j + 1) * w1 + i + 1, 0, 1), [1.0, 0.0, 0.0]);
    }

    fn north_wall(&mut self, m: &mut MeshData, i: usize, j: usize) {
        let w1 = self.c.w + 1;
        let (a, b) = (j * self.c.w + i, (j + 1) * self.c.w + i);
        self.wall(m, a, b, ((j + 1) * w1 + i, 1, 3), ((j + 1) * w1 + i + 1, 0, 2), [0.0, 1.0, 0.0]);
    }

    /// The wall between cells `a` and `b` along the edge from corner `e1` to
    /// `e2` (each: corner, slot of `a`, slot of `b`); `out` points from `a`
    /// to `b`.
    fn wall(&mut self, m: &mut MeshData, a: usize, b: usize, e1: (usize, usize, usize), e2: (usize, usize, usize), out: [f32; 3]) {
        let (za, zb) = (self.c.z[a], self.c.z[b]);
        if !za.is_finite() || !zb.is_finite() {
            return;
        }
        let same1 = self.grp[e1.0][e1.1] == self.grp[e1.0][e1.2];
        let same2 = self.grp[e2.0][e2.1] == self.grp[e2.0][e2.2];
        if same1 && same2 {
            return;
        }
        let a_high = za >= zb;
        let (hs1, ls1, hs2, ls2) = if a_high { (e1.1, e1.2, e2.1, e2.2) } else { (e1.2, e1.1, e2.2, e2.1) };
        let normal = if a_high { out } else { [-out[0], -out[1], -out[2]] };
        let color = self.c.side[if a_high { a } else { b }];
        let p = |me: &Self, ci: usize, slot: usize| me.corner_pos(ci, slot);
        let corners = [p(self, e1.0, hs1), p(self, e2.0, hs2), p(self, e2.0, ls2), p(self, e1.0, ls1)];
        let base = m.positions.len() as u32;
        let keep: Vec<[f32; 3]> = match (same1, same2) {
            (false, false) => corners.to_vec(),
            (true, _) => vec![corners[0], corners[1], corners[2]],
            (_, true) => vec![corners[0], corners[1], corners[3]],
        };
        for q in &keep {
            m.positions.push(*q);
            m.normals.push(normal);
            m.colors.push(color);
        }
        if keep.len() == 4 {
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            m.indices.extend([base, base + 1, base + 2]);
        }
    }

    /// Curtains down from the outer edge of the whole grid to `bottom` (per
    /// cell), so no gap shows between this mesh and a coarser one beside it.
    pub fn skirts(&mut self, m: &mut MeshData, bottom: &[f32]) {
        let (w, h) = (self.c.w, self.c.h);
        let w1 = w + 1;
        // (cell, corner 1, slot 1, corner 2, slot 2, outward normal)
        let mut edges: Vec<(usize, usize, usize, usize, usize, [f32; 3])> = Vec::new();
        for i in 0..w {
            edges.push((i, i, 3, i + 1, 2, [0.0, -1.0, 0.0]));
            let j = h - 1;
            edges.push((j * w + i, h * w1 + i, 1, h * w1 + i + 1, 0, [0.0, 1.0, 0.0]));
        }
        for j in 0..h {
            edges.push((j * w, j * w1, 3, (j + 1) * w1, 1, [-1.0, 0.0, 0.0]));
            let i = w - 1;
            edges.push((j * w + i, j * w1 + w, 2, (j + 1) * w1 + w, 0, [1.0, 0.0, 0.0]));
        }
        for (cell, c1, s1, c2, s2, normal) in edges {
            let lo = bottom[cell];
            if !self.c.z[cell].is_finite() || !lo.is_finite() {
                continue;
            }
            let (t1, t2) = (self.corner_pos(c1, s1), self.corner_pos(c2, s2));
            let lo = lo.min(t1[2]).min(t2[2]) - 1.0;
            let base = m.positions.len() as u32;
            for q in [t1, t2, [t2[0], t2[1], lo], [t1[0], t1[1], lo]] {
                m.positions.push(q);
                m.normals.push(normal);
                m.colors.push(self.c.side[cell]);
            }
            m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

/// The corner coordinates of a tile's cells: each sample is the middle of
/// a cell one step wide; the cells on the tile's edges are cut in half there,
/// so the tile edge runs through the middle of the samples two tiles share.
pub fn tile_corners(n: usize, step: f32) -> Vec<f32> {
    let mut v = Vec::with_capacity(n + 1);
    v.push(0.0);
    for k in 1..n {
        v.push((k as f32 - 0.5) * step);
    }
    v.push((n - 1) as f32 * step);
    v
}

/// The mesh of a tile's look in the tile's own frame: x, y in metres from
/// sample (0, 0), z the world height. Flat-topped cells that join smoothly
/// where neighbours are close in height (ground, slopes, ramps) and stand
/// apart with vertical walls where they are not (buildings, trees, poles),
/// water at sea level, and curtains down from the tile's edges (see
/// [`Blocky`]). The edge cells need nothing from the next tile: the edge runs
/// through samples both tiles have, so both draw the same height there.
pub fn look_mesh(l: &Look) -> MeshData {
    let n = l.n;
    let xs = tile_corners(n, l.step);
    let tol: Vec<f32> = l.kind.iter().map(|k| tile_tolerance(*k)).collect();
    let mut b = Blocky::new(Cells { w: n, h: n, xs: &xs, ys: &xs, z: &l.z, tol: &tol, top: &l.top, side: &l.side });
    let mut m = MeshData::default();
    b.tops(&mut m, 0, n, 0, n);
    b.walls(&mut m, 0, n, 0, n);
    b.skirts(&mut m, &l.ground);
    m
}

/// The mesh of one tile (see [`look_mesh`]).
pub fn tile_mesh(t: &Tile) -> MeshData {
    look_mesh(&look(t))
}

/// The 3D view's mesh id of a tile: a tag in the top byte, then 28 bits of
/// each index.
pub fn mesh_id(key: TileKey) -> u64 {
    const TAG: u64 = 0x4D << 56;
    let ix = (key.0 as u32 as u64) & 0x0FFF_FFFF;
    let iy = (key.1 as u32 as u64) & 0x0FFF_FFFF;
    TAG | (ix << 28) | iy
}

/// Where a tile's mesh origin sits in the scene of a place: worked out in
/// f64 first, so the small f32 numbers stay exact far from the map's centre.
pub fn tile_offset(x0: f64, y0: f64, place: [f64; 3]) -> [f32; 3] {
    [(x0 - place[0]) as f32, (y0 - place[1]) as f32, (GROUND_BELOW_POSITION - place[2]) as f32]
}

/// One tile in a place's scene.
pub fn instance(key: TileKey, x0: f64, y0: f64, version: u64, mesh: Arc<MeshData>, place: [f64; 3]) -> MeshInstance {
    MeshInstance {
        id: mesh_id(key),
        version,
        data: mesh,
        offset: tile_offset(x0, y0, place),
        heading: 0.0,
        // The vertex colours carry the look.
        basis: None,
        surface: vodka_view3d::Surface::StandIn,
        color: Color32::WHITE,
        texture: None,
        material: Default::default(),
    }
}

// ---------------------------------------------------------------------------
// Made-up tiles (tests and `--fake-map`)

/// Rolling ground with a few flat-topped blocks, around a place at `place`
/// (its position; the ground under it is 1 m lower and exactly flat there).
/// A small patch has no ground, to show a hole.
pub fn fake_height(place: [f64; 3], x: f64, y: f64) -> f32 {
    let g = place[2] - GROUND_BELOW_POSITION;
    let (dx, dy) = (x - place[0], y - place[1]);
    // Calm near the place, rolling further out.
    let calm = (((dx * dx + dy * dy).sqrt() - 25.0) / 60.0).clamp(0.0, 1.0);
    let ground = g + calm * (3.0 * (dx / 37.0).sin() * (dy / 53.0).cos() + 0.02 * dx);
    // (centre x, centre y, half width, half depth, height above the ground)
    const BLOCKS: [(f64, f64, f64, f64, f64); 6] = [
        (32.0, 6.0, 8.0, 6.0, 7.0),
        (-30.0, 36.0, 10.0, 10.0, 12.0),
        (58.0, -52.0, 15.0, 5.0, 4.5),
        (-95.0, -80.0, 22.0, 16.0, 24.0),
        (120.0, 110.0, 12.0, 30.0, 16.0),
        (-150.0, 140.0, 18.0, 9.0, 9.0),
    ];
    for (cx, cy, hw, hd, top) in BLOCKS {
        if (dx - cx).abs() <= hw && (dy - cy).abs() <= hd {
            return (g + calm * 1.5 + top) as f32;
        }
    }
    if (dx + 20.0).abs() <= 3.0 && (dy + 28.0).abs() <= 3.0 {
        return f32::NAN;
    }
    ground as f32
}

/// Writes a 3 by 3 block of made-up 2 m tiles around `place` into `dir`.
/// Returns the files written.
pub fn write_fake_tiles(dir: &Path, place: [f64; 3]) -> std::io::Result<Vec<PathBuf>> {
    let (cx, cy) = tile_index(place[0], place[1]);
    let mut out = Vec::new();
    for dj in -1..=1 {
        for di in -1..=1 {
            let key = (cx + di, cy + dj);
            let t = Tile::from_fn(key, 65, |x, y| fake_height(place, x, y));
            let path = dir.join(file_name(key));
            t.write(&path)?;
            out.push(path);
        }
    }
    Ok(out)
}

fn smooth64(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The middle of the made-up town, from the place (metres east, north).
pub const FAKE_TOWN: [f64; 2] = [1500.0, -1200.0];
/// Half the side of the made-up town's flat square.
pub const FAKE_TOWN_HALF: f64 = 800.0;

/// A made-up world around a place, kilometres wide: the place's own
/// surroundings ([`fake_height`]) in the middle, rolling land, mountains to
/// the north-east, a flat town with blocks like buildings to the south-east,
/// the sea (its floor, 15 m deep) beyond a wavy coast to the south-west, and
/// a few small holes.
pub fn fake_world_height(place: [f64; 3], x: f64, y: f64) -> f32 {
    let (dx, dy) = (x - place[0], y - place[1]);
    let d = (dx * dx + dy * dy).sqrt();
    if d < 220.0 {
        return fake_height(place, x, y);
    }
    let far = fake_land(place, dx, dy);
    if d >= 420.0 {
        return far;
    }
    let near = fake_height(place, x, y);
    let t = smooth64(220.0, 420.0, d) as f32;
    match (near.is_finite(), far.is_finite()) {
        (true, true) => near + (far - near) * t,
        (false, _) if t < 0.5 => near,
        (_, false) if t >= 0.5 => far,
        _ => {
            if near.is_finite() {
                near
            } else {
                far
            }
        }
    }
}

fn fake_land(place: [f64; 3], dx: f64, dy: f64) -> f32 {
    let g = place[2] - GROUND_BELOW_POSITION;
    // Small holes (no ground found), one in a few hundred 64 m squares.
    let (hx, hy) = ((dx / 64.0).floor() as i64, (dy / 64.0).floor() as i64);
    if hash2(hx, hy).is_multiple_of(397) && (dx - hx as f64 * 64.0 - 32.0).abs() < 4.0 && (dy - hy as f64 * 64.0 - 32.0).abs() < 4.0 {
        return f32::NAN;
    }
    let rolling = 12.0 * (dx / 230.0).sin() * (dy / 310.0).cos() + 5.0 * ((dx + dy) / 97.0).sin();
    let rise = smooth64(1200.0, 4500.0, dx * 0.45 + dy * 0.6);
    let mountains = rise * (260.0 * (1.0 - ((dx / 700.0).sin() * (dy / 850.0).cos()).abs()) + 60.0 * (dx / 310.0).sin() * (dy / 270.0).sin());
    let mut h = g + rolling + mountains;
    // The town: flat, with a block on most 64 m squares.
    let (tx, ty) = ((dx - FAKE_TOWN[0]).abs(), (dy - FAKE_TOWN[1]).abs());
    let edge = tx.max(ty);
    if edge < FAKE_TOWN_HALF + 150.0 {
        let flat = g + 4.0;
        let k = 1.0 - smooth64(FAKE_TOWN_HALF, FAKE_TOWN_HALF + 150.0, edge);
        h = h + (flat - h) * k;
        if edge < FAKE_TOWN_HALF - 40.0 {
            let (bx, by) = ((dx / 64.0).floor(), (dy / 64.0).floor());
            let r = hash2(bx as i64 + 7, by as i64 - 3);
            if !r.is_multiple_of(5) {
                let half_w = 10.0 + (r >> 8) as f64 % 14.0;
                let half_d = 10.0 + (r >> 16) as f64 % 14.0;
                let top = 6.0 + (r >> 24) as f64 % 55.0;
                let (cx, cy) = (bx * 64.0 + 32.0, by * 64.0 + 32.0);
                if (dx - cx).abs() <= half_w && (dy - cy).abs() <= half_d {
                    h = flat + top;
                }
            }
        }
    }
    // The coast: land falls to the sea floor to the south-west.
    let inland = (dx + dy) * std::f64::consts::FRAC_1_SQRT_2 + 3500.0 + 400.0 * (dy / 900.0).sin() + 250.0 * (dx / 1300.0).cos();
    let land = smooth64(-250.0, 200.0, inland);
    let sea_floor = -15.0;
    (sea_floor + (h.max(sea_floor + 2.0) - sea_floor) * land) as f32
}

/// The tiles of a made-up map `tiles` by `tiles` tiles around the place's
/// tile (it sits in the middle).
pub fn fake_world_keys(place: [f64; 3], tiles: u32) -> Vec<TileKey> {
    let (cx, cy) = tile_index(place[0], place[1]);
    let lo = (cx - tiles as i32 / 2, cy - tiles as i32 / 2);
    let mut out = Vec::with_capacity((tiles * tiles) as usize);
    for j in 0..tiles as i32 {
        for i in 0..tiles as i32 {
            out.push((lo.0 + i, lo.1 + j));
        }
    }
    out
}

/// Writes a whole made-up map of `tiles` by `tiles` 2 m tiles
/// ([`fake_world_height`]) into `dir`, on several threads and without
/// waiting for the disk. Returns how many files were written.
pub fn write_fake_world(dir: &Path, place: [f64; 3], tiles: u32) -> std::io::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let keys = fake_world_keys(place, tiles);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
    let results: Vec<std::io::Result<usize>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|k| {
                let keys = &keys;
                s.spawn(move || -> std::io::Result<usize> {
                    let mut n = 0;
                    for key in keys.iter().skip(k).step_by(threads) {
                        let t = Tile::from_fn(*key, 65, |x, y| fake_world_height(place, x, y));
                        write_replacing(&dir.join(file_name(*key)), &t.to_bytes(), false)?;
                        n += 1;
                    }
                    Ok(n)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(std::io::Error::other("a writer thread failed")))).collect()
    });
    let mut total = 0;
    for r in results {
        total += r?;
    }
    Ok(total)
}

#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("test-tmp").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(key: TileKey, n: u32, z: f32) -> Tile {
        Tile::from_fn(key, n, |_, _| z)
    }

    #[test]
    fn index_arithmetic_with_negative_coordinates() {
        assert_eq!(tile_index(0.0, 0.0), (0, 0));
        assert_eq!(tile_index(127.99, 255.9), (0, 1));
        assert_eq!(tile_index(128.0, 256.0), (1, 2));
        assert_eq!(tile_index(-0.01, -0.5), (-1, -1));
        assert_eq!(tile_index(-128.0, -128.01), (-1, -2));
        assert_eq!(tile_index(-461.0, 1223.5), (-4, 9));
        assert_eq!(tile_origin((-4, 9)), [-512.0, 1152.0]);
        assert_eq!(file_name((-4, 9)), "t_-4_9.vmt");
        assert_eq!(parse_file_name("t_-4_9.vmt"), Some((-4, 9)));
        assert_eq!(parse_file_name("t_12_-30.vmt"), Some((12, -30)));
        assert_eq!(parse_file_name("t_-1_-1.vmt"), Some((-1, -1)));
        assert_eq!(parse_file_name("t_1.vmt"), None);
        assert_eq!(parse_file_name("t_1_2.vmt.tmp"), None);
        assert_eq!(parse_file_name("x_1_2.vmt"), None);
        // Mesh ids differ for neighbours, also across zero.
        let ids: std::collections::HashSet<u64> = [(-1, -1), (-1, 0), (0, -1), (0, 0), (1, 0), (0, 1)].iter().map(|k| mesh_id(*k)).collect();
        assert_eq!(ids.len(), 6);
    }

    #[test]
    fn tile_round_trip_in_memory_and_on_disk() {
        let mut t = Tile::from_fn((-4, 9), 65, |x, y| (x * 0.01 + y * 0.002) as f32);
        t.heights[100] = f32::NAN;
        assert_eq!(t.step, 2.0);
        assert_eq!((t.x0, t.y0), (-512.0, 1152.0));
        let b = t.to_bytes();
        assert_eq!(b.len(), 32 + 65 * 65 * 4);
        assert_eq!(&b[0..4], b"VMT1");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 65);
        assert_eq!(f32::from_le_bytes(b[8..12].try_into().unwrap()), 2.0);
        assert_eq!(f32::from_le_bytes(b[12..16].try_into().unwrap()), 0.0);
        assert_eq!(f64::from_le_bytes(b[16..24].try_into().unwrap()), -512.0);
        assert_eq!(f64::from_le_bytes(b[24..32].try_into().unwrap()), 1152.0);
        // Sample (i 3, j 1) is at index 1 * 65 + 3.
        let k = 32 + (65 + 3) * 4;
        assert_eq!(f32::from_le_bytes(b[k..k + 4].try_into().unwrap()), t.height(3, 1));
        let back = Tile::from_bytes(&b).unwrap();
        assert!(back.heights[100].is_nan());
        assert_eq!(back.n, 65);
        assert_eq!(back.heights[101], t.heights[101]);

        let dir = test_dir("tile");
        let path = dir.join(file_name((-4, 9)));
        t.write(&path).unwrap();
        let again = Tile::read(&path).unwrap();
        assert_eq!(again.to_bytes(), b);
        assert!(!dir.join("t_-4_9.vmt.tmp").exists());

        // Broken files are refused.
        assert!(Tile::from_bytes(&b[..31]).is_err());
        assert!(Tile::from_bytes(&b[..b.len() - 4]).is_err());
        let mut bad = b.clone();
        bad[0] = b'X';
        assert!(Tile::from_bytes(&bad).is_err());
        let mut bad = b.clone();
        bad[8..12].copy_from_slice(&3.0f32.to_le_bytes());
        assert!(Tile::from_bytes(&bad).is_err(), "65 samples of 3 m are not 128 m");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The vertex indices of the tops (normals pointing up) and of the walls
    /// and curtains (horizontal normals).
    fn tops_and_walls(m: &MeshData) -> (Vec<usize>, Vec<usize>) {
        let tops = (0..m.positions.len()).filter(|&i| m.normals[i][2] > 0.1).collect();
        let walls = (0..m.positions.len()).filter(|&i| m.normals[i][2] == 0.0).collect();
        (tops, walls)
    }

    /// Whether a vertex lies on the tile's outer edge (curtains hang there).
    fn on_edge(p: [f32; 3]) -> bool {
        p[0] == 0.0 || p[1] == 0.0 || p[0] == 128.0 || p[1] == 128.0
    }

    #[test]
    fn flat_ground_is_one_smooth_surface() {
        let n = 5u32;
        let m = tile_mesh(&flat((0, 0), n, 10.0));
        assert!(m.validate().is_ok());
        let (tops, walls) = tops_and_walls(&m);
        // One vertex per corner of the 5 by 5 cells; the edge cells are half wide.
        assert_eq!(tops.len(), 36);
        assert_eq!(m.positions[tops[0]], [0.0, 0.0, 10.0]);
        assert_eq!(m.positions[tops[1]], [16.0, 0.0, 10.0]);
        assert_eq!(m.positions[*tops.last().unwrap()], [128.0, 128.0, 10.0]);
        assert!(tops.iter().all(|&i| m.normals[i] == [0.0, 0.0, 1.0]));
        // No walls, only the curtains along the edges (4 sides by 5 cells).
        assert_eq!(walls.len(), 4 * 5 * 4);
        assert!(walls.iter().all(|&i| on_edge(m.positions[i])));
        assert_eq!(m.indices.len() / 3, 5 * 5 * 2 + 4 * 5 * 2);
        // Every top triangle is counter-clockwise seen from above.
        for tri in m.indices.chunks_exact(3) {
            if m.normals[tri[0] as usize][2] < 0.5 {
                continue;
            }
            let [a, b, c] = [0, 1, 2].map(|k| m.positions[tri[k] as usize]);
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            assert!(cross > 0.0);
        }
        // A hill side rising to the east by 0.5 m per metre (2 m a sample):
        // one smooth slope, no steps, normals leaning west.
        let t = Tile::from_fn((0, 0), 33, |x, _| (5.0 + x * 0.5) as f32);
        let m = tile_mesh(&t);
        let (tops, walls) = tops_and_walls(&m);
        assert!(walls.iter().all(|&i| on_edge(m.positions[i])), "no walls on a slope");
        let l = (0.25f32 + 1.0).sqrt();
        let want = [-0.5 / l, 0.0, 1.0 / l];
        for &i in &tops {
            let p = m.positions[i];
            assert!((p[2] - (5.0 + p[0] * 0.5)).abs() < 1e-4, "{p:?} is on the slope");
            for k in 0..3 {
                assert!((m.normals[i][k] - want[k]).abs() < 1e-4, "{:?}", m.normals[i]);
            }
        }
        assert!(look(&t).kind.iter().all(|k| *k == Kind::Ground), "a slope is ground to its edges");
    }

    #[test]
    fn buildings_are_boxes_with_flat_roofs_and_vertical_walls() {
        // A 22 m block 8 m high on flat ground 2 m above the sea.
        let inside = |x: f64, y: f64| (50.0..=70.0).contains(&x) && (50.0..=70.0).contains(&y);
        let t = Tile::from_fn((0, 0), 65, |x, y| if inside(x, y) { 10.0 } else { 2.0 });
        let l = look(&t);
        assert_eq!(l.kind[30 * 65 + 30], Kind::Built);
        assert_eq!(l.kind[5 * 65 + 5], Kind::Ground);
        assert!((l.ground[30 * 65 + 30] - 2.0).abs() < 1e-4, "the ground under the block");
        let m = look_mesh(&l);
        assert!(m.validate().is_ok());
        let (tops, walls) = tops_and_walls(&m);
        // The roof: 11 by 11 cells of 2 m (x 49 to 71), flat at 10 m.
        let roof: Vec<usize> = tops.iter().copied().filter(|&i| m.positions[i][2] == 10.0).collect();
        assert_eq!(roof.len(), 12 * 12);
        for &i in &roof {
            let p = m.positions[i];
            assert!((49.0..=71.0).contains(&p[0]) && (49.0..=71.0).contains(&p[1]), "{p:?}");
            assert_eq!(m.normals[i], [0.0, 0.0, 1.0], "a flat roof");
        }
        // Nothing slopes: every top is at 10 or at 2.
        assert!(tops.iter().all(|&i| m.positions[i][2] == 10.0 || m.positions[i][2] == 2.0));
        // Walls: vertical, from 2 to 10 m, on the block's outline.
        let inner: Vec<usize> = walls.iter().copied().filter(|&i| !on_edge(m.positions[i])).collect();
        assert_eq!(inner.len(), 4 * 11 * 4);
        for &i in &inner {
            let p = m.positions[i];
            assert!(p[2] == 2.0 || p[2] == 10.0);
            assert!(p[0] == 49.0 || p[0] == 71.0 || p[1] == 49.0 || p[1] == 71.0, "{p:?}");
        }
        for tri in m.indices.chunks_exact(3) {
            let n = m.normals[tri[0] as usize];
            let p = [tri[0], tri[1], tri[2]].map(|i| m.positions[i as usize]);
            if n[2] != 0.0 || on_edge(p[0]) {
                continue;
            }
            // Vertical, and facing out of the block.
            let want = if p.iter().all(|q| q[0] == 49.0) {
                [-1.0, 0.0, 0.0]
            } else if p.iter().all(|q| q[0] == 71.0) {
                [1.0, 0.0, 0.0]
            } else if p.iter().all(|q| q[1] == 49.0) {
                [0.0, -1.0, 0.0]
            } else {
                assert!(p.iter().all(|q| q[1] == 71.0), "a wall is vertical: {p:?}");
                [0.0, 1.0, 0.0]
            };
            assert_eq!(n, want, "{p:?}");
        }
        // Colours: a light roof, darker walls, a paved street around it.
        let lum = |c: [f32; 3]| c[0] + c[1] + c[2];
        let roof_c = m.colors[roof[0]];
        let wall_c = m.colors[inner[0]];
        let street = l.top[30 * 65 + 22];
        assert!(lum(roof_c) > lum(street), "{roof_c:?} {street:?}");
        assert!(lum(wall_c) < lum(roof_c));
        assert!((street[0] - street[1]).abs() < 0.05 && (street[1] - street[2]).abs() < 0.05, "grey, not grass: {street:?}");
        // Two buildings of different heights differ in colour, one is the same everywhere.
        assert_ne!(roof_color(10.0), roof_color(25.0));
        assert_eq!(roof_color(10.0), roof_color(10.1));
    }

    #[test]
    fn trees_and_poles_are_columns_and_hills_stay_smooth() {
        // A rolling hill with a 15 m pole and a small wood.
        let hill = |x: f64, y: f64| 20.0 + 8.0 * (x / 40.0).sin() * (y / 50.0).cos();
        let t = Tile::from_fn((0, 0), 65, |x, y| {
            let g = hill(x, y);
            if x == 40.0 && y == 40.0 {
                (g + 15.0) as f32
            } else if (90.0..=100.0).contains(&x) && (90.0..=100.0).contains(&y) {
                let r = hash2(x as i64, y as i64);
                (g + 3.0 + (r % 9) as f64) as f32
            } else {
                g as f32
            }
        });
        let l = look(&t);
        assert_eq!(l.kind[20 * 65 + 20], Kind::Plant, "the pole");
        assert_eq!(l.kind[47 * 65 + 47], Kind::Plant, "the wood");
        let ground = l.kind.iter().filter(|k| **k == Kind::Ground).count();
        assert_eq!(ground, 65 * 65 - 1 - 36, "the hill is all ground");
        let m = look_mesh(&l);
        let (tops, walls) = tops_and_walls(&m);
        // The pole: a flat 2 by 2 m top at its height and four walls round it.
        let pz = (hill(40.0, 40.0) + 15.0) as f32;
        let top: Vec<[f32; 3]> = tops.iter().map(|&i| m.positions[i]).filter(|p| p[2] == pz).collect();
        assert_eq!(top.len(), 4);
        assert!(top.iter().all(|p| (39.0..=41.0).contains(&p[0]) && (39.0..=41.0).contains(&p[1])));
        let pole_walls = walls.iter().filter(|&&i| {
            let p = m.positions[i];
            (39.0..=41.0).contains(&p[0]) && (39.0..=41.0).contains(&p[1]) && p[2] == pz
        });
        assert_eq!(pole_walls.count(), 4 * 2);
        // Away from the pole and the wood there are no walls on the hill.
        let stray = walls.iter().filter(|&&i| {
            let p = m.positions[i];
            !on_edge(p)
                && !((37.0..=43.0).contains(&p[0]) && (37.0..=43.0).contains(&p[1]))
                && !((87.0..=103.0).contains(&p[0]) && (87.0..=103.0).contains(&p[1]))
        });
        assert_eq!(stray.count(), 0);
        // Plants are green.
        let c = l.top[47 * 65 + 47];
        assert!(c[1] > c[0] && c[1] > c[2]);
    }

    #[test]
    fn the_sea_bed_is_drawn_as_water_at_sea_level() {
        // The bed 6 m deep in the west, a beach rising out of it to the east.
        let t = Tile::from_fn((0, 0), 65, |x, _| (-6.0 + x * 0.08) as f32);
        let l = look(&t);
        for i in 0..65 {
            let x = i as f32 * 2.0;
            let k = 30 * 65 + i;
            let want = if t.heights[k] < SEA_LEVEL { Kind::Water } else { Kind::Ground };
            assert_eq!(l.kind[k], want, "x {x}");
            assert_eq!(l.z[k], t.heights[k].max(SEA_LEVEL));
        }
        // Water is blue; the beach just above it is sand.
        let w = l.top[30 * 65 + 2];
        assert!(w[2] > w[0] && w[2] > w[1]);
        let beach = l.top[30 * 65 + 40];
        assert!(beach[0] > beach[2] + 0.1, "{beach:?}");
        let m = look_mesh(&l);
        let (tops, _) = tops_and_walls(&m);
        assert!(tops.iter().all(|&i| m.positions[i][2] >= SEA_LEVEL), "nothing drawn under the water");
        let flat_water = tops.iter().filter(|&&i| m.positions[i][2] == SEA_LEVEL && m.positions[i][0] < 70.0).count();
        assert!(flat_water > 30 * 60, "{flat_water}");
    }

    #[test]
    fn small_holes_are_filled_and_large_ones_stay_open() {
        let n = 65u32;
        let mut t = flat((0, 0), n, 3.0);
        // One sample without an answer: filled, the mesh is whole.
        t.heights[(20 * n + 20) as usize] = f32::NAN;
        let whole = tile_mesh(&flat((0, 0), n, 3.0));
        let m = tile_mesh(&t);
        assert!(m.validate().is_ok());
        assert_eq!(m.indices.len(), whole.indices.len());
        // A 40 m square without answers: the middle stays open, nothing is
        // drawn there, and the rest is still there.
        let mut t = flat((0, 0), n, 3.0);
        for j in 20..40 {
            for i in 20..40 {
                t.heights[(j * n + i) as usize] = f32::NAN;
            }
        }
        let l = look(&t);
        assert_eq!(l.kind[30 * 65 + 30], Kind::None);
        assert_eq!(l.kind[20 * 65 + 20], Kind::Ground, "the edge of the hole is filled");
        let m = look_mesh(&l);
        assert!(m.validate().is_ok());
        assert!(m.positions.iter().all(|p| p[2].is_finite()));
        let (tops, _) = tops_and_walls(&m);
        assert!(!tops.iter().any(|&i| {
            let p = m.positions[i];
            (48.0..=70.0).contains(&p[0]) && (48.0..=70.0).contains(&p[1])
        }));
        assert!(m.indices.len() > whole.indices.len() / 2);
        // No ground at all: an empty mesh.
        let m = tile_mesh(&flat((0, 0), 5, f32::NAN));
        assert!(m.positions.is_empty() && m.indices.is_empty());
    }

    #[test]
    fn neighbouring_tiles_meet_at_their_shared_edge() {
        // A building and a slope across the edge between tiles (0, 0) and (1, 0).
        let f = |x: f64, y: f64| -> f32 {
            if (110.0..=150.0).contains(&x) && (30.0..=60.0).contains(&y) {
                25.0
            } else {
                (4.0 + y * 0.05 + (x / 30.0).sin()) as f32
            }
        };
        let a = tile_mesh(&Tile::from_fn((0, 0), 65, f));
        let b = tile_mesh(&Tile::from_fn((1, 0), 65, f));
        let edge = |m: &MeshData, x: f32| -> Vec<(i64, i64)> {
            let mut v: Vec<(i64, i64)> = (0..m.positions.len())
                .filter(|&i| m.normals[i][2] > 0.1 && m.positions[i][0] == x)
                .map(|i| ((m.positions[i][1] * 1000.0).round() as i64, (m.positions[i][2] * 1000.0).round() as i64))
                .collect();
            v.sort();
            v
        };
        let (ea, eb) = (edge(&a, 128.0), edge(&b, 0.0));
        assert!(!ea.is_empty());
        assert_eq!(ea, eb, "the tops meet on the edge, with the roof at the same height");
        assert!(ea.iter().any(|p| p.1 == 25_000));
    }

    #[test]
    fn meshes_stay_small_even_for_noise() {
        // Every sample a different height: walls everywhere, the worst case.
        let t = Tile::from_fn((0, 0), 65, |x, y| (hash2(x as i64, y as i64) % 300) as f32 / 10.0 + 1.0);
        let m = tile_mesh(&t);
        assert!(m.validate().is_ok());
        assert!(m.positions.len() < 60_000, "{}", m.positions.len());
        assert!(m.indices.len() / 3 < 45_000, "{}", m.indices.len() / 3);
        // Flat ground: one vertex per corner and the curtains.
        let m = tile_mesh(&flat((0, 0), 65, 3.0));
        assert_eq!(m.positions.len(), 66 * 66 + 4 * 65 * 4);
        assert_eq!(m.indices.len() / 3, 65 * 65 * 2 + 4 * 65 * 2);
    }

    #[test]
    fn running_extremes_and_the_bare_ground() {
        // The fast running min / max agrees with the plain one, NaN ignored.
        for r in 1..6usize {
            let v: Vec<f32> = (0..37).map(|i| if hash2(i, r as i64).is_multiple_of(7) { f32::NAN } else { (hash2(i, 9) % 100) as f32 }).collect();
            for min in [true, false] {
                let fast = run_extreme(&v, r, min);
                for i in 0..v.len() {
                    let w: Vec<f32> = v[i.saturating_sub(r)..(i + r + 1).min(v.len())].iter().copied().filter(|x| x.is_finite()).collect();
                    let want = if w.is_empty() {
                        f32::NAN
                    } else if min {
                        w.iter().copied().fold(f32::MAX, f32::min)
                    } else {
                        w.iter().copied().fold(f32::MIN, f32::max)
                    };
                    assert_eq!(fast[i].to_bits(), want.to_bits(), "r {r} i {i} min {min}");
                }
            }
        }
        // A plane comes back as it was, up to the edges; a narrow block goes.
        let n = 33;
        let plane: Vec<f32> = (0..n * n).map(|k| 3.0 + (k % n) as f32 * 0.7 - (k / n) as f32 * 0.4).collect();
        let g = bare_ground(&plane, n, 6);
        for k in 0..n * n {
            assert!((g[k] - plane[k]).abs() < 1e-4);
        }
        let mut block = vec![1.0f32; n * n];
        for j in 10..15 {
            for i in 10..15 {
                block[j * n + i] = 9.0;
            }
        }
        assert!(bare_ground(&block, n, 6).iter().all(|v| *v == 1.0));
    }

    #[test]
    fn ground_at_place_z_minus_one_is_at_view_height_zero() {
        for place in [[-461.0, 1223.5, 3.1], [3012.37, -2471.91, 251.6], [0.0, 0.0, 1.5]] {
            let g = (place[2] - 1.0) as f32;
            let key = tile_index(place[0], place[1]);
            let t = flat(key, 65, g);
            let mesh = Arc::new(tile_mesh(&t));
            let inst = instance(key, t.x0, t.y0, 1, mesh.clone(), place);
            assert_eq!(inst.id, mesh_id(key));
            let (tops, _) = tops_and_walls(&mesh);
            for &i in &tops {
                let z = inst.offset[2] + mesh.positions[i][2];
                assert!(z.abs() < 1e-4, "view height {z} for place {place:?}");
            }
            // The sample nearest the place is at the place's x, y within a step.
            let local = [(place[0] - t.x0) as f32, (place[1] - t.y0) as f32];
            assert!(local[0] >= 0.0 && local[0] < 128.0 && local[1] >= 0.0 && local[1] < 128.0);
            assert!((inst.offset[0] + local[0]).abs() < 1e-3);
            assert!((inst.offset[1] + local[1]).abs() < 1e-3);
        }
    }

    #[test]
    fn heights_between_samples() {
        // 3 by 3 samples: z = i + 10 j.
        let h: Vec<f32> = (0..9).map(|k| (k % 3) as f32 + 10.0 * (k / 3) as f32).collect();
        assert_eq!(grid_height(&h, 3, 3, 0.0, 0.0), Some(0.0));
        assert_eq!(grid_height(&h, 3, 3, 2.0, 2.0), Some(22.0));
        assert_eq!(grid_height(&h, 3, 3, 0.5, 1.5), Some(15.5));
        assert_eq!(grid_height(&h, 3, 3, 2.01, 0.0), None);
        assert_eq!(grid_height(&h, 3, 3, -0.01, 0.0), None);
        assert_eq!(grid_height(&h, 3, 3, f64::NAN, 0.0), None);
        // A missing corner: the nearest of the four counts.
        let mut holed = h.clone();
        holed[4] = f32::NAN; // (1, 1)
        assert_eq!(grid_height(&holed, 3, 3, 0.2, 0.2), Some(0.0));
        assert_eq!(grid_height(&holed, 3, 3, 1.8, 0.4), Some(2.0));
        assert_eq!(grid_height(&holed, 3, 3, 0.9, 0.9), None);
        // Through a tile, in world metres.
        let t = Tile::from_fn((-4, 9), 65, |x, y| (x * 0.01 + y * 0.002) as f32);
        let (x, y) = (-461.0, 1223.5);
        assert!((t.height_at(x, y).unwrap() - (x * 0.01 + y * 0.002) as f32).abs() < 1e-3);
        assert_eq!(t.height_at(-300.0, 1223.5), None, "outside the tile");
    }

    #[test]
    fn a_made_up_world_has_land_sea_hills_and_a_town() {
        let place = [-461.0, 1223.5, 3.1];
        let h = |dx: f64, dy: f64| fake_world_height(place, place[0] + dx, place[1] + dy);
        // The place's own surroundings are kept.
        assert!((h(0.0, 0.0) - 2.1).abs() < 1e-5);
        assert!(h(32.0, 6.0) > 8.0);
        // Sea floor far to the south-west, mountains to the north-east.
        assert!(h(-5000.0, -5000.0) <= -14.0);
        assert!(h(4000.0, 5000.0) > 50.0);
        assert!((0..20).map(|k| h(3000.0 + k as f64 * 150.0, 5000.0)).fold(f32::MIN, f32::max) > 150.0);
        // The town is flat at 4 m above the place's ground, with blocks.
        let mut ground = 0;
        let mut blocks = 0;
        for i in 0..40 {
            for j in 0..40 {
                let z = h(FAKE_TOWN[0] - 600.0 + i as f64 * 30.0, FAKE_TOWN[1] - 600.0 + j as f64 * 30.0);
                if (z - 6.1).abs() < 1e-3 {
                    ground += 1;
                } else if z > 12.0 {
                    blocks += 1;
                }
            }
        }
        assert!(ground > 300 && blocks > 100, "{ground} {blocks}");
        let keys = fake_world_keys(place, 4);
        assert_eq!(keys.len(), 16);
        assert!(keys.contains(&tile_index(place[0], place[1])));
    }

    #[test]
    fn fake_tiles_are_flat_under_the_place() {
        let place = [-461.0, 1223.5, 3.1];
        assert!((fake_height(place, place[0], place[1]) - 2.1).abs() < 1e-5);
        assert!((fake_height(place, place[0] + 5.0, place[1] - 5.0) - 2.1).abs() < 1e-5);
        assert!(fake_height(place, place[0] + 32.0, place[1] + 6.0) > 8.0, "a block");
        assert!(fake_height(place, place[0] - 20.0, place[1] - 28.0).is_nan(), "a hole");
        let dir = test_dir("fake");
        let files = write_fake_tiles(&dir, place).unwrap();
        assert_eq!(files.len(), 9);
        for f in &files {
            let t = Tile::read(f).unwrap();
            assert_eq!(t.n, 65);
            let key = parse_file_name(f.file_name().unwrap().to_str().unwrap()).unwrap();
            assert_eq!([t.x0, t.y0], tile_origin(key));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

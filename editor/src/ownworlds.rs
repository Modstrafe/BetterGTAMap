//! Whole worlds a project brought in itself: a town or an island somebody made
//! and lets others use, in its folder `worlds\<name>`. `world.json` says where it
//! is from and where it stands; its geometry lies beside it cut into cells, each
//! once as it is (`<x>_<y>.mmscene`), simplified to be seen from far away
//! (`.far.mmscene`), and as little more than blocks of one colour for the horizon
//! (`.low.mmscene`). Textures lie once in `textures`, by a number
//! made of what is in them. So the editor never has to hold all of it:
//! [`crate::worldstream`] loads what is near the camera.

use crate::gltf_in::{self, Imported, Options};
use crate::ownmodels::{name_for, name_is_valid, Own};
use crate::worldscene::{PartOut, Rows, SceneOut};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use vodka_view3d::scene::{TextureData, TextureFormat};
use vodka_view3d::{MeshData, Surface, Vec3};

pub const DIR: &str = "worlds";
/// The side of a cell, metres.
pub const CELL: f32 = 64.0;
/// More cells than this and the file's unit is surely not the metre.
const MAX_CELLS: usize = 40_000;
/// How a cell is simplified.
struct Level {
    ending: &'static str,
    /// How far a surface may lie from where it was, metres.
    off: f32,
    /// What is smaller than this is left out, metres, ...
    small: f32,
    /// ... and so is what hangs together in itself, as a window sill, up to this.
    bit: f32,
    /// Colours instead of textures, and so one mesh.
    plain: bool,
}

/// In full, from far away and for the horizon.
pub const LEVELS: usize = 3;
const LEVEL: [Level; LEVELS] = [
    Level { ending: "", off: 0.0, small: 0.0, bit: 0.0, plain: false },
    Level { ending: ".far", off: 0.4, small: 2.0, bit: 3.0, plain: false },
    Level { ending: ".low", off: 1.5, small: 7.0, bit: 6.0, plain: true },
];
/// The longest side of a texture seen from far away, pixels.
const FAR_SIDE: u32 = 64;

/// Columns and rows from the origin of the file.
pub type At = [i32; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub at: At,
    /// Around what is in it; in the coordinates of the file.
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    /// What the file of each level takes with its textures; 0: there is none.
    pub bytes: [u64; LEVELS],
    pub triangles: usize,
}

impl Cell {
    /// How far it is from a point on the map, in the coordinates of the file.
    pub fn away(&self, x: f64, y: f64) -> f64 {
        let off = |v: f64, k: usize| (f64::from(self.lo[k]) - v).max(v - f64::from(self.hi[k])).max(0.0);
        off(x, 0).hypot(off(y, 1))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OwnWorld {
    pub about: Own,
    /// Where the origin of the file stands in the world.
    pub at: [f64; 3],
    pub cells: Vec<Cell>,
    pub dir: PathBuf,
}

impl OwnWorld {
    pub fn file(&self, cell: &Cell, level: usize) -> PathBuf {
        file(&self.dir, cell.at, level)
    }

    pub fn texture(&self, number: u64) -> PathBuf {
        texture_file(&self.dir, number)
    }

    fn load(dir: &Path) -> Result<OwnWorld, String> {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let path = dir.join("world.json");
        let wrong = |e: String| format!("{}: {e}", path.display());
        let bytes = std::fs::read(&path).map_err(|e| wrong(e.to_string()))?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| wrong(e.to_string()))?;
        let three = |v: &Value| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?]);
        let at = v.get("at").and_then(three).ok_or_else(|| wrong("it does not say where it stands".into()))?;
        let cell = |v: &Value| -> Option<Cell> {
            let n = |k: &str, i: usize| v.get(k)?.get(i)?.as_i64();
            Some(Cell {
                at: [n("at", 0)?.try_into().ok()?, n("at", 1)?.try_into().ok()?],
                lo: three(v.get("lo")?)?.map(|v| v as f32),
                hi: three(v.get("hi")?)?.map(|v| v as f32),
                bytes: [n("bytes", 0)?.try_into().ok()?, n("bytes", 1)?.try_into().ok()?, n("bytes", 2)?.try_into().ok()?],
                triangles: v.get("triangles")?.as_u64()? as usize,
            })
        };
        let list = v.get("cells").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let cells: Option<Vec<Cell>> = list.iter().map(cell).collect();
        let cells = cells.filter(|c| !c.is_empty() && c.len() <= MAX_CELLS).ok_or_else(|| wrong("its cells cannot be read".into()))?;
        Ok(OwnWorld { about: Own::parse(name, &v), at, cells, dir: dir.to_owned() })
    }

    fn save(&self) -> Result<(), String> {
        let mut v = self.about.to_json();
        v["at"] = json!(self.at);
        v["cells"] = self.cells.iter().map(|c| json!({ "at": c.at, "lo": c.lo, "hi": c.hi, "bytes": c.bytes, "triangles": c.triangles })).collect();
        let text = serde_json::to_string(&v).map_err(|e| e.to_string())? + "\n";
        let path = self.dir.join("world.json");
        crate::model::write_atomic(&path, &text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn file(dir: &Path, [x, y]: At, level: usize) -> PathBuf {
    dir.join(format!("{x}_{y}{}.mmscene", LEVEL[level].ending))
}

fn texture_file(dir: &Path, number: u64) -> PathBuf {
    dir.join("textures").join(format!("{number:016x}.mmtx"))
}

/// The worlds of a project.
#[derive(Clone, Debug, Default)]
pub struct Atlas {
    dir: Option<PathBuf>,
    pub all: Vec<OwnWorld>,
    /// What lies there and cannot be read.
    pub broken: Vec<String>,
}

impl Atlas {
    pub fn load(project: &Path) -> Atlas {
        let dir = project.join(DIR);
        let mut a = Atlas::default();
        for path in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.is_dir() && path.file_name().and_then(|n| n.to_str()).is_some_and(name_is_valid) {
                match OwnWorld::load(&path) {
                    Ok(w) => a.all.push(w),
                    Err(e) => a.broken.push(e),
                }
            }
        }
        a.all.sort_by(|a, b| a.about.name.cmp(&b.about.name));
        a.dir = Some(dir);
        a
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn find(&self, name: &str) -> Option<&OwnWorld> {
        self.all.iter().find(|w| w.about.name == name)
    }

    /// Takes one that was written by [`write`]; one of its name goes.
    pub fn add(&mut self, w: OwnWorld) {
        self.all.retain(|o| o.about.name != w.about.name);
        let at = self.all.partition_point(|o| o.about.name < w.about.name);
        self.all.insert(at, w);
    }

    /// Puts the origin of one elsewhere.
    pub fn place(&mut self, name: &str, at: [f64; 3]) -> Result<(), String> {
        let w = self.all.iter_mut().find(|w| w.about.name == name).ok_or_else(|| format!("there is no world {name}"))?;
        if !at.iter().all(|v| v.is_finite()) {
            return Err("that is no place".into());
        }
        w.at = at;
        w.save()
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        let k = self.all.iter().position(|w| w.about.name == name).ok_or_else(|| format!("there is no world {name}"))?;
        let dir = &self.all[k].dir;
        std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        self.all.remove(k);
        Ok(())
    }
}

/// How a file is read to become a world: its cells get their own collision, and
/// there are many textures, so each is smaller than a single model's.
pub fn options(scale: f32, turn: f32) -> Options {
    Options { scale, turn, solid: false, side: 1024, ..Default::default() }
}

/// Cuts a model into cells and writes it to `worlds\<name>`. `say` hears how far
/// it is. What stood there before goes only when the new one is whole.
pub fn write(worlds: &Path, mut about: Own, at: [f64; 3], model: &Imported, say: &mut dyn FnMut(String)) -> Result<OwnWorld, String> {
    if !name_is_valid(&about.name) {
        return Err("a name has 1 to 64 small letters, digits and '_'".into());
    }
    (about.size, about.triangles, about.vehicle) = (model.about.size, model.about.triangles, false);
    let failed = |e: std::io::Error| format!("{}: {e}", worlds.display());
    let all: Vec<(At, Vec<Piece>)> = cut(&model.scene, CELL)?.into_iter().collect();
    std::fs::create_dir_all(worlds).map_err(failed)?;
    // The name of no world: one left by a crash is not taken for one.
    let new = tempfile::Builder::new().prefix(".new-").tempdir_in(worlds).map_err(failed)?;
    std::fs::create_dir(new.path().join("textures")).map_err(failed)?;
    let textures = &model.scene.textures;
    let common = Common {
        scene: &model.scene,
        simple: Simple::default(),
        numbers: numbers(textures),
        tones: textures.iter().map(|t| tone(t)).collect(),
        dir: new.path(),
        kept: Mutex::default(),
    };
    let next = AtomicUsize::new(0);
    let mut cells = Vec::new();
    std::thread::scope(|s| {
        let (tx, rx) = std::sync::mpsc::channel();
        for _ in 0..threads() {
            let (tx, all, next, common) = (tx.clone(), &all, &next, &common);
            s.spawn(move || {
                while let Some((at, pieces)) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if tx.send(write_cell(common, *at, pieces)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(tx);
        for c in rx {
            cells.extend(c?);
            say(format!("{} of {} parts", cells.len(), all.len()));
        }
        Ok::<(), String>(())
    })?;
    cells.sort_by_key(|c| c.at);
    if cells.is_empty() {
        return Err("there is nothing to see in it".into());
    }
    let mut world = OwnWorld { at, cells, dir: new.path().to_owned(), about };
    world.save()?;
    let place = worlds.join(&world.about.name);
    let old = worlds.join(format!(".old-{}", world.about.name));
    let _ = std::fs::remove_dir_all(&old);
    let was = place.exists();
    if was {
        std::fs::rename(&place, &old).map_err(failed)?;
    }
    if let Err(e) = std::fs::rename(new.path(), &place) {
        if was {
            let _ = std::fs::rename(&old, &place);
        }
        return Err(failed(e));
    }
    let _ = std::fs::remove_dir_all(&old);
    world.dir = place;
    Ok(world)
}

/// How many threads to work with.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().min(8))
}

/// What stands in a cell.
#[derive(Debug)]
enum Piece {
    /// A placement of the file, whole.
    Whole(usize),
    /// Corners of one part of a placement that reaches over several cells.
    Cut(usize, usize, Vec<u32>),
}

/// A placement's own frame in the file's.
struct Stand {
    rows: Rows,
    /// For normals: the same without what stretches.
    turn: [[f32; 3]; 3],
    mirrored: bool,
}

const HERE: Rows = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

impl Stand {
    fn new(rows: &Rows) -> Stand {
        let row = |r: usize| Vec3::new(rows[r][0], rows[r][1], rows[r][2]);
        // The cofactors: the inverse transposed, but for its length.
        let turn = [row(1).cross(row(2)), row(2).cross(row(0)), row(0).cross(row(1))];
        let mirrored = row(0).dot(turn[0]) < 0.0;
        let turn = turn.map(|v| if mirrored { v * -1.0 } else { v }.to_array());
        Stand { rows: *rows, turn, mirrored }
    }

    fn at(&self, p: [f32; 3]) -> [f32; 3] {
        self.rows.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
    }

    fn normal(&self, n: [f32; 3]) -> [f32; 3] {
        Vec3::from(self.turn.map(|r| r[0] * n[0] + r[1] * n[1] + r[2] * n[2])).normalized().to_array()
    }

    /// The corners of a triangle, so that it faces out in the file's frame.
    fn facing(&self, t: &[u32]) -> [u32; 3] {
        if self.mirrored {
            [t[0], t[2], t[1]]
        } else {
            [t[0], t[1], t[2]]
        }
    }

    /// Adds triangles of `from` to `to`, in the file's frame.
    fn bake(&self, from: &MeshData, indices: &[u32], to: &mut MeshData) {
        let mut new: HashMap<u32, u32> = HashMap::new();
        for t in indices.chunks_exact(3) {
            for i in self.facing(t) {
                let k = i as usize;
                let n = *new.entry(i).or_insert_with(|| {
                    to.positions.push(self.at(from.positions[k]));
                    to.normals.push(self.normal(from.normals.get(k).copied().unwrap_or([0.0, 0.0, 1.0])));
                    to.uvs.extend(from.uvs.get(k));
                    to.colors.extend(from.colors.get(k));
                    to.positions.len() as u32 - 1
                });
                to.indices.push(n);
            }
        }
    }
}

type Box3 = ([f32; 3], [f32; 3]);

fn around(points: impl Iterator<Item = [f32; 3]>) -> Option<Box3> {
    points.fold(None, |b: Option<Box3>, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some(([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))))
    })
}

fn cell_of(p: [f32; 3], side: f32) -> At {
    [(p[0] / side).floor() as i32, (p[1] / side).floor() as i32]
}

/// Which cell each thing belongs to: the one its middle is in. What is larger
/// than a cell is cut up.
fn cut(scene: &SceneOut, side: f32) -> Result<BTreeMap<At, Vec<Piece>>, String> {
    let mut all: BTreeMap<At, Vec<Piece>> = BTreeMap::new();
    for (n, (m, rows)) in scene.placements.iter().enumerate() {
        let s = Stand::new(rows);
        let model = &scene.models[*m as usize];
        let Some((lo, hi)) = around(model.iter().flat_map(|p| &p.data.positions).map(|p| s.at(*p))) else { continue };
        if hi[0] - lo[0] <= side * 1.5 && hi[1] - lo[1] <= side * 1.5 {
            all.entry(cell_of([0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5), side)).or_default().push(Piece::Whole(n));
        } else {
            for (k, part) in model.iter().enumerate() {
                let mut by: BTreeMap<At, Vec<u32>> = BTreeMap::new();
                for t in part.data.indices.chunks_exact(3) {
                    let c = [t[0], t[1], t[2]].map(|i| s.at(part.data.positions[i as usize]));
                    by.entry(cell_of([0, 1, 2].map(|k| (c[0][k] + c[1][k] + c[2][k]) / 3.0), side)).or_default().extend(t);
                }
                for (at, indices) in by {
                    all.entry(at).or_default().push(Piece::Cut(n, k, indices));
                }
            }
        }
        if all.len() > MAX_CELLS {
            return Err("it is larger than any world: its scale is surely another one".into());
        }
    }
    Ok(all)
}

/// What all cells of a world are made from.
struct Common<'a> {
    scene: &'a SceneOut,
    simple: Simple,
    /// A number for each texture, made of what is in it.
    numbers: Vec<u64>,
    /// The colour each has on the whole.
    tones: Vec<[f32; 3]>,
    dir: &'a Path,
    /// The textures that were written.
    kept: Mutex<BTreeSet<u64>>,
}

fn numbers(textures: &[Arc<TextureData>]) -> Vec<u64> {
    let number = |t: &Arc<TextureData>| {
        let mut h = DefaultHasher::new();
        (t.width, t.height, t.format as u8, t.levels, &t.data).hash(&mut h);
        h.finish()
    };
    textures.iter().map(number).collect()
}

/// The colour of a texture on the whole, as its file has it.
fn tone(t: &TextureData) -> [f32; 3] {
    use texpresso::Format;
    let levels = t.level_ranges();
    let Some((w, h, at)) = levels.last().cloned() else { return [1.0; 3] };
    let data = &t.data[at];
    let unpacked = |f: Format| {
        let mut out = vec![0; w as usize * h as usize * 4];
        f.decompress(data, w as usize, h as usize, &mut out);
        out
    };
    let pixels = match t.format {
        TextureFormat::Rgba8 => data.to_vec(),
        TextureFormat::Bc1 => unpacked(Format::Bc1),
        TextureFormat::Bc2 => unpacked(Format::Bc2),
        TextureFormat::Bc3 => unpacked(Format::Bc3),
        _ => return [1.0; 3],
    };
    let mut sum = [0.0f32; 4];
    for p in pixels.chunks_exact(4) {
        let a = f32::from(p[3]) / 255.0;
        (0..3).for_each(|k| sum[k] += f32::from(p[k]) / 255.0 * a);
        sum[3] += a;
    }
    [0, 1, 2].map(|k| if sum[3] > 0.0 { sum[k] / sum[3] } else { 1.0 })
}

fn write_cell(all: &Common, at: At, pieces: &[Piece]) -> Result<Option<Cell>, String> {
    let near = near_scene(pieces, all.scene);
    let corners = near.0.placements.iter().flat_map(|(m, rows)| {
        let s = Stand::new(rows);
        near.0.models[*m as usize].iter().flat_map(|p| &p.data.positions).map(move |p| s.at(*p))
    });
    let Some((lo, hi)) = around(corners) else { return Ok(None) };
    let of_model = |m: u32| near.0.models[m as usize].iter().map(|p| p.data.indices.len() / 3).sum::<usize>();
    let triangles = near.0.placements.iter().map(|(m, _)| of_model(*m)).sum();
    let mut bytes = [0; LEVELS];
    let keep = |path: PathBuf, data: &[u8]| std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()));
    for (k, (s, from)) in [near, far_scene(pieces, all, &LEVEL[1]), far_scene(pieces, all, &LEVEL[2])].iter().enumerate() {
        if s.placements.is_empty() {
            continue;
        }
        for (t, n) in s.textures.iter().zip(from) {
            // The small one of a texture has the number of the next.
            let n = all.numbers[*n as usize].wrapping_add(k as u64);
            bytes[k] += t.data.len() as u64;
            if all.kept.lock().is_ok_and(|mut kept| kept.insert(n)) {
                keep(texture_file(all.dir, n), &t.to_mmtx())?;
            }
        }
        let number = |t: &Arc<TextureData>| {
            let at = s.textures.iter().position(|o| Arc::ptr_eq(o, t)).unwrap_or_default();
            let n = all.numbers[from[at] as usize].wrapping_add(k as u64);
            [crate::worldscene::SHARED.as_slice(), &n.to_le_bytes()].concat()
        };
        let data = s.written(number);
        bytes[k] += data.len() as u64;
        keep(file(all.dir, at, k), &data)?;
    }
    Ok(Some(Cell { at, lo, hi, bytes, triangles }))
}

/// Numbers of the file's textures as a cell has them.
#[derive(Default)]
struct Textures {
    made: HashMap<u32, u32>,
    all: Vec<Arc<TextureData>>,
    /// What number each has in the file.
    from: Vec<u32>,
}

impl Textures {
    fn take(&mut self, t: Option<u32>, of: &SceneOut, make: impl Fn(&Arc<TextureData>) -> Arc<TextureData>) -> Option<u32> {
        let t = t?;
        Some(*self.made.entry(t).or_insert_with(|| {
            self.all.push(make(&of.textures[t as usize]));
            self.from.push(t);
            self.from.len() as u32 - 1
        }))
    }
}

/// The scene of a cell, and which of the file's textures its own are.
type Made = (SceneOut, Vec<u32>);

fn near_scene(pieces: &[Piece], of: &SceneOut) -> Made {
    let mut out = SceneOut::default();
    let mut textures = Textures::default();
    let mut models: HashMap<u32, u32> = HashMap::new();
    // Everything of a part but its triangles.
    let mut frame = |p: &PartOut| PartOut {
        data: MeshData::default(),
        texture: textures.take(p.texture, of, Arc::clone),
        maps: p.maps.map(|t| textures.take(t, of, Arc::clone)),
        ..*p
    };
    for p in pieces {
        match p {
            Piece::Whole(n) => {
                let (m, rows) = &of.placements[*n];
                let k = *models.entry(*m).or_insert_with(|| {
                    out.models.push(of.models[*m as usize].iter().map(|p| PartOut { data: p.data.clone(), ..frame(p) }).collect());
                    out.models.len() as u32 - 1
                });
                out.placements.push((k, *rows));
            }
            Piece::Cut(n, part, indices) => {
                let (m, rows) = &of.placements[*n];
                let p = &of.models[*m as usize][*part];
                let mut data = MeshData::default();
                Stand::new(rows).bake(&p.data, indices, &mut data);
                out.models.push(vec![PartOut { data, ..frame(p) }]);
                out.placements.push((out.models.len() as u32 - 1, HERE));
            }
        }
    }
    out.textures = textures.all;
    (out, textures.from)
}

/// A model, its part, and the bits of how exact.
type Simplified = (u32, usize, u32);

/// What was simplified already: the same lamp stands in many cells.
#[derive(Default)]
struct Simple(Mutex<HashMap<Simplified, Arc<Vec<u32>>>>);

impl Simple {
    fn get(&self, key: Simplified, make: impl FnOnce() -> Vec<u32>) -> Arc<Vec<u32>> {
        let known = self.0.lock().ok().and_then(|s| s.get(&key).cloned());
        known.unwrap_or_else(|| {
            let made = Arc::new(make());
            if let Ok(mut s) = self.0.lock() {
                s.insert(key, made.clone());
            }
            made
        })
    }
}

/// Fewer triangles over the same vertices, none of them farther than about `off`
/// from where the surface of this size was, and without bits smaller than `bit`.
fn simplify(positions: &[[f32; 3]], indices: &[u32], size: f32, off: f32, bit: f32) -> Vec<u32> {
    if indices.len() <= 36 || size <= 0.0 {
        return indices.to_vec();
    }
    let made = std::panic::catch_unwind(|| {
        let mut out = vec![0u32; indices.len()];
        let n = meshopt_rs::simplify::simplify(&mut out, indices, positions, 12, (off / size).min(0.5));
        out.truncate(n);
        out
    });
    let made = made.ok().filter(|o| o.len() % 3 == 0).unwrap_or_else(|| indices.to_vec());
    without_bits(positions, made, bit)
}

/// Without what hangs together in itself and is smaller than `small`, such as
/// window sills, unless the whole is made of such things.
fn without_bits(positions: &[[f32; 3]], indices: Vec<u32>, small: f32) -> Vec<u32> {
    fn root(of: &mut [u32], mut i: u32) -> u32 {
        while of[i as usize] != i {
            of[i as usize] = of[of[i as usize] as usize];
            i = of[i as usize];
        }
        i
    }
    let mut first: HashMap<[u32; 3], u32> = HashMap::new();
    let mut of: Vec<u32> = (0..positions.len() as u32).collect();
    for i in &indices {
        of[*i as usize] = *first.entry(positions[*i as usize].map(f32::to_bits)).or_insert(*i);
    }
    for t in indices.chunks_exact(3) {
        let a = root(&mut of, t[0]);
        for i in [t[1], t[2]] {
            let b = root(&mut of, i);
            of[b as usize] = a;
        }
    }
    let mut bits: HashMap<u32, (Box3, f32)> = HashMap::new();
    for t in indices.chunks_exact(3) {
        let c = [t[0], t[1], t[2]].map(|i| positions[i as usize]);
        let [p, q, r] = c.map(Vec3::from);
        let (box3, area) = bits.entry(root(&mut of, t[0])).or_insert(((c[0], c[0]), 0.0));
        *box3 = around(c.into_iter().chain([box3.0, box3.1])).unwrap_or(*box3);
        *area += (q - p).cross(r - p).length();
    }
    let is_small = |(lo, hi): &Box3| (Vec3::from(*hi) - Vec3::from(*lo)).length() < small;
    let sum = |small_too: bool| bits.values().filter(|b| small_too || is_small(&b.0)).map(|b| b.1).sum::<f32>();
    if sum(false) > sum(true) * 0.6 {
        return indices;
    }
    indices.chunks_exact(3).filter(|t| !is_small(&bits[&root(&mut of, t[0])].0)).flatten().copied().collect()
}

/// The small sizes of a texture alone.
fn small(t: &Arc<TextureData>) -> Arc<TextureData> {
    let levels = t.level_ranges();
    let first = levels.iter().position(|(w, h, _)| *w.max(h) <= FAR_SIDE).unwrap_or(levels.len().saturating_sub(1));
    if first == 0 {
        return t.clone();
    }
    let (width, height, from) = levels[first].clone();
    Arc::new(TextureData { width, height, format: t.format, levels: (levels.len() - first) as u32, data: t.data[from.start..].to_vec() })
}

/// What can be one mesh: texture, colour, whether it has texture coordinates and
/// colours of its own, whether holes are cut into it, and its glow.
type Alike = (Option<u32>, [u8; 4], bool, bool, bool, [u32; 3]);

/// The cell as it looks from far away: one mesh for all that is alike, without
/// what is small, what lies on other surfaces, and glass.
fn far_scene(pieces: &[Piece], all: &Common, level: &Level) -> Made {
    let of = all.scene;
    let mut textures = Textures::default();
    let mut by: BTreeMap<Alike, PartOut> = BTreeMap::new();
    let mut add = |n: usize, k: usize, cut: Option<&[u32]>| {
        let (m, rows) = &of.placements[n];
        let p = &of.models[*m as usize][k];
        if matches!(p.surface, Surface::Decal | Surface::Glass) {
            return;
        }
        let (s, indices) = (Stand::new(rows), cut.unwrap_or(&p.data.indices));
        let corners = || indices.iter().map(|i| p.data.positions[*i as usize]);
        let (Some(here), Some(there)) = (around(corners()), around(corners().map(|c| s.at(c)))) else { return };
        let [here, there] = [here, there].map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).length());
        if !(level.small..1e9).contains(&there) {
            return;
        }
        // In the mesh's own frame, which may be in centimetres.
        let (off, bit) = (level.off * here / there, level.bit * here / there);
        let less = match cut {
            None => all.simple.get((*m, k, off.to_bits()), || simplify(&p.data.positions, indices, here, off, bit)),
            Some(_) => {
                let used: Vec<u32> = indices.iter().copied().collect::<BTreeSet<u32>>().into_iter().collect();
                let positions: Vec<[f32; 3]> = used.iter().map(|i| p.data.positions[*i as usize]).collect();
                let own: Vec<u32> = indices.iter().map(|i| used.partition_point(|u| u < i) as u32).collect();
                Arc::new(simplify(&positions, &own, here, off, bit).into_iter().map(|i| used[i as usize]).collect())
            }
        };
        if level.plain {
            let tone = p.texture.map_or([1.0; 3], |t| all.tones[t as usize]);
            let own = [0, 1, 2].map(|k| tone[k] * f32::from(p.color[k]) / 255.0);
            let white = PartOut { color: [255; 4], ..Default::default() };
            let to = &mut by.entry((None, [255; 4], true, false, false, [0; 3])).or_insert(white).data;
            let first = to.colors.len();
            s.bake(&MeshData { uvs: Vec::new(), ..p.data.clone() }, &less, to);
            to.colors.resize(to.positions.len(), [1.0; 3]);
            to.colors[first..].iter_mut().for_each(|c| (0..3).for_each(|k| c[k] *= own[k]));
            return;
        }
        let texture = textures.take(p.texture, of, small);
        let holes = p.surface == Surface::Cutout;
        let alike = (texture, p.color, p.data.uvs.is_empty(), p.data.colors.is_empty(), holes, p.glow.map(f32::to_bits));
        let to = by.entry(alike).or_insert_with(|| {
            // What glows in its own colours does so from afar.
            let glow = texture.filter(|_| p.maps[2] == p.texture);
            let glows = if p.maps[2].is_none() || glow.is_some() { p.glow } else { [0.0; 3] };
            PartOut { texture, surface: p.surface, color: p.color, maps: [None, None, glow], glow: glows, ..Default::default() }
        });
        s.bake(&p.data, &less, &mut to.data);
    };
    for p in pieces {
        match p {
            Piece::Whole(n) => (0..of.models[of.placements[*n].0 as usize].len()).for_each(|k| add(*n, k, None)),
            Piece::Cut(n, k, indices) => add(*n, *k, Some(indices)),
        }
    }
    let model: Vec<PartOut> = by.into_values().filter(|p| !p.data.indices.is_empty()).collect();
    let placements = if model.is_empty() { Vec::new() } else { vec![(0, HERE)] };
    (SceneOut { textures: textures.all, models: vec![model], placements, solids: Vec::new() }, textures.from)
}

/// `--import-world <project folder> <file.glb> [name] [--at x,y,z] [--scale n] [--turn degrees]`
pub fn command(args: &[String]) -> Result<Vec<String>, String> {
    let (mut scale, mut turn, mut at) = (1.0f32, 0.0f32, [0.0f64; 3]);
    let mut plain = Vec::new();
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        let mut number = || rest.next().and_then(|v| v.parse::<f32>().ok()).ok_or_else(|| format!("{a} needs a number"));
        match a.as_str() {
            "--scale" => scale = number()?,
            "--turn" => turn = number()?,
            "--at" => {
                let three: Vec<f64> = rest.next().map(|v| v.split(',').filter_map(|v| v.trim().parse().ok()).collect()).unwrap_or_default();
                at = three.try_into().map_err(|_| "--at needs three numbers: x,y,z")?;
            }
            _ => plain.push(a.as_str()),
        }
    }
    let (folder, path, name) = match plain[..] {
        [folder, path] => (folder, path, name_for(Path::new(path))),
        [folder, path, name] => (folder, path, name.to_owned()),
        _ => return Err("say the project's folder and the .glb or .gltf file".into()),
    };
    if !Path::new(folder).is_dir() {
        return Err(format!("{folder} is not a folder"));
    }
    let model = gltf_in::read(Path::new(path), &options(scale, turn))?;
    let own = Own::told(name, Path::new(path), &model.about);
    let w = write(&Path::new(folder).join(DIR), own, at, &model, &mut |_| ())?;
    let [near, far, low] = [0, 1, 2].map(|k| w.cells.iter().map(|c| c.bytes[k]).sum::<u64>() as f64 / 1e6);
    let [x, y, z] = w.about.size;
    let mut out = vec![
        format!("{}: {x:.0} x {y:.0} x {z:.0} m, {} triangles in {} cells", w.about.name, w.about.triangles, w.cells.len()),
        format!("{near:.1} MB as it is, {far:.1} MB to be seen from far away, {low:.1} MB for the horizon"),
        format!("by {}", w.about.credit()),
    ];
    out.extend(model.about.notes.iter().cloned());
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::gltf_in::About;
    use crate::worldscene::{load_with, WorldScene};

    /// A box from `lo` to `hi`, six sides with four corners each.
    fn block(lo: [f32; 3], hi: [f32; 3]) -> MeshData {
        let mut d = MeshData::default();
        for axis in 0..3 {
            for (end, out) in [(lo, -1.0), (hi, 1.0)] {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let first = d.positions.len() as u32;
                for (a, b) in [(lo[u], lo[v]), (hi[u], lo[v]), (hi[u], hi[v]), (lo[u], hi[v])] {
                    let (mut p, mut n) = ([0.0; 3], [0.0; 3]);
                    (p[axis], p[u], p[v], n[axis]) = (end[axis], a, b, out);
                    d.positions.push(p);
                    d.normals.push(n);
                    d.uvs.push([a, b]);
                }
                let t = if out > 0.0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
                d.indices.extend(t.map(|i| i + first));
            }
        }
        d
    }

    fn part(data: MeshData, texture: u32) -> PartOut {
        PartOut { data, texture: Some(texture), color: [255; 4], ..Default::default() }
    }

    fn stands(x: f32, y: f32) -> Rows {
        [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, 0.0]]
    }

    /// `n` by `n` red houses 50 m apart with a blue bench each, on one piece of
    /// green ground that begins at the origin.
    pub fn town(n: usize) -> Imported {
        let side = n as f32 * 50.0;
        let mut ground = MeshData::default();
        for (i, j) in (0..=n).flat_map(|i| (0..=n).map(move |j| (i as f32, j as f32))) {
            ground.positions.push([i * 50.0, j * 50.0, 0.0]);
            ground.normals.push([0.0, 0.0, 1.0]);
            ground.uvs.push([i, j]);
        }
        let w = n as u32 + 1;
        for (i, j) in (0..n as u32).flat_map(|i| (0..n as u32).map(move |j| (i, j))) {
            let a = i * w + j;
            ground.indices.extend([a, a + w, a + w + 1, a, a + w + 1, a + 1]);
        }
        let tone = |r: u8, g: u8, b: u8| Arc::new(TextureData::rgba8(256, 256, [r, g, b, 255].repeat(256 * 256)));
        let mut placements = vec![(0, HERE)];
        for k in 0..n * n {
            let (x, y) = ((k % n) as f32 * 50.0 + 25.0, (k / n) as f32 * 50.0 + 25.0);
            placements.extend([(1, stands(x, y)), (2, stands(x + 12.0, y))]);
        }
        let (house, bench) = (block([-6.0, -6.0, 0.0], [6.0, 6.0, 9.0]), block([-0.5, -0.2, 0.0], [0.5, 0.2, 0.5]));
        let scene = SceneOut {
            textures: vec![tone(60, 120, 50), tone(200, 60, 40), tone(40, 60, 200)],
            models: vec![vec![part(ground, 0)], vec![part(house, 1)], vec![part(bench, 2)]],
            placements,
            solids: Vec::new(),
        };
        Imported { scene, about: About { size: [side, side, 9.0], triangles: 26 * n * n, ..Default::default() } }
    }

    pub fn own(name: &str) -> Own {
        Own { name: name.into(), license: "CC0".into(), ..Default::default() }
    }

    #[test]
    fn a_world_is_cut_into_cells_and_nothing_is_lost() {
        let dir = tempfile::tempdir().unwrap();
        let (town, mut heard) = (town(6), 0);
        let w = write(dir.path(), own("town"), [100.0, 200.0, 5.0], &town, &mut |_| heard += 1).unwrap();
        assert_eq!((w.cells.len(), heard), (25, 25));
        let count = |s: &WorldScene| s.instances.iter().map(|i| i.data.indices.len() / 3).sum::<usize>();
        let mut triangles = 0;
        for c in &w.cells {
            let shared = |n| TextureData::from_mmtx(&std::fs::read(w.texture(n)).map_err(|e| e.to_string())?).map(Arc::new);
            let read = |level| load_with(&std::fs::read(w.file(c, level)).unwrap(), &shared).unwrap();
            let (near, far, low) = (read(0), read(1), read(2));
            assert_eq!(count(&near), c.triangles);
            triangles += c.triangles;
            // From far away: houses and ground, one mesh each, and no bench.
            assert!(far.instances.len() <= 2 && count(&far) < count(&near) && far.solids.is_empty());
            // On the horizon: one mesh in the colours the textures have.
            assert_eq!((low.instances.len(), low.textured, count(&low)), (1, 0, count(&far)));
            let colors = &low.instances[0].data.colors;
            assert!(colors.iter().all(|c| (c[0] > 0.7 && c[1] < 0.3) || (c[1] > 0.4 && c[0] < 0.3)), "{colors:?}");
            assert_eq!(near.bounds, Some((c.lo, c.hi)));
        }
        assert_eq!(triangles, town.about.triangles);
        // Three textures, and the two that are seen from far away: those have no small sizes here.
        assert_eq!(std::fs::read_dir(w.dir.join("textures")).unwrap().count(), 5);
    }

    #[test]
    fn what_is_mirrored_still_faces_out() {
        let mirrored: Rows = [[-2.0, 0.0, 0.0, 3.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let cube = block([0.0; 3], [1.0; 3]);
        let mut out = MeshData::default();
        Stand::new(&mirrored).bake(&cube, &cube.indices, &mut out);
        for t in out.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(out.positions[i as usize]));
            let n = Vec3::from(out.normals[t[0] as usize]);
            assert!((b - a).cross(c - a).normalized().dot(n) > 0.99);
        }
        assert_eq!(around(out.positions.iter().copied()), Some(([1.0, 0.0, 0.0], [3.0, 1.0, 1.0])));
    }

    #[test]
    fn a_world_is_kept_moved_replaced_and_deleted() {
        let project = tempfile::tempdir().unwrap();
        let worlds = project.path().join(DIR);
        let mut a = Atlas::load(project.path());
        a.add(write(&worlds, own("town"), [1.0, 2.0, 3.0], &town(3), &mut |_| ()).unwrap());
        a.add(write(&worlds, own("town"), [1.0, 2.0, 3.0], &town(2), &mut |_| ()).unwrap());
        a.place("town", [4.0, 5.0, 6.0]).unwrap();
        assert!(a.place("town", [f64::NAN, 0.0, 0.0]).is_err() && a.place("city", [0.0; 3]).is_err());
        let again = Atlas::load(project.path());
        assert_eq!((again.all.len(), &again.all), (1, &a.all));
        assert_eq!((again.all[0].at, again.all[0].about.credit()), ([4.0, 5.0, 6.0], "maker not named, CC0".into()));
        // Nothing is left of what was replaced.
        assert_eq!(std::fs::read_dir(&worlds).unwrap().count(), 1);
        std::fs::create_dir(worlds.join("broken")).unwrap();
        assert_eq!(Atlas::load(project.path()).broken.len(), 1);
        a.delete("town").unwrap();
        assert!(a.delete("town").is_err() && !worlds.join("town").exists());
        assert!(write(&worlds, own("../x"), [0.0; 3], &town(2), &mut |_| ()).is_err());
    }

    #[test]
    fn a_ball_gets_simpler_and_stays_where_it_is() {
        let mut d = MeshData::default();
        let (n, m) = (64u32, 32u32);
        for (j, i) in (0..=m).flat_map(|j| (0..n).map(move |i| (j, i))) {
            let (a, b) = (i as f32 / n as f32 * std::f32::consts::TAU, j as f32 / m as f32 * std::f32::consts::PI);
            d.positions.push([b.sin() * a.cos() * 5.0, b.sin() * a.sin() * 5.0, b.cos() * 5.0]);
            if j < m {
                let (k, l) = (j * n + i, j * n + (i + 1) % n);
                d.indices.extend([k, k + n, l, l, k + n, l + n]);
            }
        }
        let less = simplify(&d.positions, &d.indices, 10.0, 0.4, 3.0);
        assert!(less.len() * 4 < d.indices.len() && less.len() > 60, "{} of {}", less.len(), d.indices.len());
        for t in less.chunks_exact(3) {
            let middle = t.iter().fold(Vec3::from([0.0; 3]), |s, i| s + Vec3::from(d.positions[*i as usize])) * (1.0 / 3.0);
            assert!(middle.length() > 3.5, "a side lies {} m deep", 5.0 - middle.length());
        }
    }
}

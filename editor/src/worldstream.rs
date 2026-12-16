//! Keeps what is near the camera of a project's own world
//! ([`crate::ownworlds`]) in full, what is farther simplified, and all of it as
//! a horizon.
//!
//! One thread per world does all of the work: the window says where the camera
//! is, and takes a finished [`World`] when there is one. Geometry and textures
//! that several cells have are kept once, in memory and on the GPU.

use crate::collision::{Solid, ALL_STOP};
use crate::ownworlds::{threads, OwnWorld, LEVELS};
use crate::worldload::World;
use crate::worldscene::{load_with, WorldScene};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use vodka_view3d::scene::TextureData;
use vodka_view3d::{MeshData, MeshInstance, Surface, Vec3};

/// What the cells of each level may take together; the nearest go first.
const BUDGET: [u64; LEVELS] = [1_500_000_000, 500_000_000, 500_000_000];
/// How far each level reaches, in radii of the first.
const REACH: [f64; LEVELS] = [1.0, 3.5, f64::INFINITY];
/// A cell that is there in full stays so until it is this much farther away.
const KEEP: f64 = 1.25;
/// While cells arrive, the view gets them this often.
const EVERY: Duration = Duration::from_millis(700);
/// The camera asks again after this many metres.
const STEP: f64 = 8.0;
/// More triangles than this in a cell are not made into something to bump into.
const MAX_SOLID: usize = 600_000;
/// Ids of these meshes: the first bits here, the others from what is in them.
/// Between those of collision and of the props' models.
const FIRST_ID: u64 = 0x6000_0000_0000_0000;

/// Where the camera is in the world, and how far it wants everything in full.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

/// How much of the world there is now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// Cells in full, those that are there less than that, and all there are.
    pub near: usize,
    pub far: usize,
    pub all: usize,
    /// Cells still on their way.
    pub coming: usize,
    /// What cells are too many for the memory allowed.
    pub over: usize,
    /// The first cell that could not be read.
    pub error: Option<String>,
}

enum Step {
    World(Box<World>, State),
    State(State),
}

/// One world, followed by the camera.
pub struct Stream {
    pub name: String,
    ask: Sender<Eye>,
    from: Receiver<Step>,
    asked: Option<Eye>,
    pub state: State,
}

impl Stream {
    pub fn start(world: OwnWorld, ctx: &eframe::egui::Context) -> Stream {
        let (ask, asks) = std::sync::mpsc::channel();
        let (to, from) = std::sync::mpsc::channel();
        let state = State { all: world.cells.len(), coming: world.cells.len(), ..Default::default() };
        let (name, ctx) = (world.about.name.clone(), ctx.clone());
        std::thread::spawn(move || {
            Keeper::new(world).run(&asks, &mut |s| {
                let heard = to.send(s).is_ok();
                ctx.request_repaint();
                heard
            });
        });
        Stream { name, ask, from, asked: None, state }
    }

    /// Where the camera is now.
    pub fn look_from(&mut self, eye: Eye) {
        let moved = self.asked.is_none_or(|a| (a.x - eye.x).hypot(a.y - eye.y) > STEP || a.radius != eye.radius);
        if moved && [eye.x, eye.y, eye.radius].iter().all(|v| v.is_finite()) {
            self.asked = Some(eye);
            self.state.coming = self.state.coming.max(1);
            let _ = self.ask.send(eye);
        }
    }

    /// Whether more of it is on its way.
    pub fn busy(&self) -> bool {
        self.state.coming > 0
    }

    /// The newest world there is, if a new one came.
    pub fn poll(&mut self) -> Option<World> {
        let mut new = None;
        loop {
            match self.from.try_recv() {
                Ok(Step::World(w, s)) => (new, self.state) = (Some(*w), s),
                Ok(Step::State(s)) => self.state = s,
                Err(TryRecvError::Empty) => return new,
                Err(TryRecvError::Disconnected) => {
                    // The thread panicked; the message is on stderr.
                    if self.state.coming > 0 {
                        self.state.coming = 0;
                        self.state.error.get_or_insert_with(|| "loading stopped unexpectedly".into());
                    }
                    return new;
                }
            }
        }
    }
}

/// What several cells have is kept once.
#[derive(Default)]
struct Shared {
    /// By their number. Cells are read by several threads.
    textures: Mutex<HashMap<u64, Weak<TextureData>>>,
    meshes: HashMap<u64, Weak<MeshData>>,
}

fn hash(of: impl FnOnce(&mut DefaultHasher)) -> u64 {
    let mut h = DefaultHasher::new();
    of(&mut h);
    h.finish()
}

fn bits<const N: usize>(v: &[[f32; N]], h: &mut DefaultHasher) {
    v.len().hash(h);
    v.iter().flatten().for_each(|x| h.write_u32(x.to_bits()));
}

/// A number for a mesh by all that the GPU keeps of it. It says nothing of where
/// it was loaded from, so the same lamp of two cells is one.
fn mesh_number(i: &MeshInstance, texture: impl Fn(&Arc<TextureData>) -> u64) -> u64 {
    hash(|h| {
        let d = &*i.data;
        bits(&d.positions, h);
        bits(&d.normals, h);
        bits(&d.uvs, h);
        bits(&d.colors, h);
        d.indices.hash(h);
        let layers = d.layers.iter().flat_map(|l| {
            bits(&l.weights.iter().map(|w| w.map(f32::from)).collect::<Vec<_>>(), h);
            &l.textures
        });
        let glow = i.material.glow.as_ref().and_then(|g| g.texture.as_ref());
        let layers: Vec<u64> = layers.map(&texture).collect();
        layers.hash(h);
        [i.texture.as_ref(), i.material.bumps.as_ref(), i.material.worn.as_ref(), glow].map(|t| t.map(&texture)).hash(h);
    })
}

/// A cell as it was read, with a number for the mesh of each instance.
struct Read {
    scene: WorldScene,
    meshes: Vec<u64>,
}

fn textures_of(i: &MeshInstance) -> impl Iterator<Item = &Arc<TextureData>> {
    let m = &i.material;
    let layers = i.data.layers.iter().flat_map(|l| &l.textures);
    [i.texture.as_ref(), m.bumps.as_ref(), m.worn.as_ref(), m.glow.as_ref().and_then(|g| g.texture.as_ref())].into_iter().flatten().chain(layers)
}

impl Shared {
    fn texture(&self, world: &OwnWorld, n: u64) -> Result<Arc<TextureData>, String> {
        let broken = || "a thread stopped unexpectedly".to_string();
        if let Some(t) = self.textures.lock().map_err(|_| broken())?.get(&n).and_then(Weak::upgrade) {
            return Ok(t);
        }
        let path = world.texture(n);
        let t = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| TextureData::from_mmtx(&b));
        let t = Arc::new(t.map_err(|e| format!("{}: {e}", path.display()))?);
        // Another thread may have been faster: there is to be one.
        let mut all = self.textures.lock().map_err(|_| broken())?;
        if let Some(t) = all.get(&n).and_then(Weak::upgrade) {
            return Ok(t);
        }
        all.insert(n, Arc::downgrade(&t));
        Ok(t)
    }

    /// Reads one file of a cell.
    fn read(&self, world: &OwnWorld, cell: usize, level: usize) -> Result<Read, String> {
        let path = world.file(&world.cells[cell], level);
        let wrong = |e: String| format!("{}: {e}", path.display());
        let bytes = std::fs::read(&path).map_err(|e| wrong(e.to_string()))?;
        let numbers: Mutex<HashMap<usize, u64>> = Mutex::default();
        let shared = |n: u64| {
            let t = self.texture(world, n)?;
            numbers.lock().map_err(|_| "a thread stopped unexpectedly")?.insert(Arc::as_ptr(&t) as usize, n);
            Ok(t)
        };
        let mut scene = load_with(&bytes, &shared).map_err(wrong)?;
        let numbers = numbers.into_inner().unwrap_or_default();
        let number = |t: &Arc<TextureData>| numbers.get(&(Arc::as_ptr(t) as usize)).copied().unwrap_or(0);
        let mut known: HashMap<u64, u64> = HashMap::new();
        let meshes = scene.instances.iter().map(|i| *known.entry(i.id).or_insert_with(|| mesh_number(i, number))).collect();
        if level == 0 {
            scene.solids = solid(&scene).into_iter().collect();
        }
        Ok(Read { scene, meshes })
    }

    /// Gives a cell the meshes other cells brought already.
    fn take(&mut self, r: Read) -> WorldScene {
        let mut scene = r.scene;
        for (i, n) in scene.instances.iter_mut().zip(r.meshes) {
            i.id = FIRST_ID | n >> 4;
            match self.meshes.get(&n).and_then(Weak::upgrade) {
                Some(d) => i.data = d,
                None => {
                    self.meshes.insert(n, Arc::downgrade(&i.data));
                }
            }
        }
        scene
    }

    /// Forgets what no cell has any more.
    fn clean(&mut self) {
        if let Ok(mut t) = self.textures.lock() {
            t.retain(|_, t| t.strong_count() > 0);
        }
        self.meshes.retain(|_, m| m.strong_count() > 0);
    }
}

/// What people, vehicles and bullets bump into in a cell: all that is seen of
/// it but what lies on other surfaces.
fn solid(scene: &WorldScene) -> Option<Solid> {
    let of = || scene.instances.iter().filter(|i| i.surface != Surface::Decal);
    if of().map(|i| i.data.indices.len() / 3).sum::<usize>() > MAX_SOLID {
        return None;
    }
    let mut s = Solid { flags: ALL_STOP, material: 0, thing: false, verts: Vec::new(), indices: Vec::new() };
    for i in of() {
        let first = s.verts.len() as u32;
        let [x, y, z] = i.axes();
        let at = Vec3::from([0, 1, 2].map(|k| i.offset[k] + scene.center[k]));
        s.verts.extend(i.data.positions.iter().map(|p| (x * p[0] + y * p[1] + z * p[2] + at).to_array()));
        let mirrored = x.cross(y).dot(z) < 0.0;
        s.indices.extend(i.data.indices.chunks_exact(3).flat_map(|t| if mirrored { [t[0], t[2], t[1]] } else { [t[0], t[1], t[2]] }).map(|i| i + first));
    }
    (!s.indices.is_empty()).then_some(s)
}

/// Which cells are to be there at a level, the nearest first, and how many that
/// are near enough go over the budget.
fn wanted(world: &OwnWorld, eye: Eye, level: usize, have: &HashMap<usize, WorldScene>, budget: u64) -> (Vec<usize>, usize) {
    let (x, y) = (eye.x - world.at[0], eye.y - world.at[1]);
    let reach = eye.radius * REACH[level];
    let mut near: Vec<(f64, usize)> = world.cells.iter().enumerate().filter(|(_, c)| c.bytes[level] > 0).map(|(k, c)| (c.away(x, y), k)).collect();
    near.retain(|(d, k)| *d <= reach || have.contains_key(k) && *d <= reach * KEEP);
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut sum = 0;
    // One cell is shown however large it is.
    let fit = near.iter().take_while(|(_, k)| {
        sum += world.cells[*k].bytes[level];
        sum <= budget || sum == world.cells[*k].bytes[level]
    });
    let fit: Vec<usize> = fit.map(|n| n.1).collect();
    let over = near.len() - fit.len();
    (fit, over)
}

/// The thread's own side of it.
struct Keeper {
    world: OwnWorld,
    shared: Shared,
    /// The cells that are there at each level.
    have: [HashMap<usize, WorldScene>; LEVELS],
    /// Cells, and at which level, that cannot be read: not tried again.
    bad: HashSet<(usize, usize)>,
    error: Option<String>,
}

impl Keeper {
    fn new(world: OwnWorld) -> Keeper {
        Keeper { world, shared: Shared::default(), have: Default::default(), bad: HashSet::new(), error: None }
    }

    /// Until nobody asks or listens any more.
    fn run(&mut self, asks: &Receiver<Eye>, say: &mut dyn FnMut(Step) -> bool) {
        let Ok(mut eye) = asks.recv() else { return };
        loop {
            let mut sent = Instant::now();
            let mut changed = false;
            loop {
                // Where the camera is by now.
                eye = asks.try_iter().last().unwrap_or(eye);
                let (missing, over, gone) = self.sort_out(eye);
                changed |= gone;
                let state = |k: &Keeper, coming| State {
                    near: k.have[0].len(),
                    far: k.shown().filter(|(level, _)| *level > 0).count(),
                    all: k.world.cells.len(),
                    coming,
                    over,
                    error: k.error.clone(),
                };
                let done = missing.is_empty();
                if changed && (done || sent.elapsed() >= EVERY) {
                    let world = self.compose();
                    if !say(Step::World(Box::new(world), state(self, missing.len()))) {
                        return;
                    }
                    sent = Instant::now();
                } else if !say(Step::State(state(self, missing.len()))) {
                    return;
                }
                if done {
                    break;
                }
                self.load(&missing[..missing.len().min(threads() * 2)]);
                changed = true;
            }
            self.shared.clean();
            match asks.recv() {
                Ok(e) => eye = e,
                Err(_) => return,
            }
        }
    }

    /// Lets go of what is not wanted any more. Returns the files to be read, the
    /// most wanted first, how many cells in full go over the budget, and whether
    /// any went.
    fn sort_out(&mut self, eye: Eye) -> (Vec<(usize, usize)>, usize, bool) {
        let (mut missing, mut over, mut gone): ([Vec<(usize, usize)>; LEVELS], _, _) = (Default::default(), 0, false);
        for level in 0..LEVELS {
            let (cells, too_many) = wanted(&self.world, eye, level, &self.have[level], BUDGET[level]);
            let (had, keep) = (self.have[level].len(), cells.iter().copied().collect::<HashSet<usize>>());
            self.have[level].retain(|k, _| keep.contains(k));
            gone |= self.have[level].len() != had;
            if level == 0 {
                over = too_many;
            }
            let new = cells.into_iter().filter(|k| !self.have[level].contains_key(k)).map(|k| (k, level));
            missing[level] = new.filter(|f| !self.bad.contains(f)).collect();
        }
        // The ground under one's feet, then the horizon: it is small and soon
        // there, and shows where one is.
        let [mut near, far, low] = missing;
        let rest = near.split_off(near.len().min(threads()));
        (near.into_iter().chain(low).chain(rest).chain(far).collect(), over, gone)
    }

    /// Every cell at the best level it is there, and which that is.
    fn shown(&self) -> impl Iterator<Item = (usize, &WorldScene)> {
        let better = |level: usize, k: &usize| self.have[..level].iter().any(|h| h.contains_key(k));
        (0..LEVELS).flat_map(move |level| self.have[level].iter().filter(move |(k, _)| !better(level, k)).map(move |(_, c)| (level, c)))
    }

    fn load(&mut self, files: &[(usize, usize)]) {
        let next = AtomicUsize::new(0);
        let (world, next, shared) = (&self.world, &next, &self.shared);
        let done: Vec<((usize, usize), Result<Read, String>)> = std::thread::scope(|s| {
            let work = || {
                let mut own = Vec::new();
                while let Some(f) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    own.push((*f, shared.read(world, f.0, f.1)));
                }
                own
            };
            let all: Vec<_> = (0..threads().min(files.len())).map(|_| s.spawn(work)).collect();
            all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
        });
        for (f, r) in done {
            match r {
                Ok(r) => {
                    let scene = self.shared.take(r);
                    self.have[f.1].insert(f.0, scene);
                }
                Err(e) => {
                    self.bad.insert(f);
                    self.error.get_or_insert(e);
                }
            }
        }
        // A thread that panicked brought nothing: not again.
        let lost: Vec<_> = files.iter().filter(|f| !self.have[f.1].contains_key(&f.0)).copied().collect();
        if !lost.is_empty() {
            self.bad.extend(lost);
            self.error.get_or_insert_with(|| "a part of the world cannot be read".into());
        }
    }

    /// One scene of all that is there, around the origin of the world's file.
    fn compose(&self) -> World {
        let at = self.world.at;
        let center = at.map(|v| v as f32);
        let mut scene =
            WorldScene { instances: Vec::new(), center, bounds: None, textured: 0, textures: 0, interiors: Vec::new(), solids: Vec::new(), pieces: Vec::new() };
        let mut seen = HashSet::new();
        for (_, c) in self.shown() {
            scene.instances.extend(c.instances.iter().map(|i| MeshInstance { offset: [0, 1, 2].map(|k| i.offset[k] + c.center[k]), ..i.clone() }));
            if let Some((lo, hi)) = c.bounds {
                let (lo, hi) = ([0, 1, 2].map(|k| lo[k] + center[k]), [0, 1, 2].map(|k| hi[k] + center[k]));
                let (l, h) = scene.bounds.unwrap_or((lo, hi));
                scene.bounds = Some(([0, 1, 2].map(|k| l[k].min(lo[k])), [0, 1, 2].map(|k| h[k].max(hi[k]))));
            }
            scene.solids.extend(c.solids.iter().map(|s| {
                let mut s = s.clone();
                s.verts.iter_mut().for_each(|v| *v = [0, 1, 2].map(|k| v[k] + center[k]));
                s
            }));
        }
        scene.textured = scene.instances.iter().filter(|i| i.texture.is_some()).count();
        scene.textures = scene.instances.iter().flat_map(textures_of).filter(|t| seen.insert(Arc::as_ptr(t) as usize)).count();
        World::new(scene, self.world.about.name.clone(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ownworlds::tests::{own, town};
    use crate::ownworlds::write;

    /// A town of 20 by 20 houses, a kilometre wide, at 1000, 2000, 30.
    fn kilometre(dir: &std::path::Path) -> OwnWorld {
        write(dir, own("town"), [1000.0, 2000.0, 30.0], &town(20), &mut |_| ()).unwrap()
    }

    fn eye(x: f64, y: f64) -> Eye {
        Eye { x, y, radius: 150.0 }
    }

    #[test]
    fn what_is_near_is_wanted_and_stays_a_little_longer() {
        let dir = tempfile::tempdir().unwrap();
        let w = kilometre(dir.path());
        let none = HashMap::new();
        let (near, over) = wanted(&w, eye(1500.0, 2500.0), 0, &none, BUDGET[0]);
        assert!(near.len() > 15 && near.len() < 45 && over == 0, "{}", near.len());
        assert_eq!(w.cells[near[0]].away(500.0, 500.0), 0.0);
        // A step aside: nothing new is let go at once.
        let mut k = Keeper::new(w.clone());
        k.load(&near.iter().map(|k| (*k, 0)).collect::<Vec<_>>());
        let have = &k.have[0];
        let (then, _) = wanted(&w, eye(1520.0, 2500.0), 0, have, BUDGET[0]);
        assert!(have.len() == near.len() && have.keys().all(|k| then.contains(k)));
        // Far away nothing is, and the budget leaves the nearest.
        assert!(wanted(&w, eye(5000.0, 2500.0), 0, have, BUDGET[0]).0.is_empty());
        let (few, over) = wanted(&w, eye(1500.0, 2500.0), 0, &none, 1);
        assert_eq!((few.len(), few[0], over), (1, near[0], near.len() - 1));
    }

    #[test]
    fn what_cells_share_is_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let w = kilometre(dir.path());
        let mut k = Keeper::new(w);
        let all: Vec<(usize, usize)> = (0..40).map(|i| (i, 0)).collect();
        k.load(&all);
        let textures: HashSet<usize> = k.have[0].values().flat_map(|s| &s.instances).flat_map(textures_of).map(|t| Arc::as_ptr(t) as usize).collect();
        assert_eq!(textures.len(), 3);
        // Houses are one mesh, and so are the benches; the ground differs in each cell.
        let ids: HashSet<u64> = k.have[0].values().flat_map(|s| &s.instances).map(|i| i.id).collect();
        assert!(ids.len() <= 40 + 2 && ids.len() > 30, "{}", ids.len());
        k.have[0].clear();
        k.shared.clean();
        assert!(k.shared.textures.lock().unwrap().is_empty() && k.shared.meshes.is_empty());
    }

    #[test]
    fn the_world_follows_the_camera() {
        let dir = tempfile::tempdir().unwrap();
        let w = kilometre(dir.path());
        std::fs::write(w.file(&w.cells[0], 2), b"no scene").unwrap();
        let cells = w.cells.len();
        let mut s = Stream::start(w, &Default::default());
        let wait = |s: &mut Stream, e: Eye| {
            s.look_from(e);
            let (mut last, t) = (None, Instant::now());
            while s.busy() {
                last = s.poll().or(last);
                assert!(t.elapsed() < Duration::from_secs(60), "{:?}", s.state);
                std::thread::sleep(Duration::from_millis(5));
            }
            last.expect("nothing new came")
        };
        let here = wait(&mut s, eye(1100.0, 2100.0));
        assert!(s.state.near > 8 && s.state.near < 40 && s.state.near + s.state.far == cells, "{:?}", s.state);
        assert!(s.state.error.as_ref().is_some_and(|e| e.contains("0_0.low.mmscene")), "{:?}", s.state.error);
        // It stands where it was put, and one stands on it only where it is whole.
        let (lo, hi) = here.scene.bounds.unwrap();
        assert!((lo[0] - 1000.0).abs() < 0.1 && (hi[0] - 2000.0).abs() < 0.1 && lo[2] == 30.0 && hi[2] == 39.0, "{lo:?} {hi:?}");
        let place = [1100.0, 2100.0, 31.0];
        let down = |x: f32, y: f32| vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(x, y, 50.0), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
        assert!(here.collision.cast(&down(0.0, 0.0), place).is_some_and(|m| m.0.z.abs() < 1e-3));
        assert!(here.collision.cast(&down(25.0, 25.0), place).is_some_and(|m| (m.0.z - 9.0).abs() < 1e-3));
        assert!(here.collision.cast(&down(800.0, 800.0), place).is_none());

        let there = wait(&mut s, eye(1900.0, 2900.0));
        assert!(there.collision.cast(&down(800.0, 800.0), place).is_some() && there.collision.cast(&down(0.0, 0.0), place).is_none());
        // Standing still costs nothing.
        s.look_from(eye(1902.0, 2900.0));
        assert!(!s.busy() && s.poll().is_none());
    }
}

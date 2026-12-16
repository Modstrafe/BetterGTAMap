//! The game's own models of the props, for the 3D view and for their true sizes.
//!
//! Asked for by name and loaded in the background, a few at a time, the first
//! time through the archive reader ([`gamedetect::ensure_models`]). Until a
//! model is there, and when it cannot be had, the editor goes by the library's
//! approximate size and draws a box. What a project brought in itself
//! ([`crate::ownmodels`]) goes before the game's and needs no game.

use crate::collision::OfModel;
use crate::gamedetect;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use vodka_view3d::{MeshInstance, Vec3};

/// A folder of `<name>.mmscene` files to take models from instead of the game.
pub const MODELS_ENV: &str = "VODKA_PROP_MODELS";

/// How many names one run of the reader gets.
const BATCH: usize = 48;
const KEEP: usize = 64;
/// A vehicle is some ten megabytes.
const KEEP_VEHICLES: usize = 8;
/// Ids of these meshes lie below those of the world (`worldload`) and above
/// those of map tiles and collision.
const FIRST_ID: u64 = 0xE800_0000_0000_0000;
/// The view keeps meshes by their id: never the same one for two models.
static NEXT_ID: AtomicU64 = AtomicU64::new(FIRST_ID);

/// How big a prop is and where that is from its origin, in its own frame: x
/// right, y to the front, z up, metres. The origin is what a place's file positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub size: [f32; 3],
    /// The middle of it.
    pub middle: [f32; 3],
}

impl Shape {
    /// Of a thing nobody measured: standing in the middle of its origin.
    pub fn standing(size: [f32; 3]) -> Shape {
        Shape { size, middle: [0.0, 0.0, size[2] * 0.5] }
    }

    /// From the origin to the middle for a prop turned by `heading`.
    pub fn shift(&self, heading: f32) -> [f32; 3] {
        Vec3::from(self.middle).rotated_z(heading).to_array()
    }

    /// How much higher than what it stands on its origin must be: for a model
    /// with the origin in its middle. What else reaches under its origin, a
    /// tree or a lamp post, is meant to stand in the ground.
    pub fn lift(&self) -> f32 {
        if self.middle[2].abs() < self.size[2] * 0.1 {
            self.size[2] * 0.5 - self.middle[2]
        } else {
            0.0
        }
    }
}

/// One model as the game has it.
pub struct PropModel {
    /// Standing at the origin.
    parts: Vec<MeshInstance>,
    /// Which of them say what part of a vehicle they are.
    pub pieces: Vec<(usize, u8)>,
    /// What one bumps into; many small things have none.
    pub collision: Option<OfModel>,
    /// Brought in by the project: it comes with its own colours and materials.
    pub own: bool,
}

impl PropModel {
    /// One put together here, without collision: for tests.
    #[cfg(test)]
    pub fn made(parts: Vec<MeshInstance>, pieces: Vec<(usize, u8)>) -> PropModel {
        PropModel { parts, pieces, collision: None, own: false }
    }

    /// The model with its origin at the scene point `at`, turned by `heading`.
    pub fn placed(&self, at: [f32; 3], heading: f32) -> impl Iterator<Item = MeshInstance> + '_ {
        self.parts.iter().map(move |p| MeshInstance {
            offset: (Vec3::from(p.offset).rotated_z(heading) + Vec3::from(at)).to_array(),
            basis: Some(p.axes().map(|a| a.rotated_z(heading).to_array())),
            ..p.clone()
        })
    }
}

#[derive(Clone)]
enum Found {
    /// The shape stays known when the model itself was let go.
    Model(Shape, Option<Arc<PropModel>>),
    /// The archive has nothing by this name.
    Nothing,
}

enum Source {
    Nowhere,
    Game,
    /// Whole vehicles of the game, wheels and all.
    Vehicles,
    Folder(PathBuf),
}

/// What was found, and why the rest was not looked for.
type Batch = (Vec<(String, Found)>, Option<String>);

pub struct PropModels {
    from: Source,
    /// The project's own models: their folder and names.
    own: (PathBuf, BTreeSet<String>),
    /// How many models stay in memory when they are not in view.
    keep: usize,
    /// By name in small letters, as the game looks them up.
    found: HashMap<String, Found>,
    asked: BTreeSet<String>,
    job: Option<(Vec<String>, Receiver<Batch>)>,
    error: Option<String>,
}

impl Default for PropModels {
    fn default() -> Self {
        PropModels { from: Source::Nowhere, own: Default::default(), keep: KEEP, found: HashMap::new(), asked: BTreeSet::new(), job: None, error: None }
    }
}

impl PropModels {
    /// Vehicles, from `folder` or else from the installed game.
    pub fn vehicles(folder: Option<PathBuf>) -> PropModels {
        PropModels { from: folder.map_or(Source::Vehicles, Source::Folder), keep: KEEP_VEHICLES, ..Default::default() }
    }

    /// From the folder [`MODELS_ENV`] names, else from the installed game when
    /// `game` allows it.
    pub fn new(game: bool) -> PropModels {
        let from = match std::env::var_os(MODELS_ENV) {
            Some(d) => Source::Folder(d.into()),
            None if game => Source::Game,
            None => Source::Nowhere,
        };
        PropModels { from, ..Default::default() }
    }

    /// The project's own models from now on. What was known by these names, or
    /// by those of the project before, is looked for again.
    pub fn set_own(&mut self, shelf: &crate::ownmodels::Shelf) {
        let names: BTreeSet<String> = shelf.all.iter().map(|o| o.name.clone()).collect();
        let old = std::mem::replace(&mut self.own, (shelf.dir().unwrap_or(Path::new("")).to_owned(), names));
        self.found.retain(|n, _| !old.1.contains(n) && !self.own.1.contains(n));
        // One on its way may be of the old folder.
        if let Some((names, _)) = self.job.take() {
            self.asked.extend(names);
        }
    }

    /// Why no more models come.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn busy(&self) -> bool {
        self.job.is_some() || !self.asked.is_empty()
    }

    /// The model, when it is in memory.
    pub fn get(&self, name: &str) -> Option<&Arc<PropModel>> {
        match self.found.get(&name.to_ascii_lowercase())? {
            Found::Model(_, m) => m.as_ref(),
            Found::Nothing => None,
        }
    }

    pub fn shape(&self, name: &str) -> Option<Shape> {
        match self.found.get(&name.to_ascii_lowercase())? {
            Found::Model(s, _) => Some(*s),
            Found::Nothing => None,
        }
    }

    /// Whether the game's archive was looked into and has no such model.
    pub fn unknown(&self, name: &str) -> bool {
        matches!(self.found.get(&name.to_ascii_lowercase()), Some(Found::Nothing))
    }

    /// Ask for the size of a model.
    pub fn want_shape(&mut self, name: &str) {
        let name = name.to_ascii_lowercase();
        if !self.found.contains_key(&name) {
            self.ask(name);
        }
    }

    fn ask(&mut self, name: String) {
        let off = (matches!(self.from, Source::Nowhere) || self.error.is_some()) && !self.own.1.contains(&name);
        let coming = self.job.as_ref().is_some_and(|j| j.0.contains(&name));
        if !off && !coming && crate::library::model_name_is_valid(&name) {
            self.asked.insert(name);
        }
    }

    /// Once per frame, with the names of what the view shows: takes what
    /// arrived, lets go of what is not needed and starts the next load.
    pub fn update<'a>(&mut self, shown: impl Iterator<Item = &'a str>, ctx: &eframe::egui::Context) {
        let shown: BTreeSet<String> = shown.map(|n| n.to_ascii_lowercase()).collect();
        self.take();
        for n in &shown {
            if !matches!(self.found.get(n), Some(Found::Nothing | Found::Model(_, Some(_)))) {
                self.ask(n.clone());
            }
        }
        let held = self.found.values().filter(|f| matches!(f, Found::Model(_, Some(_)))).count();
        if held > self.keep.max(shown.len()) {
            for (n, f) in &mut self.found {
                if let (Found::Model(_, m), false) = (f, shown.contains(n)) {
                    *m = None;
                }
            }
        }
        if self.job.is_none() && !self.asked.is_empty() {
            // What the view shows goes first.
            let mut names: Vec<String> = self.asked.iter().filter(|n| shown.contains(*n)).take(BATCH).cloned().collect();
            let rest = BATCH - names.len();
            names.extend(self.asked.iter().filter(|n| !shown.contains(*n)).take(rest).cloned());
            self.asked.retain(|n| !names.contains(n));
            self.start(names, ctx);
        }
    }

    fn start(&mut self, names: Vec<String>, ctx: &eframe::egui::Context) {
        let (folder, vehicles) = match &self.from {
            Source::Nowhere => (None, false),
            Source::Game => (None, false),
            Source::Vehicles => (None, true),
            Source::Folder(d) => (Some(d.clone()), false),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let cache = folder.is_none();
        let (ours, list): (Vec<String>, Vec<String>) = names.iter().cloned().partition(|n| self.own.1.contains(n));
        let home = self.own.0.clone();
        std::thread::spawn(move || {
            let mut found: Vec<(String, Found)> = ours.into_iter().map(|n| (read(&home, &n, false, true), n)).map(|(f, n)| (n, f)).collect();
            let dir = match folder {
                Some(d) => Ok(d),
                // Nobody waits for the game when nothing is asked of it.
                None if list.is_empty() => Ok(PathBuf::new()),
                None if vehicles => gamedetect::ensure_vehicle_models(&list),
                None => gamedetect::ensure_models(&list),
            };
            let error = match dir {
                Ok(d) => {
                    found.extend(list.into_iter().map(|n| (read(&d, &n, cache, false), n)).map(|(f, n)| (n, f)));
                    None
                }
                Err(e) => Some(e),
            };
            let _ = tx.send((found, error));
            ctx.request_repaint();
        });
        self.job = Some((names, rx));
    }

    fn take(&mut self) {
        let Some((_, rx)) = &self.job else { return };
        let batch = match rx.try_recv() {
            Ok(b) => b,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => (Vec::new(), Some("loading the models stopped unexpectedly".into())),
        };
        self.job = None;
        let (found, error) = batch;
        for (name, mut f) in found {
            if let Found::Model(_, Some(m)) = &mut f {
                // What is there many times stays one mesh.
                let mut ids = HashMap::new();
                for p in Arc::get_mut(m).into_iter().flat_map(|m| &mut m.parts) {
                    p.id = *ids.entry(p.id).or_insert_with(|| NEXT_ID.fetch_add(1, Ordering::Relaxed));
                }
            }
            self.found.insert(name, f);
        }
        if error.is_some() {
            self.asked.retain(|n| self.own.1.contains(n));
            self.error = error;
        }
    }
}

/// One model out of a folder. A file of our own cache that cannot be read is
/// removed, so that it is written anew the next time.
fn read(dir: &Path, name: &str, cache: bool, own: bool) -> Found {
    let path = dir.join(format!("{name}.mmscene"));
    let scene = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| crate::worldscene::load_mmscene(&b)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            if cache {
                let _ = std::fs::remove_file(&path);
            }
            return Found::Nothing;
        }
    };
    let Some((lo, hi)) = scene.bounds.filter(|_| !scene.instances.is_empty()) else { return Found::Nothing };
    let (center, pieces, collision) = (Vec3::from(scene.center), scene.pieces, OfModel::new(scene.solids));
    let parts = scene.instances.into_iter().map(|i| MeshInstance { offset: (Vec3::from(i.offset) + center).to_array(), ..i }).collect();
    let k = [0, 1, 2];
    let shape = Shape { size: k.map(|k| hi[k] - lo[k]), middle: k.map(|k| (lo[k] + hi[k]) * 0.5) };
    Found::Model(shape, Some(Arc::new(PropModel { parts, pieces, collision, own })))
}

/// Four corners of a flat piece, seen from where they go round to the left.
pub type Plate = [[f32; 3]; 4];

/// The sides of a box.
pub fn sides(lo: [f32; 3], hi: [f32; 3]) -> Vec<Plate> {
    let mut out = Vec::new();
    for axis in 0..3 {
        for side in [0, 1] {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut plate = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(i, j)| {
                let mut p = [0.0f32; 3];
                p[axis] = [lo, hi][side][axis];
                p[a] = [lo, hi][i][a];
                p[b] = [lo, hi][j][b];
                p
            });
            if side == 0 {
                plate.reverse();
            }
            out.push(plate);
        }
    }
    out
}

/// A `.mmscene` with one box, for tests and the check of the interface; a part
/// of a vehicle if `piece` says which.
pub fn box_scene(lo: [f32; 3], hi: [f32; 3], rgba: [u8; 4], piece: Option<u8>) -> Vec<u8> {
    plate_scene(&sides(lo, hi), rgba, piece)
}

/// The same with one model made of flat pieces.
pub fn plate_scene(plates: &[Plate], rgba: [u8; 4], piece: Option<u8>) -> Vec<u8> {
    scene_of(&[(plates.to_vec(), rgba, piece)])
}

/// A vehicle of boxes, each with its colour and what piece of it it is.
pub fn boxes_scene(boxes: &[([f32; 3], [f32; 3], [u8; 4], u8)]) -> Vec<u8> {
    scene_of(&boxes.iter().map(|(lo, hi, rgba, piece)| (sides(*lo, *hi), *rgba, Some(*piece))).collect::<Vec<_>>())
}

fn scene_of(parts: &[(Vec<Plate>, [u8; 4], Option<u8>)]) -> Vec<u8> {
    let mut out = b"MMSCENE2".to_vec();
    let mut u = |v: u32| out.extend(v.to_le_bytes());
    u(0); // textures
    u(1); // models
    u(1); // its name, 8 bytes
    u(0);
    u(parts.len() as u32);
    for (plates, rgba, piece) in parts {
        u(plates.len() as u32 * 4);
        for c in plates {
            let [p, q, r] = [c[0], c[1], c[2]].map(Vec3::from);
            let n = (q - p).cross(r - p);
            let normal = (n * (1.0 / n.length())).to_array();
            for p in c {
                for v in p.iter().chain(&normal).chain(&[0.0, 0.0]) {
                    u(v.to_bits());
                }
            }
        }
        u(plates.len() as u32 * 6);
        for n in 0..plates.len() as u32 {
            for k in [0, 1, 2, 0, 2, 3] {
                u(n * 4 + k);
            }
        }
        u(u32::MAX); // no texture
        u(piece.map_or(0, |p| (p as u32 + 1) << 8)); // solid
        u(u32::from_le_bytes(*rgba));
    }
    u(1); // placements
    u(0);
    for v in [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        u(v.to_bits());
    }
    out
}

/// What [`plate_scene`] goes on with when people are stopped by these.
pub fn plate_solids(plates: &[Plate]) -> Vec<u8> {
    let mut out = b"MMINSIDE\0\0\0\0MMSOLIDS".to_vec();
    let mut u = |v: u32| out.extend(v.to_le_bytes());
    [1, 0x3e, 1, plates.len() as u32 * 4].into_iter().for_each(&mut u);
    plates.iter().flatten().flatten().for_each(|v| u(v.to_bits()));
    u(plates.len() as u32 * 6);
    (0..plates.len() as u32).flat_map(|n| [0, 1, 2, 0, 2, 3].map(|k| n * 4 + k)).for_each(&mut u);
    out
}

/// The same for the top of a box.
pub fn box_top(lo: [f32; 3], hi: [f32; 3]) -> Vec<u8> {
    plate_solids(&sides(lo, hi)[5..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_brings_its_collision_and_a_thing_with_its_origin_in_the_middle_is_lifted() {
        let dir = tempfile::tempdir().unwrap();
        let (lo, hi) = ([-0.5, -0.8, 0.0], [0.5, 0.2, 0.6]);
        std::fs::write(dir.path().join("sofa.mmscene"), [box_scene(lo, hi, [255; 4], None), box_top(lo, hi)].concat()).unwrap();
        std::fs::write(dir.path().join("ball.mmscene"), box_scene([-0.2; 3], [0.2; 3], [255; 4], None)).unwrap();
        let mut m = from(dir.path());
        settle(&mut m, &["sofa", "ball"]);
        let sofa = m.get("sofa").unwrap();
        let ray = vodka_view3d::Ray { origin: Vec3::new(1.0, 1.7, 9.0), dir: Vec3::new(0.0, 0.0, -1.0) };
        let met = sofa.collision.as_ref().unwrap().cast(&ray, [1.0, 2.0, 1.0], 0.0).unwrap();
        assert!((met.0.z - 1.6).abs() < 1e-4);
        assert!(m.get("ball").unwrap().collision.is_none());
        assert_eq!((m.shape("sofa").unwrap().lift(), m.shape("ball").unwrap().lift()), (0.0, 0.2));
        // A post with its foot in the ground stays so.
        assert_eq!(Shape { size: [0.2, 0.2, 5.0], middle: [0.0, 0.0, 2.0] }.lift(), 0.0);
    }

    fn from(dir: &Path) -> PropModels {
        PropModels { from: Source::Folder(dir.to_owned()), ..Default::default() }
    }

    fn settle(m: &mut PropModels, shown: &[&str]) {
        let ctx = eframe::egui::Context::default();
        for _ in 0..500 {
            m.update(shown.iter().copied(), &ctx);
            if !m.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("never finished");
    }

    #[test]
    fn a_model_stands_on_its_origin_and_turns_about_it() {
        let dir = tempfile::tempdir().unwrap();
        // 1 m wide, reaching from 0.8 m behind its origin to 0.2 m before it.
        std::fs::write(dir.path().join("sofa.mmscene"), box_scene([-0.5, -0.8, 0.0], [0.5, 0.2, 0.6], [255; 4], None)).unwrap();
        let mut m = from(dir.path());
        settle(&mut m, &["Sofa", "no_such_thing", "not/a name"]);
        assert!(m.unknown("no_such_thing") && !m.unknown("sofa") && !m.unknown("not/a name"));
        let (model, shape) = (m.get("SOFA").unwrap(), m.shape("SOFA").unwrap());
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(close(shape.size, [1.0, 1.0, 0.6]) && close(shape.middle, [0.0, -0.3, 0.3]), "{shape:?}");
        // Facing west, its back is in the east.
        assert!(close(shape.shift(90.0), [0.3, 0.0, 0.3]));
        let at = [10.0, 20.0, 1.0];
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for part in model.placed(at, 90.0) {
            for p in &part.data.positions {
                let w = part.model().transform_point(Vec3::from(*p)).to_array();
                for k in 0..3 {
                    lo[k] = lo[k].min(w[k]);
                    hi[k] = hi[k].max(w[k]);
                }
            }
        }
        assert!(close(lo, [9.8, 19.5, 1.0]) && close(hi, [10.8, 20.5, 1.6]), "{lo:?} {hi:?}");
        // Two of the same share their meshes; another model has its own.
        let id = |m: &PropModel| m.placed(at, 0.0).next().unwrap().id;
        assert_eq!(id(model), model.placed([0.0; 3], 10.0).next().unwrap().id);
        std::fs::write(dir.path().join("bed.mmscene"), box_scene([0.0; 3], [1.0; 3], [255; 4], None)).unwrap();
        let first = id(model);
        settle(&mut m, &["bed"]);
        assert_ne!(id(m.get("bed").unwrap()), first);
    }

    #[test]
    fn models_out_of_view_are_let_go_but_their_sizes_stay() {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..KEEP + 10).map(|i| format!("thing_{i}")).collect();
        for n in &names {
            std::fs::write(dir.path().join(format!("{n}.mmscene")), box_scene([0.0; 3], [2.0; 3], [255; 4], None)).unwrap();
        }
        let mut m = from(dir.path());
        for n in &names {
            m.want_shape(n);
        }
        settle(&mut m, &["thing_0"]);
        assert!(m.get("thing_0").is_some() && m.get("thing_5").is_none());
        assert_eq!(m.shape("thing_5").unwrap().size, [2.0; 3]);
        // Asked for again, it comes again.
        settle(&mut m, &["thing_5"]);
        assert!(m.get("thing_5").is_some());
    }

    #[test]
    fn nothing_is_asked_of_the_game_unless_allowed_and_a_failure_is_not_repeated() {
        let mut m = PropModels::default();
        settle(&mut m, &["sofa"]);
        assert!(m.get("sofa").is_none() && m.shape("sofa").is_none() && m.error().is_none());
        let (tx, rx) = std::sync::mpsc::channel::<Batch>();
        let mut m = PropModels { from: Source::Folder("nowhere".into()), job: Some((vec!["sofa".into()], rx)), ..Default::default() };
        tx.send((Vec::new(), Some("no reader".into()))).unwrap();
        settle(&mut m, &["sofa"]);
        assert_eq!(m.error(), Some("no reader"));
        assert!(m.job.is_none());
    }

    #[test]
    fn a_projects_own_models_need_no_game_and_go_first() {
        let (game, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let write = |dir: &Path, n: &str, side: f32| std::fs::write(dir.join(n), box_scene([0.0; 3], [side; 3], [255; 4], None)).unwrap();
        write(game.path(), "sofa.mmscene", 1.0);
        write(game.path(), "bed.mmscene", 1.0);
        std::fs::create_dir(project.path().join("models")).unwrap();
        write(&project.path().join("models"), "sofa.mmscene", 3.0);
        let shelf = crate::ownmodels::Shelf::load(project.path());
        // Without a game, also after it failed.
        for error in [None, Some("no reader".to_string())] {
            let mut m = PropModels { error, ..Default::default() };
            m.set_own(&shelf);
            settle(&mut m, &["Sofa", "bed"]);
            assert!(m.get("sofa").is_some_and(|m| m.own) && m.shape("bed").is_none());
        }
        let mut m = from(game.path());
        settle(&mut m, &["sofa", "bed"]);
        assert_eq!(m.shape("sofa").unwrap().size, [1.0; 3]);
        m.set_own(&shelf);
        settle(&mut m, &["sofa", "bed"]);
        assert_eq!((m.shape("sofa").unwrap().size, m.shape("bed").unwrap().size), ([3.0; 3], [1.0; 3]));
        assert!(!m.get("bed").unwrap().own);
        // Another project does not have it.
        m.set_own(&crate::ownmodels::Shelf::load(game.path()));
        settle(&mut m, &["sofa"]);
        assert_eq!(m.shape("sofa").unwrap().size, [1.0; 3]);
    }
}

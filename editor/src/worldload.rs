//! The game's own geometry around a place, for the 3D view.
//!
//! [`Loader`] gets it without holding up the window: one thread asks the cache
//! for the region ([`gamedetect::ensure_region`]), which runs the archive reader
//! the first time, and parses the scene. The editor polls once per frame.

use crate::collision::Collision;
use crate::gamedetect::{self, Region};
use crate::worldscene::WorldScene;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

/// A loaded piece of the world.
pub struct World {
    pub scene: WorldScene,
    /// Taken out of the scene: it is drawn and clicked another way.
    pub collision: Collision,
    /// Names the geometry in what is measured on it.
    pub source: String,
    /// What was asked for; `None` for a file given by hand.
    pub region: Option<Region>,
}

impl World {
    pub fn new(mut scene: WorldScene, source: String, region: Option<Region>) -> World {
        let collision = Collision::new(std::mem::take(&mut scene.solids), scene.center);
        World { scene, collision, source, region }
    }

    /// Where the map scan is left out of the view of a place, because the world's
    /// own ground and buildings stand there: x, y and radius in the scene.
    pub fn hole(&self, place: [f64; 3]) -> Option<[f32; 3]> {
        let r = self.region?;
        let [x, y, _] = crate::scene3d::world_to_scene(place, [r.x as f64, r.y as f64, 0.0]);
        Some([x, y, r.radius as f32])
    }
}

/// Read and parse one `.mmscene` file.
pub fn read(path: &Path, region: Option<Region>) -> Result<World, String> {
    /// The view keeps meshes on the GPU by their id. Ids of the world start
    /// above those of map tiles, and every load has a range of its own: the same
    /// number must not mean a mesh of the region shown before.
    static LOADS: AtomicU64 = AtomicU64::new(0);
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut scene = crate::worldscene::load_mmscene(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let base = 0xF000_0000_0000_0000 | (LOADS.fetch_add(1, Ordering::Relaxed) & 0xFFF_FFFF) << 32;
    for i in &mut scene.instances {
        i.id |= base;
    }
    // The cache folder is named after the build of the game.
    let source = path.parent().and_then(|p| p.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    Ok(World::new(scene, source, region))
}

enum Step {
    Says(String),
    Done(Box<Result<World, String>>),
}

/// Loads one region at a time, in the background.
#[derive(Default)]
pub struct Loader {
    job: Option<(Region, Receiver<Step>)>,
    says: String,
    /// The region asked for last and, when it could not be had, why.
    failed: Option<(Region, String)>,
}

impl Loader {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// What the reader is doing.
    pub fn says(&self) -> &str {
        &self.says
    }

    pub fn error(&self) -> Option<&str> {
        self.failed.as_ref().map(|f| f.1.as_str())
    }

    /// Whether loading this region failed. It is not tried again by itself.
    pub fn gave_up_on(&self, region: Region) -> bool {
        self.failed.as_ref().is_some_and(|f| f.0 == region)
    }

    /// Start loading `region`. `false` while another one is being loaded.
    pub fn start(&mut self, region: Region, ctx: &eframe::egui::Context) -> bool {
        self.start_with(region, ctx, |region, say| read(&gamedetect::ensure_region(region, say)?, Some(region)))
    }

    fn start_with(
        &mut self,
        region: Region,
        ctx: &eframe::egui::Context,
        load: impl FnOnce(Region, &mut dyn FnMut(&str)) -> Result<World, String> + Send + 'static,
    ) -> bool {
        if self.busy() {
            return false;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = load(region, &mut |line| {
                let _ = tx.send(Step::Says(line.to_string()));
                ctx.request_repaint();
            });
            let _ = tx.send(Step::Done(Box::new(result)));
            ctx.request_repaint();
        });
        self.says = "Looking in the cache".into();
        self.failed = None;
        self.job = Some((region, rx));
        true
    }

    /// Take what arrived. Returns the world once it is loaded.
    pub fn poll(&mut self) -> Option<World> {
        let (region, rx) = self.job.as_ref()?;
        let region = *region;
        loop {
            let result = match rx.try_recv() {
                Ok(Step::Says(s)) => {
                    self.says = s;
                    continue;
                }
                Ok(Step::Done(r)) => *r,
                Err(TryRecvError::Empty) => return None,
                // The thread panicked; the message is on stderr.
                Err(TryRecvError::Disconnected) => Err("loading stopped unexpectedly".into()),
            };
            self.job = None;
            self.says.clear();
            return match result {
                Ok(w) => Some(w),
                Err(e) => {
                    self.failed = Some((region, e));
                    None
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> WorldScene {
        WorldScene {
            instances: Vec::new(),
            center: [0.0; 3],
            bounds: None,
            textured: 0,
            textures: 0,
            interiors: Vec::new(),
            solids: Vec::new(),
            pieces: Vec::new(),
        }
    }

    fn wait(l: &mut Loader) -> Option<World> {
        for _ in 0..500 {
            if let Some(w) = l.poll() {
                return Some(w);
            }
            if !l.busy() {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the loader never finished");
    }

    #[test]
    fn loads_in_the_background_one_at_a_time() {
        let ctx = eframe::egui::Context::default();
        let region = Region::around(100.0, 200.0, 60.0).unwrap();
        let mut l = Loader::default();
        let (go, gate) = std::sync::mpsc::channel::<()>();
        assert!(l.start_with(region, &ctx, move |r, say| {
            say("reading");
            gate.recv().unwrap();
            Ok(World::new(empty(), "test".into(), Some(r)))
        }));
        assert!(l.busy() && l.poll().is_none());
        assert!(!l.start_with(region, &ctx, |_, _| panic!("a second one must not start")));
        go.send(()).unwrap();
        assert_eq!(wait(&mut l).unwrap().region, Some(region));
        assert!(!l.busy() && l.error().is_none());
    }

    #[test]
    fn a_failure_is_kept_and_not_tried_again_by_itself() {
        let ctx = eframe::egui::Context::default();
        let region = Region::around(0.0, 0.0, 60.0).unwrap();
        let mut l = Loader::default();
        l.start_with(region, &ctx, |_, _| Err("nothing is placed here".into()));
        assert!(wait(&mut l).is_none());
        assert_eq!(l.error(), Some("nothing is placed here"));
        assert!(l.gave_up_on(region));
        assert!(!l.gave_up_on(Region { x: 500, ..region }));
        l.start_with(region, &ctx, |_, _| panic!("on purpose, for the test"));
        assert!(wait(&mut l).is_none());
        assert_eq!(l.error(), Some("loading stopped unexpectedly"));
    }

    #[test]
    fn the_scan_is_left_out_where_the_world_stands() {
        let mut w = World::new(empty(), String::new(), Region::around(100.0, 200.0, 80.0));
        assert_eq!(w.hole([90.0, 230.0, 7.0]), Some([10.0, -30.0, 80.0]));
        w.region = None;
        assert_eq!(w.hole([0.0; 3]), None);
    }
}

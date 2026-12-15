//! What a creator can go into around a place: the doors that stand in the
//! world's geometry, each measured, and the interiors the game has there.

use crate::doors::{self, Record};
use crate::worldscene::{Interior, WorldScene};
use std::sync::mpsc::{Receiver, TryRecvError};
use vodka_view3d::doorway::{self, Form, Space};
use vodka_view3d::{finddoors, Bvh, Line, MeshInstance};

/// A place one metre above the world's origin: its scene is the world.
const WORLD: [f64; 3] = [0.0, 0.0, 1.0];

/// A door-shaped object of its own, measured from the side one comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct DoorHere {
    /// Middle of the door in the world.
    pub at: [f64; 3],
    pub heading: f32,
    pub record: Record,
}

/// How much a space has to offer, for choosing the side to come from.
fn worth(s: Space) -> u8 {
    match s {
        Space::Furnished => 5,
        Space::Empty => 4,
        Space::HollowShell => 3,
        Space::NotEnclosed => 2,
        Space::Obstructed => 1,
        Space::NoData => 0,
    }
}

/// Every door among `world`, whose coordinates are the world's.
pub fn doors(world: &[MeshInstance], source: &str) -> Vec<DoorHere> {
    let found = finddoors::find(world);
    if found.is_empty() {
        return Vec::new();
    }
    let bvh = Bvh::build(world);
    let mut all: Vec<DoorHere> = found
        .iter()
        .filter_map(|d| {
            let ways = match finddoors::outward(&bvh, d) {
                Some(h) => vec![h],
                None => vec![d.heading, vodka_view3d::camera::wrap_degrees(d.heading + 180.0)],
            };
            ways.into_iter()
                .map(|h| (h, doorway::survey(&bvh, d.at, h, Default::default())))
                .filter(|(_, s)| matches!(s.form, Form::SeparateLeaf | Form::EmbeddedLeaf | Form::OpenDoorway))
                .max_by_key(|(_, s)| (worth(s.space), s.form == Form::SeparateLeaf))
                .map(|(heading, s)| DoorHere {
                    at: d.at.map(|v| v as f64),
                    heading,
                    record: Record::of(&s, source, doors::position(WORLD, &s, d.at)),
                })
        })
        .collect();
    // A leaf and its frame can be two objects at one place.
    all.sort_by_key(|d| d.record.form != Form::SeparateLeaf);
    let mut kept: Vec<DoorHere> = Vec::new();
    for d in all {
        if !kept.iter().any(|k| (0..3).map(|i| (k.at[i] - d.at[i]).powi(2)).sum::<f64>() < 0.35 * 0.35) {
            kept.push(d);
        }
    }
    kept
}

/// Looks for the doors of a loaded world in the background.
#[derive(Default)]
pub struct Search {
    job: Option<Receiver<Vec<DoorHere>>>,
    pub doors: Vec<DoorHere>,
    pub done: bool,
}

impl Search {
    pub fn start(&mut self, scene: &WorldScene, source: &str, ctx: &eframe::egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (world, source, ctx) = (scene.placed(WORLD), source.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(doors(&world, &source));
            ctx.request_repaint();
        });
        *self = Search { job: Some(rx), ..Default::default() };
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.job else { return };
        match rx.try_recv() {
            Ok(d) => self.doors = d,
            Err(TryRecvError::Empty) => return,
            // It panicked; the message is on stderr. No doors is what is known.
            Err(TryRecvError::Disconnected) => {}
        }
        self.job = None;
        self.done = true;
    }
}

/// The room to look at first: the largest. The first one is the outside.
pub fn main_room(i: &Interior) -> Option<&crate::worldscene::Room> {
    let volume = |r: &crate::worldscene::Room| (0..3).map(|k| (r.hi[k] - r.lo[k]).max(0.0)).product::<f32>();
    i.rooms.iter().skip(1).filter(|r| volume(r).is_finite()).max_by(|a, b| volume(a).total_cmp(&volume(b)))
}

/// Ways from the outside into an interior that a person could use.
pub fn ways_in(i: &Interior) -> usize {
    i.portals.iter().filter(|p| p.leads_out() && p.opening().is_some_and(|(_, [w, h])| w >= 0.6 && h >= 1.7)).count()
}

/// One line about an interior.
pub fn describe(i: &Interior) -> String {
    let size = main_room(i).map_or(String::new(), |r| {
        format!(", largest {:.1} x {:.1} x {:.1} m", r.hi[0] - r.lo[0], r.hi[1] - r.lo[1], r.hi[2] - r.lo[2])
    });
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let (rooms, ways) = (i.rooms.len().saturating_sub(1), ways_in(i));
    format!("{rooms} room{}{size}, {ways} way{} in", s(rooms), s(ways))
}

/// An interior's rooms and openings as lines in the scene of `place`.
pub fn overlay(i: &Interior, place: [f64; 3]) -> Vec<Line> {
    use eframe::egui::Color32;
    let at = |p: [f32; 3]| crate::scene3d::world_to_scene(place, p.map(|v| v as f64));
    let mut out = Vec::new();
    let mut add = |a, b, color| out.push(Line { from: at(a), to: at(b), color, on_top: true });
    for r in i.rooms.iter().skip(1) {
        let c = |n: usize| [0, 1, 2].map(|k| if n >> k & 1 == 0 { r.lo[k] } else { r.hi[k] });
        for n in 0..8 {
            for k in (0..3).filter(|k| n >> k & 1 == 0) {
                add(c(n), c(n | 1 << k), Color32::from_rgb(120, 190, 240));
            }
        }
    }
    for p in &i.portals {
        let color = if p.leads_out() { Color32::from_rgb(110, 220, 120) } else { Color32::from_rgb(240, 190, 80) };
        for n in 0..p.corners.len() {
            add(p.corners[n], p.corners[(n + 1) % p.corners.len()], color);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldscene::{Portal, Room};
    use vodka_view3d::synthetic::{House, Leaf};

    fn interior() -> Interior {
        let wall = |x: f32, w: f32, h: f32| vec![[x, 0.0, 0.0], [x + w, 0.0, 0.0], [x + w, 0.0, h], [x, 0.0, h]];
        Interior {
            name: 1,
            rooms: vec![
                Room { name: 0, lo: [-50.0; 3], hi: [50.0; 3] },
                Room { name: 2, lo: [0.0; 3], hi: [4.0, 3.0, 2.5] },
                Room { name: 3, lo: [4.0, 0.0, 0.0], hi: [6.0, 2.0, 2.5] },
            ],
            portals: vec![
                Portal { rooms: [1, 0], flags: 0, corners: wall(1.0, 1.0, 2.1) },
                Portal { rooms: [0, 2], flags: 0, corners: wall(5.0, 0.6, 0.6) },
                Portal { rooms: [1, 2], flags: 0, corners: wall(3.0, 1.0, 2.1) },
            ],
            holds: Vec::new(),
        }
    }

    #[test]
    fn a_window_or_an_inner_door_is_no_way_in() {
        let i = interior();
        assert_eq!(ways_in(&i), 1);
        assert_eq!(main_room(&i).unwrap().name, 2, "the outside is larger and not a room");
        assert_eq!(describe(&i), "2 rooms, largest 4.0 x 3.0 x 2.5 m, 1 way in");
        assert_eq!(overlay(&i, [0.0; 3]).len(), 2 * 12 + 3 * 4);
        assert!(main_room(&Interior { rooms: Vec::new(), ..interior() }).is_none());
    }

    #[test]
    fn doors_are_listed_once_with_what_is_behind() {
        let mut world = House { leaf: Leaf::Object, furniture: 3, ..House::default() }.instances();
        let frame = {
            let mut f = world.iter().find(|i| i.id == vodka_view3d::synthetic::DOOR).unwrap().clone();
            f.id += 500;
            f.offset[1] += 0.02;
            f
        };
        world.push(frame);
        let all = doors(&world, "test");
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!((all[0].record.form, all[0].record.space), (Form::SeparateLeaf, Space::Furnished));
        assert!((all[0].heading.abs() - 180.0).abs() < 1.0);
        assert!(doors(&[], "test").is_empty());
    }
}

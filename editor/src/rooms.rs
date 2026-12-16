//! Rooms to put somewhere: models of the installed game that are a whole room in
//! one piece, with a floor, walls and a ceiling that stop people. The reader
//! finds and measures them; here they are listed, pictured and, once one
//! stands somewhere, checked against the world around it.

use crate::catalogue::{self, Catalogue, Pictures, Studio};
use crate::collision::Met;
use crate::{gamedetect, photo};
use eframe::egui::{self, Color32};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use vodka_view3d::{MeshInstance, Ray, Scene, Style, Vec3};

/// A folder to take the rooms from instead of the game: [`LIST_FILE`] and a
/// `<0x…>.mmscene` for each.
pub const ROOMS_ENV: &str = "VODKA_ROOMS";
pub const LIST_FILE: &str = "rooms.list";

/// One small picture, pixels.
pub const CELL: [u32; 2] = [200, 140];
const BACKDROP: Color32 = Color32::from_rgb(52, 58, 68);
/// Into the room from above, its ceiling cut away.
const INTO_IT: photo::Angle = photo::Angle { name: "into it", heading: 30.0, pitch: -52.0 };
/// The walls of a picture are cut at this height over the floor.
const CUT: f32 = 1.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    /// The middle of it on the floor, in the model's frame.
    pub at: [f32; 3],
    /// Level, out of the room.
    pub out: [f32; 2],
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub key: u64,
    /// The lowest corner of it in the model's frame.
    pub lo: [f32; 3],
    pub size: [f32; 3],
    /// Height of the floor in the model's frame.
    pub floor: f32,
    /// From the floor to the ceiling.
    pub height: f32,
    pub area: f32,
    /// A place on the floor away from the walls.
    pub inside: [f32; 3],
    pub openings: Vec<Opening>,
}

impl Room {
    pub fn name(&self) -> String {
        format!("0x{:016x}", self.key)
    }

    pub fn label(&self) -> String {
        format!("Room {:.0} m2", self.area)
    }

    /// The opening most like a doorway: of those one fits through the narrowest.
    pub fn doorway(&self) -> Option<&Opening> {
        self.openings.iter().filter(|o| o.is_doorway()).min_by(|a, b| a.width.total_cmp(&b.width))
    }

    /// The middle of an opening on the floor, at the outer face of the wall.
    fn threshold(&self, o: &Opening) -> Vec3 {
        let k = if o.out[0].abs() > o.out[1].abs() { 0 } else { 1 };
        let edge = if o.out[k] > 0.0 { self.lo[k] + self.size[k] - o.at[k] } else { o.at[k] - self.lo[k] };
        // Further in than a wall is thick, something else stands before it.
        let wall = if (0.0..0.5).contains(&edge) { edge } else { 0.0 };
        Vec3::new(o.at[0] + o.out[0] * wall, o.at[1] + o.out[1] * wall, self.floor)
    }

    /// Its openings in the scene, with its origin at `at`, turned by `heading`.
    pub fn ways(&self, at: [f32; 3], heading: f32) -> Vec<Passage> {
        self.openings
            .iter()
            .map(|o| {
                let out = Vec3::new(o.out[0], o.out[1], 0.0).rotated_z(heading);
                Passage { at: self.threshold(o).rotated_z(heading) + Vec3::from(at), out, width: o.width }
            })
            .collect()
    }

    /// Where its origin goes and how it is turned for its opening `o` to lead
    /// back through `to`, `behind` metres further on.
    pub fn against(&self, o: &Opening, to: &Passage, behind: f32) -> ([f32; 3], f32) {
        let turn = (-to.out.y).atan2(-to.out.x) - o.out[1].atan2(o.out[0]);
        // As the place's file will say it.
        let round = |v: f32, n: f32| (v * n).round() / n;
        let heading = round(turn.to_degrees().rem_euclid(360.0), 10.0) % 360.0;
        let origin = to.at + to.out * behind - self.threshold(o).rotated_z(heading);
        (origin.to_array().map(|v| round(v, 100.0)), heading)
    }
}

impl Opening {
    /// Whether one walks through it upright.
    pub fn is_doorway(&self) -> bool {
        self.height >= 1.9
    }
}

/// A way through a wall in the scene: of a room, or a door of a building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    /// The middle of it on the floor.
    pub at: Vec3,
    /// Level, the way one goes through it: out of a room, into a building.
    pub out: Vec3,
    pub width: f32,
}

/// How far behind the face of a building's door a room may begin.
pub const BEHIND: f32 = 0.7;

impl Passage {
    /// Whether a wall is across the way from before this door into the room
    /// whose doorway is `room`. `wall`: what a ray meets of the walls, the door
    /// left out.
    pub fn is_walled(&self, room: &Passage, wall: impl Fn(&Ray) -> Option<Met>) -> bool {
        let aside = Vec3::new(-self.out.y, self.out.x, 0.0);
        let before = 0.6;
        let length = before + (room.at - self.at).dot(self.out).max(0.0) + 0.3;
        let met = [-0.2, 0.0, 0.2]
            .iter()
            .flat_map(|a| [0.5, 1.0, 1.6].map(|z| (*a, z)))
            .filter(|(a, z)| {
                let ray = Ray { origin: self.at - self.out * before + aside * *a + Vec3::new(0.0, 0.0, *z), dir: self.out };
                wall(&ray).is_some_and(|m| (m.0 - ray.origin).length() < length)
            })
            .count();
        met > 2
    }

    /// Whether `b` leads back through this one.
    pub fn meets(&self, b: &Passage) -> bool {
        let d = b.at - self.at;
        let (on, aside) = (d.dot(self.out), d.x * self.out.y - d.y * self.out.x);
        self.out.dot(b.out) < -0.95 && (-0.2..BEHIND + 0.1).contains(&on) && aside.abs() < 0.3 && d.z.abs() < 0.3
    }
}

#[derive(Debug, Default)]
pub struct List {
    pub all: Vec<Room>,
    by: HashMap<u64, usize>,
}

impl List {
    /// "MMROOMS1", u32 count, for each: u64 model, f32 lo[3], hi[3], floor,
    /// height, area, inside[3], u32 count of openings, for each f32 at[3],
    /// out[2], width, height.
    pub fn parse(bytes: &[u8]) -> Result<List, String> {
        let short = || "the list of rooms is cut short".to_string();
        let mut rest = bytes.strip_prefix(b"MMROOMS1").ok_or("not a list of rooms")?;
        let mut take = |n: usize| {
            let (a, b) = rest.split_at_checked(n).ok_or_else(short)?;
            rest = b;
            Ok::<&[u8], String>(a)
        };
        let u32_of = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let floats = |b: &[u8]| b.chunks_exact(4).map(|c| f32::from_bits(u32_of(c))).collect::<Vec<f32>>();
        let mut list = List::default();
        for _ in 0..u32_of(take(4)?) {
            let key = u64::from_le_bytes(take(8)?.try_into().map_err(|_| short())?);
            let f = floats(take(48)?);
            let mut openings = Vec::new();
            for _ in 0..u32_of(take(4)?) {
                let o = floats(take(28)?);
                openings.push(Opening { at: [o[0], o[1], o[2]], out: [o[3], o[4]], width: o[5], height: o[6] });
            }
            let numbers = openings.iter().flat_map(|o| o.at.into_iter().chain(o.out).chain([o.width, o.height]));
            if !f.iter().copied().chain(numbers).all(f32::is_finite) || f[7] <= 0.0 {
                return Err("the list of rooms makes no sense".into());
            }
            list.by.insert(key, list.all.len());
            list.all.push(Room {
                key,
                lo: [f[0], f[1], f[2]],
                size: [0, 1, 2].map(|k| f[k + 3] - f[k]),
                floor: f[6],
                height: f[7],
                area: f[8],
                inside: [f[9], f[10], f[11]],
                openings,
            });
        }
        Ok(list)
    }

    pub fn find(&self, model: &str) -> Option<&Room> {
        self.by.get(&crate::vehicles::model_key(model)).map(|i| &self.all[*i])
    }
}

/// The rooms of the game, as far as they were asked for.
#[derive(Default)]
pub struct Rooms {
    pub of: Catalogue<List>,
    /// Only those one can walk into.
    pub open_only: bool,
}

impl Rooms {
    /// From the folder [`ROOMS_ENV`] names, else from the installed game when
    /// `game` allows it. Nothing is read before the first [`Rooms::update`].
    pub fn new(game: bool) -> Rooms {
        let of = if game || std::env::var_os(ROOMS_ENV).is_some() { Catalogue::default() } else { Catalogue::off() };
        Rooms { of, open_only: true }
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        self.of.update(ctx, || {
            let folder = std::env::var_os(ROOMS_ENV).map(PathBuf::from);
            let (list, at) = catalogue::read_list(folder.as_deref(), LIST_FILE, gamedetect::ensure_room_list, List::parse)?;
            let rooms = list.all.clone();
            let pictures: Pictures = Box::new(move || {
                let names: Vec<String> = rooms.iter().map(Room::name).collect();
                let style = Style { sky: BACKDROP, horizon: BACKDROP, ground: BACKDROP, ..Default::default() };
                let studio = Studio { cell: CELL, angle: &INTO_IT, style, kept: folder.is_none().then(|| at.with_file_name("rooms_v2.png")) };
                studio.sheet(&names, folder.as_deref(), gamedetect::models_into, |i, s| {
                    // The scene is around its middle.
                    let cut = rooms[i].floor + CUT - s.center[2];
                    Scene { meshes: s.instances, hide_grid: true, mesh_clip: Some([0.0, 0.0, 1.0, -cut]), ..Default::default() }
                })
            });
            Ok((list, pictures))
        });
    }

    pub fn find(&self, model: &str) -> Option<&Room> {
        self.of.list.as_ref()?.find(model)
    }
}

/// How a room stands in the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    /// In how many of the directions looked at something of the world is nearer
    /// than the room's own walls, floor or ceiling.
    pub blocked: usize,
    pub looked: usize,
    /// How many triangles of what one sees of the world reach into the room:
    /// plants and the like stop nobody but are there. Counted up to [`MANY`].
    pub seen: usize,
    /// The share of it that has something of the world overhead, 0 to 1: all of
    /// a room that is in a building, nothing of one in a yard.
    pub roofed: f32,
    pub way: Way,
}

impl Fit {
    pub fn is_clear(&self) -> bool {
        self.blocked == 0 && self.seen == 0
    }
}

pub const MANY: usize = 500;

/// How far a floor stays over the ground, metres. Markings, kerbs and stains are
/// drawn a little nearer than they are, so that they lie on the road without
/// flickering; with less air than this they show through a floor.
pub const AIR: f32 = 0.03;

/// What one sees of the world, to ask what of it is in a room.
pub struct Sight {
    world: Arc<Vec<MeshInstance>>,
    /// The box around each, in the scene.
    boxes: Vec<(Vec3, Vec3)>,
}

impl Sight {
    pub fn new(world: Arc<Vec<MeshInstance>>) -> Sight {
        let mut known: HashMap<*const vodka_view3d::MeshData, Option<([f32; 3], [f32; 3])>> = HashMap::new();
        let boxes = world
            .iter()
            .map(|i| {
                let own = *known.entry(Arc::as_ptr(&i.data)).or_insert_with(|| i.data.bounds());
                let nowhere = (Vec3::new(f32::MAX, f32::MAX, f32::MAX), Vec3::new(f32::MIN, f32::MIN, f32::MIN));
                own.map_or(nowhere, |(lo, hi)| {
                    let m = i.model();
                    (0..8)
                        .map(|k| m.transform_point(Vec3::from([0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] }))))
                        .fold(nowhere, |b, p| (b.0.min(p), b.1.max(p)))
                })
            })
            .collect();
        Sight { world, boxes }
    }

    pub fn is_of(&self, world: &Arc<Vec<MeshInstance>>) -> bool {
        Arc::ptr_eq(&self.world, world)
    }

    /// How many triangles of the world's meshes reach into the room, no more than
    /// [`MANY`], and how high over its floor the highest of them does (under it: less than 0).
    pub fn within(&self, room: &Room, at: [f32; 3], heading: f32, own: impl Fn(&Ray) -> Option<Met>) -> (usize, f32) {
        // Off the walls and the ceiling: what touches them is outside. What is
        // right under the floor shows through it.
        const OFF: f32 = 0.12;
        let lo = Vec3::new(room.lo[0] + OFF, room.lo[1] + OFF, room.floor - AIR + 0.01);
        let hi = Vec3::new(room.lo[0] + room.size[0] - OFF, room.lo[1] + room.size[1] - OFF, room.floor + room.height - OFF);
        let at = Vec3::from(at);
        let corners = [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)].map(|(x, y)| Vec3::new(x, y, 0.0).rotated_z(heading) + at);
        let (mut a, mut b) = (corners[0], corners[0]);
        for c in corners {
            (a, b) = (a.min(c), b.max(c));
        }
        (a.z, b.z) = (at.z + lo.z, at.z + hi.z);
        let (mut n, mut top) = (0, -AIR);
        let (mut points, mut part) = (Vec::new(), Vec::new());
        for (i, (l, h)) in self.world.iter().zip(&self.boxes) {
            if l.x > b.x || l.y > b.y || l.z > b.z || h.x < a.x || h.y < a.y || h.z < a.z {
                continue;
            }
            let m = i.model();
            // In the room's own frame.
            points.clear();
            points.extend(i.data.positions.iter().map(|p| (m.transform_point(Vec3::from(*p)) - at).rotated_z(-heading)));
            for t in i.data.indices.chunks_exact(3) {
                let t = [t[0], t[1], t[2]].map(|k| points[k as usize]);
                clip(t, lo, hi, &mut part);
                if part.len() < 3 {
                    continue;
                }
                // In the box around the room, but a room may have a corner less.
                let p = part.iter().fold(Vec3::default(), |s, p| s + *p) * (1.0 / part.len() as f32);
                let p = p.rotated_z(heading) + at + Vec3::new(0.0, 0.0, AIR);
                let up = Vec3::new(0.0, 0.0, 1.0);
                let meets = |dir: Vec3| own(&Ray { origin: p, dir }).is_some_and(|m| (m.0 - p).length() < room.height);
                if meets(up) && meets(up * -1.0) {
                    n += 1;
                    top = part.iter().fold(top, |t, p| t.max(p.z - room.floor));
                    if n == MANY {
                        return (n, top);
                    }
                }
            }
        }
        (n, top)
    }
}

/// What of a triangle is in a box, as a convex outline; empty when nothing is.
fn clip(t: [Vec3; 3], lo: Vec3, hi: Vec3, part: &mut Vec<Vec3>) {
    part.clear();
    let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
    if a.x >= hi.x || a.y >= hi.y || a.z >= hi.z || b.x <= lo.x || b.y <= lo.y || b.z <= lo.z {
        return;
    }
    part.extend(t);
    let (lo, hi) = (lo.to_array(), hi.to_array());
    for k in 0..3 {
        for (sign, edge) in [(1.0, lo[k]), (-1.0, -hi[k])] {
            let inside = |p: &Vec3| p.to_array()[k] * sign - edge;
            let before = std::mem::take(part);
            for (n, p) in before.iter().enumerate() {
                let q = &before[(n + 1) % before.len()];
                let (d, e) = (inside(p), inside(q));
                if d > 0.0 {
                    part.push(*p);
                }
                if (d > 0.0) != (e > 0.0) {
                    part.push(*p + (*q - *p) * (d / (d - e)));
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Way {
    /// It has no opening one fits through.
    #[default]
    NoDoorway,
    /// Something stands in or before every one of them.
    Blocked,
    /// How much higher the floor is than the ground before the opening; `None`
    /// when there is no ground within reach.
    Out { width: f32, step: Option<f32> },
}

/// Points all over its floor, half a metre apart or less, in the model's frame.
fn over_the_floor(room: &Room) -> impl Iterator<Item = [f32; 3]> + '_ {
    let n = [0, 1].map(|k| (room.size[k] / 0.45).ceil().max(1.0) as u32);
    let on = move |k: usize, i: u32| room.lo[k] + 0.05 + (room.size[k] - 0.1) * i as f32 / n[k] as f32;
    (0..=n[0]).flat_map(move |x| (0..=n[1]).map(move |y| [on(0, x), on(1, y), room.floor]))
}

/// Looks around in a room whose origin is at `at` in the scene, turned by
/// `heading`. `own` is what a ray meets of the room itself, `world` of the rest.
pub fn fit(room: &Room, at: [f32; 3], heading: f32, own: impl Fn(&Ray) -> Option<Met>, world: impl Fn(&Ray) -> Option<Met>) -> Fit {
    let place = |p: [f32; 3]| Vec3::from(p).rotated_z(heading) + Vec3::from(at);
    let up = |z: f32| Vec3::new(0.0, 0.0, z);
    let far = |ray: &Ray, m: Option<Met>| m.map_or(f32::MAX, |m| (m.0 - ray.origin).length());
    let mut fit = Fit::default();
    // From the middle, and from a step inside every opening.
    let mut spots = vec![place(room.inside)];
    spots.extend(room.openings.iter().map(|o| place([o.at[0] - o.out[0] * 0.6, o.at[1] - o.out[1] * 0.6, room.floor])));
    for s in spots {
        let mut look = |ray: Ray| {
            let wall = far(&ray, own(&ray));
            // Through an opening the world is where it belongs.
            if wall < 60.0 {
                fit.looked += 1;
                fit.blocked += (far(&ray, world(&ray)) < wall - 0.08) as usize;
            }
        };
        for z in [0.3, 1.2, room.height - 0.3] {
            for k in 0..32 {
                let (y, x) = (k as f32 / 32.0 * std::f32::consts::TAU).sin_cos();
                look(Ray { origin: s + up(z), dir: Vec3::new(x, y, 0.0) });
            }
        }
        look(Ray { origin: s + up(0.1), dir: up(1.0) });
        look(Ray { origin: s + up(1.0), dir: up(-1.0) });
    }
    // A kerb or a bump that comes up through the floor.
    let (mut spots, mut roofed) = (0, 0);
    for p in over_the_floor(room) {
        let above = Ray { origin: place(p) + up(room.height + 0.1), dir: up(1.0) };
        spots += 1;
        roofed += world(&above).is_some() as usize;
        let down = Ray { origin: place(p) + up(0.5), dir: up(-1.0) };
        let floor = far(&down, own(&down));
        if floor < 0.6 {
            fit.looked += 1;
            fit.blocked += (far(&down, world(&down)) < floor - 0.01) as usize;
        }
    }
    fit.roofed = roofed as f32 / spots as f32;
    for o in room.openings.iter().filter(|o| o.is_doorway()) {
        let (door, out) = (place(o.at), Vec3::new(o.out[0], o.out[1], 0.0).rotated_z(heading));
        let free = [0.4, 1.0, 1.7].iter().all(|z| {
            let ray = Ray { origin: door - out * 0.3 + up(*z), dir: out };
            far(&ray, world(&ray)).min(far(&ray, own(&ray))) > 1.3
        });
        if !free {
            if fit.way == Way::NoDoorway {
                fit.way = Way::Blocked;
            }
            continue;
        }
        let down = Ray { origin: door + out * 0.7 + up(1.0), dir: up(-1.0) };
        let step = [world(&down), own(&down)].into_iter().map(|m| far(&down, m)).fold(f32::MAX, f32::min) - 1.0;
        let way = Way::Out { width: o.width, step: (step < 3.0).then_some(step) };
        let height = |w: &Way| if let Way::Out { step: Some(s), .. } = w { s.abs() } else { f32::MAX };
        if !matches!(fit.way, Way::Out { .. }) || height(&way) < height(&fit.way) {
            fit.way = way;
        }
    }
    fit
}

/// How far around one looks for a clear spot, metres.
pub const SEARCH: f32 = 45.0;

/// The nearest to `at` where the room stands clear, with a doorway one walks
/// through onto the ground: its origin there and its heading. It is tried turned
/// by every 45 degrees, beginning with `heading`. `top`: how high over `at` the
/// ground may be, so that a room does not go onto a roof.
pub fn clear_spot(
    room: &Room,
    own: impl Fn(&Ray, [f32; 3], f32) -> Option<Met>,
    at: [f32; 3],
    heading: f32,
    top: f32,
    world: impl Fn(&Ray) -> Option<Met>,
    sight: Option<&Sight>,
) -> Option<([f32; 3], f32)> {
    const STEP: f32 = 1.5;
    let n = (SEARCH / STEP) as i32;
    let mut around: Vec<(i32, i32)> = (-n..=n).flat_map(|x| (-n..=n).map(move |y| (x, y))).filter(|(x, y)| x * x + y * y <= n * n).collect();
    around.sort_by_key(|(x, y)| x * x + y * y);
    // The floor over the middle of the room, which is what moves and turns.
    let middle = Vec3::new(room.inside[0], room.inside[1], room.floor);
    let centre = middle.rotated_z(heading) + Vec3::from(at);
    let floor: Vec<Vec3> = over_the_floor(room).map(|p| Vec3::from(p) - middle).collect();
    for (x, y) in around {
        let c = centre + Vec3::new(x as f32 * STEP, y as f32 * STEP, 0.0);
        let ground = |dx: f32, dy: f32| world(&Ray { origin: Vec3::new(c.x + dx, c.y + dy, centre.z + top), dir: Vec3::new(0.0, 0.0, -1.0) }).map(|m| m.0.z);
        if ground(0.0, 0.0).is_none() {
            continue;
        }
        for k in 0..8 {
            let heading = (heading + k as f32 * 45.0).rem_euclid(360.0);
            // The floor goes over the highest of the ground under it.
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for p in &floor {
                let p = p.rotated_z(heading);
                let z = ground(p.x, p.y).unwrap_or(f32::MAX);
                (lo, hi) = (lo.min(z), hi.max(z));
                if hi - lo > 0.3 {
                    break;
                }
            }
            if hi - lo > 0.3 {
                continue;
            }
            let mut origin = Vec3::new(c.x, c.y, hi + AIR) - middle.rotated_z(heading);
            // The ground one sees may lie a little over the one that is solid:
            // then the floor goes over that.
            for _ in 0..2 {
                // As the place's file will say it.
                let o = origin.to_array().map(|v| (v * 100.0).round() / 100.0);
                let f = fit(room, o, heading, |r| own(r, o, heading), &world);
                if f.blocked > 0 || !matches!(f.way, Way::Out { step: Some(s), .. } if s.abs() < 0.3) {
                    break;
                }
                match sight.map_or((0, 0.0), |s| s.within(room, o, heading, |r| own(r, o, heading))) {
                    (0, _) => return Some((o, heading)),
                    (_, top) if top < 0.2 => origin.z += top + AIR,
                    _ => break,
                }
            }
        }
    }
    None
}

/// A list as the reader writes it, for tests and the check of the interface.
pub fn list_file(rooms: &[Room]) -> Vec<u8> {
    let mut b = b"MMROOMS1".to_vec();
    b.extend((rooms.len() as u32).to_le_bytes());
    for r in rooms {
        b.extend(r.key.to_le_bytes());
        let numbers = r.lo.into_iter().chain([0, 1, 2].map(|k| r.lo[k] + r.size[k])).chain([r.floor, r.height, r.area]).chain(r.inside);
        b.extend(numbers.flat_map(f32::to_le_bytes));
        b.extend((r.openings.len() as u32).to_le_bytes());
        for o in &r.openings {
            b.extend(o.at.into_iter().chain(o.out).chain([o.width, o.height]).flat_map(f32::to_le_bytes));
        }
    }
    b
}

/// A made-up room from the origin to 4 x 6 x 2.5 m with a doorway 1.2 m wide in
/// the south wall, for tests and the check of the interface: what the list
/// says, and the corners of its walls, two triangles each.
pub fn made_up(key: u64) -> (Room, Vec<[[f32; 3]; 4]>) {
    let (w, l, h) = (4.0, 6.0, 2.5);
    let wall = |a: [f32; 2], b: [f32; 2], low: f32| [[a[0], a[1], low], [b[0], b[1], low], [b[0], b[1], h], [a[0], a[1], h]];
    let flat = |z: f32| [[0.0, 0.0, z], [w, 0.0, z], [w, l, z], [0.0, l, z]];
    let room = Room {
        key,
        lo: [0.0; 3],
        size: [w, l, h],
        floor: 0.0,
        height: h,
        area: w * l,
        inside: [2.0, 3.0, 0.0],
        openings: vec![Opening { at: [2.0, 0.0, 0.0], out: [0.0, -1.0], width: 1.2, height: 2.2 }],
    };
    let plates = vec![
        flat(0.0),
        flat(h),
        wall([0.0, l], [w, l], 0.0),
        wall([0.0, 0.0], [0.0, l], 0.0),
        wall([w, 0.0], [w, l], 0.0),
        wall([0.0, 0.0], [1.4, 0.0], 0.0),
        wall([2.6, 0.0], [w, 0.0], 0.0),
        wall([1.4, 0.0], [2.6, 0.0], 2.2),
    ];
    (room, plates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::{OfModel, Solid};

    fn solid(plates: &[[[f32; 3]; 4]]) -> OfModel {
        let verts = plates.iter().flatten().copied().collect();
        let indices = (0..plates.len() as u32).flat_map(|n| [0, 1, 2, 0, 2, 3].map(|k| k + n * 4)).collect();
        OfModel::new(vec![Solid { flags: 4, material: 1, thing: false, verts, indices }]).unwrap()
    }

    #[test]
    fn a_list_is_read_whole_or_not_at_all() {
        let (mut a, _) = made_up(0x0123_4567_89ab_cdef);
        let b = Room { key: 5, openings: Vec::new(), ..a.clone() };
        let bytes = list_file(&[a.clone(), b.clone()]);
        let l = List::parse(&bytes).unwrap();
        assert_eq!(l.all, [a.clone(), b]);
        assert_eq!(l.find("0x0123456789abcdef").map(|r| r.area), Some(24.0));
        assert!(l.find("sofa").is_none() && l.all[1].doorway().is_none());
        assert_eq!(a.doorway().unwrap().width, 1.2);
        for n in 0..bytes.len() {
            assert!(List::parse(&bytes[..n]).is_err(), "{n}");
        }
        a.floor = f32::NAN;
        assert!(List::parse(&list_file(&[a])).is_err());
    }

    #[test]
    fn a_room_is_set_against_a_doorway() {
        let (room, plates) = made_up(1);
        let own = solid(&plates);
        for (at, heading) in [([0.0; 3], 0.0), ([3.0, -7.0, 2.0], 35.0), ([-4.0, 1.0, 0.5], 270.0)] {
            let way = room.ways(at, heading)[0];
            let (to, turned) = room.against(&room.openings[0], &way, 0.0);
            let back = room.ways(to, turned)[0];
            assert!((back.at - way.at).length() < 0.02 && way.meets(&back) && back.meets(&way), "{way:?} {back:?}");
            assert!(((turned - heading).rem_euclid(360.0) - 180.0).abs() < 0.1);
            // One sees from one into the other and through neither wall.
            let cast = |r: &Ray| crate::collision::nearer(r, own.cast(r, at, heading), own.cast(r, to, turned));
            let eye = way.at - way.out * 3.0 + Vec3::new(0.0, 0.0, 1.0);
            let far = cast(&Ray { origin: eye, dir: way.out }).map(|m| (m.0 - eye).length()).unwrap();
            assert!((far - 9.0).abs() < 0.03, "{far}");
            // Neither is in the other.
            assert_eq!(fit(&room, to, turned, |r| own.cast(r, to, turned), |r| own.cast(r, at, heading)).blocked, 0);
            // Set back, as behind a door, it is still the way on; beside it not.
            let (deep, h) = room.against(&room.openings[0], &way, 0.5);
            assert!(way.meets(&room.ways(deep, h)[0]));
            let aside = Passage { at: back.at + Vec3::new(way.out.y, -way.out.x, 0.0) * 0.5, ..back };
            assert!(!way.meets(&aside) && !way.meets(&way));
            // A wall across it, and one a step behind the room's doorway.
            let across = |on: f32| {
                move |r: &Ray| {
                    let t = (way.at + way.out * on - r.origin).dot(way.out) / r.dir.dot(way.out);
                    (t > 0.0).then(|| (r.origin + r.dir * t, -way.out))
                }
            };
            assert!(way.is_walled(&back, across(0.05)) && !way.is_walled(&back, across(1.0)) && !way.is_walled(&back, |_| None));
        }
        // An opening in a wall 10 cm thick leads out at its outer face.
        let mut thick = room.clone();
        thick.lo[1] = -0.1;
        thick.size[1] += 0.1;
        assert!((thick.ways([0.0; 3], 0.0)[0].at.y + 0.1).abs() < 1e-6);
    }

    #[test]
    fn a_room_is_checked_against_the_world_where_it_stands_and_as_it_is_turned() {
        let (room, plates) = made_up(1);
        let own = solid(&plates);
        let ground = |z: f32| [[-50.0, -50.0, z], [50.0, -50.0, z], [50.0, 50.0, z], [-50.0, 50.0, z]];
        let check = |world: &[[[f32; 3]; 4]], at: [f32; 3], heading: f32| {
            let w = solid(world);
            fit(&room, at, heading, |r| own.cast(r, at, heading), |r| w.cast(r, [0.0; 3], 0.0))
        };
        // On flat ground, its floor 10 cm above it.
        for heading in [0.0, 90.0, 200.0] {
            let f = check(&[ground(0.0)], [10.0, 5.0, 0.1], heading);
            assert_eq!(f.blocked, 0, "{f:?}");
            assert!(f.looked > 150 && matches!(f.way, Way::Out { width, step: Some(s) } if width == 1.2 && (s - 0.1).abs() < 0.01), "{f:?}");
        }
        // A wall of the world through the middle of it.
        let through = [[11.0, 0.0, 0.0], [11.0, 20.0, 0.0], [11.0, 20.0, 5.0], [11.0, 0.0, 5.0]];
        let f = check(&[ground(0.0), through], [10.0, 5.0, 0.1], 0.0);
        assert!(f.blocked > 20 && matches!(f.way, Way::Out { .. }), "{f:?}");
        // One right before the doorway; turned about, the doorway is free.
        let before = [[0.0, 4.5, 0.0], [20.0, 4.5, 0.0], [20.0, 4.5, 5.0], [0.0, 4.5, 5.0]];
        let f = check(&[ground(0.0), before], [10.0, 5.0, 0.1], 0.0);
        assert_eq!((f.blocked, f.way), (0, Way::Blocked));
        assert!(matches!(check(&[ground(0.0), before], [14.0, 11.0, 0.1], 180.0).way, Way::Out { .. }));
        // Under a roof that covers the half of it.
        let roof = [[0.0, 0.0, 4.0], [12.0, 0.0, 4.0], [12.0, 30.0, 4.0], [0.0, 30.0, 4.0]];
        let under = |x: f32| check(&[ground(0.0), roof], [x, 5.0, 0.1], 0.0).roofed;
        assert!(under(2.0) == 1.0 && under(20.0) == 0.0 && (0.3..0.7).contains(&under(10.0)));
        // A kerb along one wall, 5 cm over the floor: out of every line of sight.
        let kerb = [[13.5, 5.0, 0.15], [14.5, 5.0, 0.15], [14.5, 11.0, 0.15], [13.5, 11.0, 0.15]];
        let f = check(&[ground(0.0), kerb], [10.0, 5.0, 0.1], 0.0);
        assert!(f.blocked > 5 && f.blocked < f.looked / 5, "{f:?}");
        let w = solid(&[ground(0.0), kerb]);
        let (at, _) = clear_spot(&room, |r, at, h| own.cast(r, at, h), [10.0, 5.0, 0.1], 0.0, 1.0, |r| w.cast(r, [0.0; 3], 0.0), None).expect("a clear spot");
        assert_eq!(at, [10.0, 5.0, 0.18], "over the kerb");
        // Sunk into the ground, and high above it.
        assert!(check(&[ground(0.0)], [10.0, 5.0, -1.0], 0.0).blocked > 0);
        assert!(matches!(check(&[ground(0.0)], [10.0, 5.0, 9.0], 0.0).way, Way::Out { step: None, .. }));
        // Out of the wall's way, the doorway not against the second one.
        let walls = [ground(0.0), through, before];
        let w = solid(&walls);
        let world = |r: &Ray| w.cast(r, [0.0; 3], 0.0);
        let (at, heading) = clear_spot(&room, |r, at, h| own.cast(r, at, h), [10.0, 5.0, 0.1], 0.0, 1.0, world, None).expect("a clear spot");
        let f = check(&walls, at, heading);
        assert!(f.blocked == 0 && matches!(f.way, Way::Out { step: Some(s), .. } if s.abs() < 0.1), "{f:?}");
        assert!((at[0] - 10.0).hypot(at[1] - 5.0) < 12.0, "{at:?}");
        assert_eq!(clear_spot(&room, |r, at, h| own.cast(r, at, h), [0.0, 0.0, 0.0], 0.0, 1.0, |_| None, None), None);
        // A bush nobody bumps into, where the room would stand.
        let leaves = vodka_view3d::MeshData {
            positions: vec![[0.0, 0.0, 0.5], [0.4, 0.0, 0.5], [0.0, 0.4, 0.9]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let bush = MeshInstance {
            id: 1,
            version: 1,
            data: Arc::new(leaves),
            offset: [11.0, 8.0, 0.0],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: Color32::WHITE,
            texture: None,
            material: Default::default(),
        };
        let sight = Sight::new(Arc::new(vec![bush]));
        let within = |at: [f32; 3], h: f32| sight.within(&room, at, h, |r| own.cast(r, at, h)).0;
        assert_eq!((within([10.0, 5.0, 0.0], 0.0), within([10.0, 5.0, 0.0], 180.0), within([13.0, 11.0, 0.0], 180.0)), (1, 0, 1));
        assert_eq!(within([10.0, 5.0, 3.0], 0.0), 0, "under the floor");
        let flat = solid(&[ground(0.0)]);
        let (at, h) =
            clear_spot(&room, |r, at, h| own.cast(r, at, h), [10.0, 5.0, 0.0], 0.0, 1.0, |r| flat.cast(r, [0.0; 3], 0.0), Some(&sight)).expect("a clear spot");
        assert!(within(at, h) == 0 && at != [10.0, 5.0, 0.03], "{at:?}");
        // Ground one sees 6 cm over the solid one, in triangles with no corner in
        // the room: the floor goes over it.
        let wide = vodka_view3d::MeshData {
            positions: ground(0.06).to_vec(),
            normals: vec![[0.0, 0.0, 1.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        };
        let grass = MeshInstance { data: Arc::new(wide), offset: [0.0; 3], ..sight.world[0].clone() };
        let sight = Sight::new(Arc::new(vec![grass]));
        let (n, top) = sight.within(&room, [10.0, 5.0, 0.0], 0.0, |r| own.cast(r, [10.0, 5.0, 0.0], 0.0));
        assert!(n > 0 && (top - 0.06).abs() < 1e-4, "{n} {top}");
        let (at, _) =
            clear_spot(&room, |r, at, h| own.cast(r, at, h), [10.0, 5.0, 0.0], 0.0, 1.0, |r| flat.cast(r, [0.0; 3], 0.0), Some(&sight)).expect("a clear spot");
        // What is drawn right under a floor shows through it.
        let n = |z: f32| sight.within(&room, [10.0, 5.0, z], 0.0, |r| own.cast(r, [10.0, 5.0, z], 0.0)).0;
        assert!(n(0.07) > 0 && n(0.09) == 0);
        assert!((0.085..0.1).contains(&at[2]) && at[..2] == [10.0, 5.0], "{at:?}");
        // Closed all round.
        let closed = Room { openings: Vec::new(), ..room.clone() };
        assert_eq!(fit(&closed, [0.0; 3], 0.0, |r| own.cast(r, [0.0; 3], 0.0), |_| None).way, Way::NoDoorway);
    }
}

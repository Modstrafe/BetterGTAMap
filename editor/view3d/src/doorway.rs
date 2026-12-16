//! What is at a door, and what is behind it, from triangles alone.
//!
//! [`survey`] looks at a wall the way a person outside would: it measures the
//! depth of the wall over a window around the door with a grid of rays, finds
//! the outline of a door or an opening in it, then goes through and looks
//! around from behind it. It reports what it measured ([`Survey`]) and two
//! findings: the door's [`Form`] and the [`Space`] behind.
//!
//! It does not say whether a door can be opened in the game: geometry cannot
//! know that. It also never calls a space empty because nothing was found
//! there: no triangles behind a wall is [`Space::NoData`].

use crate::bvh::Bvh;
use crate::camera::Ray;
use crate::math::{heading_forward, Vec3};
use crate::scene::MeshInstance;

/// The shape of what is at the door's position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// A door-sized object of its own stands in the wall.
    SeparateLeaf,
    /// A door outline that is part of a bigger mesh: it cannot move by itself.
    EmbeddedLeaf,
    /// A door-sized hole one can walk through.
    OpenDoorway,
    /// An opening or panel that starts well above the floor.
    Window,
    /// Wider than a door: a gate, a garage, a shop front.
    WideOpening,
    /// Wall without any door outline: painted on, or not a door.
    PlainSurface,
    /// No wall here: open ground.
    OpenArea,
    /// No triangles here at all.
    NoData,
}

/// What is behind the door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Space {
    /// Enclosed by surfaces made to be seen from inside, with objects in it.
    Furnished,
    /// Enclosed by surfaces made to be seen from inside, nothing in it.
    Empty,
    /// Enclosed, but only by the backs of outside walls: no room was modelled.
    HollowShell,
    /// Something solid right behind the door.
    Obstructed,
    /// Triangles are there but do not enclose a space.
    NotEnclosed,
    /// Nothing is known about what is behind. Not the same as empty.
    NoData,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Half the width of the window of wall looked at, metres.
    pub half_width: f32,
    /// Its height above the floor.
    pub height: f32,
    /// Distance between the rays of the grid.
    pub cell: f32,
    /// How far the look around behind the door goes.
    pub reach: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { half_width: 3.0, height: 3.6, cell: 0.05, reach: 40.0 }
    }
}

/// A measured rectangle in the wall, seen from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub width: f32,
    pub height: f32,
    /// Its lower edge above the floor outside.
    pub sill: f32,
    /// Middle of the lower edge, on the surface of the door or (for an
    /// opening) of the wall.
    pub foot: Vec3,
    /// How far the door sits behind the wall's surface; negative: in front.
    pub recess: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Survey {
    pub form: Form,
    pub space: Space,
    /// Direction out of the door, degrees as everywhere (0 = north, 90 = west).
    pub heading: f32,
    /// Height of the ground in front of the door, when there is any.
    pub floor_outside: Option<f32>,
    pub outline: Option<Outline>,
    /// The instance index of a [`Form::SeparateLeaf`].
    pub leaf: Option<usize>,
    /// Free distance straight in from behind the door; `None`: no end found.
    pub free_depth: Option<f32>,
    /// Where the look around was made from.
    pub probe: Option<Vec3>,
    /// Share of the directions from `probe` that meet a surface, 0 to 1. The
    /// doorway itself does not count.
    pub enclosed: f32,
    /// Share of those surfaces that face the probe, 0 to 1.
    pub facing: f32,
    /// Floor and ceiling height at the probe.
    pub floor_inside: Option<f32>,
    pub ceiling: Option<f32>,
    /// Width (along the wall) and depth of the space at the probe's height.
    pub room: Option<[f32; 2]>,
    /// Volume seen from the probe, m3, when the space is enclosed. Corners
    /// hidden from the probe are missing from it.
    pub volume: Option<f32>,
    /// Instances standing inside.
    pub objects: Vec<usize>,
}

impl Survey {
    fn nothing(heading: f32) -> Survey {
        Survey {
            form: Form::NoData,
            space: Space::NoData,
            heading,
            floor_outside: None,
            outline: None,
            leaf: None,
            free_depth: None,
            probe: None,
            enclosed: 0.0,
            facing: 0.0,
            floor_inside: None,
            ceiling: None,
            room: None,
            volume: None,
            objects: Vec::new(),
        }
    }

    /// Step from the ground outside up to the floor inside.
    pub fn step(&self) -> Option<f32> {
        Some(self.floor_inside? - self.floor_outside?)
    }

    pub fn headroom(&self) -> Option<f32> {
        Some(self.ceiling? - self.floor_inside?)
    }
}

/// A person's chest: where to look from when there is no better height.
const CHEST: f32 = 1.1;
/// The grid's rays start this far in front of the door.
const STAND_OFF: f32 = 0.6;
/// Deeper than this behind the wall is a hole, not a panel.
const HOLE: f32 = 0.45;
/// Wall and door together are at most this thick.
const THROUGH: f32 = 0.4;
/// At least this much free depth to stand in.
const STANDING_ROOM: f32 = 0.7;
const ENCLOSED: f32 = 0.9;
/// Directions looked in from behind the door.
const LOOKS: usize = 384;

/// The heading (out of the wall) of a surface hit from outside: the side of the
/// wall `from` is on. `None` for a floor or ceiling.
pub fn wall_heading(normal: Vec3, from_direction: Vec3) -> Option<f32> {
    let flat = Vec3::new(normal.x, normal.y, 0.0);
    if flat.length() < 0.5 {
        return None;
    }
    let n = if normal.dot(from_direction) > 0.0 { -flat } else { flat };
    Some(crate::camera::wrap_degrees((-n.x).atan2(n.y).to_degrees()))
}

/// Triangles within `radius` metres of the door are enough for a survey with
/// the default [`Params`]; a much bigger hall needs more.
pub const RADIUS: f32 = 45.0;

/// [`survey`] over scene instances: builds the hierarchy around the door first.
pub fn survey_instances(instances: &[MeshInstance], at: [f32; 3], heading: f32, params: Params) -> Survey {
    survey(&Bvh::build_near(instances, at, RADIUS), at, heading, params)
}

/// Looks at the door at `at` (a point on it or on the wall, at any height a
/// person can reach), seen from the side `heading` points to.
pub fn survey(world: &Bvh, at: [f32; 3], heading: f32, params: Params) -> Survey {
    let mut s = Survey::nothing(heading);
    if world.is_empty() || !at.iter().all(|v| v.is_finite()) {
        return s;
    }
    let at = Vec3::from(at);
    let out = heading_forward(heading);
    let inward = -out;
    let up = Vec3::Z;
    let right = inward.cross(up);
    let down = -up;

    // The ground in front of the door.
    let front = at + out * 0.5;
    s.floor_outside = world.cast(&Ray { origin: front + up * 0.2, dir: down }, 0.0, 6.0).map(|h| h.point.z);
    let base = s.floor_outside.unwrap_or(at.z - CHEST);

    // ---- the wall, as depths behind the plane through `at`
    let cell = params.cell.clamp(0.02, 0.5);
    let cols = (2.0 * params.half_width / cell).round().clamp(3.0, 400.0) as usize;
    let rows = (params.height / cell).round().clamp(3.0, 400.0) as usize;
    let u_of = |i: usize| (i as f32 + 0.5 - cols as f32 * 0.5) * cell;
    let v_of = |j: usize| (j as f32 + 0.5) * cell;
    let mut depth: Vec<Option<f32>> = Vec::with_capacity(cols * rows);
    let mut owner: Vec<usize> = Vec::with_capacity(cols * rows);
    for j in 0..rows {
        for i in 0..cols {
            let o = at + out * STAND_OFF + right * u_of(i);
            let o = Vec3::new(o.x, o.y, base + v_of(j));
            let h = world.cast(&Ray { origin: o, dir: inward }, 0.0, STAND_OFF + params.reach);
            depth.push(h.map(|h| h.distance - STAND_OFF));
            owner.push(h.map_or(usize::MAX, |h| h.instance));
        }
    }
    let near = depth.iter().flatten().filter(|d| **d < HOLE).count();
    if depth.iter().all(Option::is_none) {
        return s;
    }

    // ---- what the middle belongs to
    let ci = cols / 2;
    let cj = (((at.z - base) / cell) as isize).clamp(0, rows as isize - 1) as usize;
    let centre = cj * cols + ci;
    let is_hole = |k: usize| depth[k].is_none_or(|d| d >= HOLE);
    let object = |n: usize| world.instance(n).map(|b| b.object);
    let leaf_at = |k: usize| Some(owner[k]).filter(|&n| !is_hole(k) && object(n).and_then(|o| world.upright(o)).is_some_and(leaf_shaped));
    // Between the bars of a gate there is a hole: its bars are close by.
    let bars = (0.3 / cell) as isize;
    let beside = || (1..=bars).flat_map(|d| [-d, d]).find_map(|d| leaf_at(cj * cols + (ci as isize + d).clamp(0, cols as isize - 1) as usize));
    let separate = leaf_at(centre).or_else(|| is_hole(centre).then(beside).flatten());
    let hole = is_hole(centre) && separate.is_none();
    let region = match separate.and_then(object) {
        Some(o) => Region::of(cols, rows, |k| object(owner[k]) == Some(o) && !is_hole(k)),
        None if hole => flood(cols, rows, centre, is_hole),
        None => flood(cols, rows, centre, |k| depth[k].zip(depth[centre]).is_some_and(|(d, c)| (d - c).abs() <= 0.03)),
    };
    let wall_cells: Vec<f32> = (0..depth.len()).filter(|&k| !region.inside[k]).filter_map(|k| depth[k]).filter(|d| *d < HOLE).collect();
    let wall = most_common(&wall_cells, 0.02);

    let surface = if hole {
        wall.unwrap_or(0.0)
    } else if is_hole(centre) {
        let bars: Vec<f32> = (0..depth.len()).filter(|&k| region.inside[k]).filter_map(|k| depth[k]).collect();
        most_common(&bars, 0.02).unwrap_or(0.0)
    } else {
        depth[centre].unwrap_or(0.0)
    };
    let (i0, i1, j0, j1) = region.bounds;
    let (width, height) = ((i1 - i0 + 1) as f32 * cell, (j1 - j0 + 1) as f32 * cell);
    let sill = j0 as f32 * cell;
    let mid = at + right * ((u_of(i0) + u_of(i1)) * 0.5) + inward * surface;
    let outline = Outline { width, height, sill, foot: Vec3::new(mid.x, mid.y, base + sill), recess: wall.map_or(0.0, |w| surface - w) };
    let cut_off = i0 == 0 || i1 + 1 == cols || j1 + 1 == rows;
    // Bars do not fill their outline; an object is whole without that.
    let full = separate.is_some() || region.count as f32 / ((i1 - i0 + 1) * (j1 - j0 + 1)) as f32 > 0.7;
    let door_sized = (0.55..=2.8).contains(&width) && (1.7..=3.4).contains(&height);
    s.form = if near == 0 || (hole && wall.is_none()) {
        Form::OpenArea
    } else if cut_off || !full {
        if hole && !cut_off {
            Form::OpenArea
        } else if hole {
            Form::WideOpening
        } else {
            Form::PlainSurface
        }
    } else if sill > 0.4 && !(door_sized && floor_behind(world, outline, inward, wall)) {
        Form::Window
    } else if door_sized {
        match (hole, separate) {
            (true, _) => Form::OpenDoorway,
            (_, Some(n)) => {
                s.leaf = Some(n);
                Form::SeparateLeaf
            }
            _ => Form::EmbeddedLeaf,
        }
    } else if width > 2.8 && height >= 1.7 {
        Form::WideOpening
    } else {
        Form::PlainSurface
    };
    if !matches!(s.form, Form::PlainSurface | Form::OpenArea) && !cut_off {
        s.outline = Some(outline);
    }
    if s.form == Form::OpenArea {
        // Nothing to go through: there is no "behind".
        return s;
    }

    // ---- behind it
    let eye_z = match s.outline {
        Some(o) => base + o.sill + (o.height * 0.5).min(CHEST),
        None => base + CHEST,
    };
    let through = match s.outline {
        Some(o) => o.foot,
        None => at + inward * surface,
    };
    let start = Vec3::new(through.x, through.y, eye_z) + out * 0.02;
    let in_ray = Ray { origin: start, dir: inward };
    // The far side of the door and wall: the last surface within THROUGH.
    let mut behind = 0.0;
    let mut next = world.cast(&in_ray, 0.0, params.reach);
    while let Some(h) = next.filter(|h| h.distance <= THROUGH) {
        behind = h.distance;
        next = world.cast(&in_ray, h.distance + 1e-3, params.reach);
    }
    s.free_depth = next.map(|h| h.distance - behind);
    if s.free_depth.is_some_and(|d| d < STANDING_ROOM) {
        s.space = Space::Obstructed;
        return s;
    }
    let probe = in_ray.at(behind + s.free_depth.map_or(1.2, |d| (d * 0.5).min(1.2)));
    s.probe = Some(probe);

    let in_doorway = |dir: Vec3| -> bool {
        let Some(o) = s.outline.filter(|_| hole) else { return false };
        let toward = dir.dot(out);
        if toward <= 1e-3 {
            return false;
        }
        let p = probe + dir * ((o.foot - probe).dot(out) / toward);
        (p - o.foot).dot(right).abs() <= o.width * 0.5 + cell && p.z >= o.foot.z - cell && p.z <= o.foot.z + o.height + cell
    };
    let (mut looked, mut met, mut facing, mut met_inside, mut cubes) = (0usize, 0usize, 0usize, 0usize, 0.0f64);
    // The same for level and upward directions: a shell has walls and a roof but
    // usually no floor, which nobody sees from outside.
    let (mut looked_up, mut met_up) = (0usize, 0usize);
    for n in 0..LOOKS {
        let dir = sphere(n, LOOKS);
        if in_doorway(dir) {
            continue;
        }
        looked += 1;
        let upward = dir.z > 0.0;
        looked_up += upward as usize;
        if let Some(h) = world.cast(&Ray { origin: probe, dir }, 0.0, params.reach) {
            met += 1;
            met_up += upward as usize;
            facing += h.front as usize;
            cubes += (h.distance as f64).powi(3);
            // Deeper in than the wall with the door, and not the ground.
            if (h.point - through).dot(inward) > THROUGH + 0.2 && h.normal.z.abs() < 0.7 {
                met_inside += 1;
            }
        }
    }
    s.enclosed = met as f32 / looked.max(1) as f32;
    s.facing = facing as f32 / met.max(1) as f32;
    let look = |dir: Vec3| world.cast(&Ray { origin: probe, dir }, 0.0, params.reach);
    s.floor_inside = look(down).map(|h| h.point.z);
    s.ceiling = look(up).map(|h| h.point.z);

    if met_inside == 0 {
        s.space = Space::NoData;
        return s;
    }
    if s.enclosed < ENCLOSED {
        let roofed = met_up as f32 / looked_up.max(1) as f32 >= ENCLOSED;
        s.space = if roofed && s.facing < 0.5 { Space::HollowShell } else { Space::NotEnclosed };
        return s;
    }
    s.volume = Some((4.0 / 3.0 * std::f64::consts::PI * cubes / met as f64) as f32);
    let (left_wall, right_wall, far_wall) = (look(-right), look(right), look(inward));
    if let (Some(l), Some(r)) = (left_wall, right_wall) {
        s.room = Some([l.distance + r.distance, probe_depth(far_wall.map(|h| h.distance), (probe - through).dot(inward) - behind)]);
        let (zlo, zhi) = (s.floor_inside.unwrap_or(base) - 0.3, s.ceiling.unwrap_or(base + 4.0) + 0.1);
        for (n, b) in world.instances() {
            if s.leaf.is_some_and(|l| object(l) == Some(b.object)) {
                continue;
            }
            let (c, size) = ((b.lo + b.hi) * 0.5, b.hi - b.lo);
            let d = c - probe;
            let inside = d.dot(right) < r.distance
                && d.dot(right) > -l.distance
                && d.dot(inward) < far_wall.map_or(params.reach, |h| h.distance)
                && (c - through).dot(inward) > behind
                && c.z > zlo
                && c.z < zhi;
            if inside && size.x.max(size.y).max(size.z) < 4.0 {
                s.objects.push(n);
            }
        }
    }
    s.space = if s.facing < 0.5 {
        Space::HollowShell
    } else if s.objects.is_empty() {
        Space::Empty
    } else {
        Space::Furnished
    };
    s
}

/// Is there a floor behind the opening, level with its lower edge? Then it is a
/// door however high it is above the ground outside.
fn floor_behind(world: &Bvh, o: Outline, inward: Vec3, wall: Option<f32>) -> bool {
    // From behind the wall and the door, whichever is deeper.
    let deep = THROUGH - if wall.is_some() { o.recess.min(0.0) } else { 0.0 };
    let from = o.foot + inward * (deep + 0.2) + Vec3::Z * 0.5;
    world.cast(&Ray { origin: from, dir: -Vec3::Z }, 0.0, 1.0).is_some_and(|h| (h.point.z - o.foot.z).abs() <= 0.25)
}

/// Depth of the room: from behind the door to the far wall.
fn probe_depth(ahead: Option<f32>, back: f32) -> f32 {
    ahead.unwrap_or(0.0) + back.max(0.0)
}

/// Width, height and thickness of a door leaf, or of two in one.
fn leaf_shaped([wide, high, thick]: [f32; 3]) -> bool {
    (1.7..=3.4).contains(&high) && (0.5..=2.8).contains(&wide) && thick <= 0.5
}

struct Region {
    inside: Vec<bool>,
    /// First and last column, first and last row.
    bounds: (usize, usize, usize, usize),
    count: usize,
}

impl Region {
    /// Every member, connected or not.
    fn of(cols: usize, rows: usize, member: impl Fn(usize) -> bool) -> Region {
        let inside: Vec<bool> = (0..cols * rows).map(member).collect();
        let mut b = (cols, 0, rows, 0);
        let mut count = 0;
        for k in (0..inside.len()).filter(|&k| inside[k]) {
            let (i, j) = (k % cols, k / cols);
            b = (b.0.min(i), b.1.max(i), b.2.min(j), b.3.max(j));
            count += 1;
        }
        Region { inside, bounds: if count == 0 { (0, 0, 0, 0) } else { b }, count }
    }
}

fn flood(cols: usize, rows: usize, from: usize, member: impl Fn(usize) -> bool) -> Region {
    let mut inside = vec![false; cols * rows];
    let (ci, cj) = (from % cols, from / cols);
    let mut b = (ci, ci, cj, cj);
    let mut count = 0;
    let mut stack = vec![from];
    inside[from] = true;
    while let Some(k) = stack.pop() {
        count += 1;
        let (i, j) = (k % cols, k / cols);
        b = (b.0.min(i), b.1.max(i), b.2.min(j), b.3.max(j));
        let mut visit = |n: usize| {
            if !inside[n] && member(n) {
                inside[n] = true;
                stack.push(n);
            }
        };
        if i > 0 {
            visit(k - 1);
        }
        if i + 1 < cols {
            visit(k + 1);
        }
        if j > 0 {
            visit(k - cols);
        }
        if j + 1 < rows {
            visit(k + cols);
        }
    }
    Region { inside, bounds: b, count }
}

/// The middle of the fullest `bucket`-wide bucket.
fn most_common(values: &[f32], bucket: f32) -> Option<f32> {
    let mut counts = std::collections::BTreeMap::new();
    for v in values {
        *counts.entry((v / bucket).round() as i32).or_insert(0usize) += 1;
    }
    let (&k, _) = counts.iter().max_by_key(|(k, n)| (**n, -k.abs()))?;
    Some(k as f32 * bucket)
}

/// Direction `n` of `of` spread evenly over a sphere (Fibonacci spiral).
fn sphere(n: usize, of: usize) -> Vec3 {
    let z = 1.0 - 2.0 * (n as f32 + 0.5) / of as f32;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let a = n as f32 * 2.399_963_2;
    Vec3::new(r * a.cos(), r * a.sin(), z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::{House, Leaf, DOOR};

    /// South of the house, looking at the door.
    const SOUTH: f32 = 180.0;

    fn look(h: House) -> Survey {
        survey_instances(&h.instances(), [0.1, 0.0, 1.0], SOUTH, Params::default())
    }

    fn close(a: f32, b: f32, by: f32) -> bool {
        (a - b).abs() <= by
    }

    #[test]
    fn an_open_doorway_is_measured() {
        let s = look(House::default());
        assert_eq!((s.form, s.space), (Form::OpenDoorway, Space::Empty), "{s:?}");
        let o = s.outline.unwrap();
        assert!(close(o.width, 1.0, 0.101) && close(o.height, 2.1, 0.101), "{o:?}");
        assert!(close(o.foot.x, 0.0, 0.06) && close(o.foot.y, 0.0, 0.02) && close(o.sill, 0.0, 0.01));
        assert_eq!(s.floor_outside, Some(0.0));
        assert!(close(s.step().unwrap(), 0.0, 1e-3) && close(s.headroom().unwrap(), 2.9, 1e-2));
        // Inside: 7.6 by 5.6 by 2.9 m.
        let [w, d] = s.room.unwrap();
        assert!(close(w, 7.6, 0.05) && d > 5.0 && d < 6.0, "{w} {d}");
        assert!(s.enclosed > 0.97 && s.facing > 0.97);
        let v = s.volume.unwrap();
        assert!(v > 60.0 && v < 170.0, "{v}");
    }

    #[test]
    fn a_leaf_of_its_own_is_told_from_one_in_the_wall() {
        let own = look(House { leaf: Leaf::Object, ..House::default() });
        assert_eq!((own.form, own.space), (Form::SeparateLeaf, Space::Empty), "{own:?}");
        let scene = House { leaf: Leaf::Object, ..House::default() }.instances();
        assert_eq!(scene[own.leaf.unwrap()].id, DOOR);
        assert!(close(own.outline.unwrap().recess, 0.08, 0.02));

        let wall = look(House { leaf: Leaf::Embedded, ..House::default() });
        assert_eq!((wall.form, wall.leaf), (Form::EmbeddedLeaf, None), "{wall:?}");
        assert!(close(wall.outline.unwrap().width, 1.0, 0.101));
        assert_eq!(wall.space, Space::Empty, "the room behind is still seen");
    }

    /// The same house with every mesh placed by a basis, as the world's are.
    fn placed(leaf: Leaf) -> Vec<MeshInstance> {
        let mut all = House { leaf, ..House::default() }.instances();
        all.iter_mut().for_each(|i| i.basis = Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]));
        all
    }

    #[test]
    fn a_pane_in_a_leaf_is_measured_with_its_frame() {
        let mut scene = placed(Leaf::Object);
        let door = scene.iter().position(|i| i.id == DOOR).unwrap();
        // The door stands at a place of its own; its glass is a second part of it.
        let mut frame = scene.remove(door);
        frame.offset[2] += 0.0005;
        let mut pane = frame.clone();
        pane.id = DOOR + 1000;
        let mut d = (*frame.data).clone();
        for p in &mut d.positions {
            *p = [p[0] * 0.7, p[1] - 0.01, p[2] * 0.8 + 0.2];
        }
        pane.data = std::sync::Arc::new(d);
        scene.extend([frame, pane]);
        let s = survey_instances(&scene, [0.1, 0.0, 1.0], SOUTH, Params::default());
        assert_eq!(s.form, Form::SeparateLeaf, "{s:?}");
        assert!(close(s.outline.unwrap().width, 1.0, 0.101) && s.outline.unwrap().sill < 0.06, "{s:?}");
        assert!(s.objects.is_empty(), "the door's other part is not furniture");
    }

    /// A leaf of five upright bars and a rail, one object.
    #[test]
    fn a_gate_of_bars_is_one_door() {
        let mut scene = placed(Leaf::Object);
        let door = scene.iter().position(|i| i.id == DOOR).unwrap();
        let leaf = scene.remove(door);
        for n in 0..6 {
            let mut bar = leaf.clone();
            bar.offset[2] += 0.0005;
            bar.id = DOOR + 100 + n;
            let mut d = (*bar.data).clone();
            for p in &mut d.positions {
                *p = if n < 5 { [p[0] * 0.04 - 0.46 + n as f32 * 0.23, p[1], p[2]] } else { [p[0], p[1], p[2] * 0.03] };
            }
            bar.data = std::sync::Arc::new(d);
            scene.push(bar);
        }
        // The middle bar is in the way of a ray through the middle: look beside it.
        let s = survey_instances(&scene, [0.12, 0.0, 1.0], SOUTH, Params::default());
        assert_eq!(s.form, Form::SeparateLeaf, "{s:?}");
        let o = s.outline.unwrap();
        assert!(close(o.width, 1.0, 0.11) && close(o.height, 2.1, 0.11) && close(o.recess, 0.08, 0.03), "{o:?}");
        assert_eq!(s.space, Space::Empty, "{s:?}");
    }

    #[test]
    fn a_door_to_a_raised_floor_is_not_a_window() {
        let high = |floor: bool| {
            let mut h = House { sill: 0.9, door: [1.0, 2.0], height: 3.4, leaf: Leaf::Object, ..House::default() }.instances();
            if floor {
                let mut slab = h[0].clone();
                slab.id = 77_000;
                slab.data = std::sync::Arc::new(crate::scene::MeshData {
                    positions: vec![[-3.5, 0.2, 0.9], [3.5, 0.2, 0.9], [3.5, 5.5, 0.9], [-3.5, 5.5, 0.9]],
                    normals: vec![[0.0, 0.0, 1.0]; 4],
                    indices: vec![0, 1, 2, 0, 2, 3],
                    ..Default::default()
                });
                h.push(slab);
            }
            survey_instances(&h, [0.1, 0.0, 1.6], SOUTH, Params::default())
        };
        assert_eq!(high(false).form, Form::Window);
        let s = high(true);
        assert_eq!(s.form, Form::SeparateLeaf, "{s:?}");
        assert!(close(s.step().unwrap(), 0.9, 0.02), "{s:?}");
    }

    #[test]
    fn a_door_that_is_a_part_of_the_houses_model_cannot_move() {
        // Its own mesh, for its own material, but placed with the house.
        let s = survey_instances(&placed(Leaf::Object), [0.1, 0.0, 1.0], SOUTH, Params::default());
        assert_eq!((s.form, s.leaf), (Form::EmbeddedLeaf, None), "{s:?}");
    }

    #[test]
    fn a_wall_without_an_outline_is_not_called_a_door() {
        let s = look(House { leaf: Leaf::Flat, ..House::default() });
        assert_eq!(s.form, Form::PlainSurface);
        assert!(s.outline.is_none());
        assert_eq!(s.space, Space::Empty, "{s:?}");
    }

    #[test]
    fn windows_and_gates_are_not_doors() {
        let w = look(House { sill: 0.9, door: [1.2, 1.2], leaf: Leaf::Embedded, ..House::default() });
        assert_eq!(w.form, Form::Window, "{w:?}");
        let g = look(House { door: [4.0, 2.6], leaf: Leaf::Embedded, ..House::default() });
        assert_eq!(g.form, Form::WideOpening, "{g:?}");
    }

    #[test]
    fn furniture_makes_a_room_furnished() {
        let s = look(House { furniture: 3, leaf: Leaf::Object, ..House::default() });
        assert_eq!((s.space, s.objects.len()), (Space::Furnished, 3), "{s:?}");
    }

    #[test]
    fn a_shell_is_not_an_interior() {
        let s = look(House { interior: false, leaf: Leaf::Embedded, ..House::default() });
        assert_eq!(s.space, Space::HollowShell, "{s:?}");
        assert!(s.facing < 0.2);
    }

    #[test]
    fn solid_right_behind_is_obstructed() {
        let s = look(House { block_behind: 0.5, leaf: Leaf::Object, ..House::default() });
        assert_eq!(s.space, Space::Obstructed, "{s:?}");
        assert!(s.free_depth.unwrap() < 0.7);
    }

    #[test]
    fn missing_data_is_never_empty() {
        let s = look(House { front_only: true, leaf: Leaf::Embedded, ..House::default() });
        assert_eq!(s.space, Space::NoData, "{s:?}");
        let far = survey_instances(&House::default().instances(), [500.0, 0.0, 1.0], SOUTH, Params::default());
        assert_eq!((far.form, far.space), (Form::NoData, Space::NoData));
        let none = survey_instances(&[], [0.0; 3], 0.0, Params::default());
        assert_eq!((none.form, none.space), (Form::NoData, Space::NoData));
        let bad = survey_instances(&House::default().instances(), [f32::NAN, 0.0, 0.0], 0.0, Params::default());
        assert_eq!(bad.form, Form::NoData);
    }

    #[test]
    fn it_works_in_any_direction_and_place() {
        for turn in [30.0f32, 90.0, 217.0] {
            let mut scene = House { leaf: Leaf::Object, furniture: 2, ..House::default() }.instances();
            let moved = Vec3::new(-1280.0, 970.0, 12.0);
            for i in &mut scene {
                i.heading = turn;
                i.offset = moved.to_array();
            }
            let at = Vec3::new(0.1, 0.0, 1.0).rotated_z(turn) + moved;
            let s = survey_instances(&scene, at.to_array(), SOUTH + turn, Params::default());
            assert_eq!((s.form, s.space, s.objects.len()), (Form::SeparateLeaf, Space::Furnished, 2), "{turn}: {s:?}");
        }
    }

    #[test]
    fn the_heading_comes_from_the_side_one_looks_from() {
        let south_wall = Vec3::new(0.0, -1.0, 0.0);
        let looking_north = Vec3::new(0.0, 1.0, 0.0);
        assert!(close(wall_heading(south_wall, looking_north).unwrap().abs(), 180.0, 1e-3));
        // A wall wound the other way round gives the same answer.
        assert!(close(wall_heading(-south_wall, looking_north).unwrap().abs(), 180.0, 1e-3));
        let west = wall_heading(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        assert!(close(west, 90.0, 1e-3), "{west}");
        assert!(wall_heading(Vec3::Z, looking_north).is_none());
    }
}

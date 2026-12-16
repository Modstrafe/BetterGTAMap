//! The brakes of one wheel as triangles, made from the numbers of a kit.
//!
//! All of it is this project's own: nothing is taken from the game, from a
//! maker of brakes or from a library of models, and no mark or name is on it.
//!
//! The wheel's middle is the origin and its axle the x axis; +x points out of
//! the vehicle, +y ahead and +z up. Metres. What turns with the wheel (disc,
//! hat, hub) and what does not (caliper, pads, bracket) are separate parts, so
//! the wheel's turn goes on the first only.

use super::{Corner, Kit, Style, Surface};
use eframe::egui::Color32;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};
use vodka_view3d::scene::TextureData;
use vodka_view3d::{MeshData, MeshInstance, Vec3};

/// Levels of detail: near, some metres away, and across the street.
pub const LODS: usize = 3;
/// The most triangles of one wheel's brakes at each level.
pub const BUDGET: [usize; LODS] = [13_000, 5_000, 400];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Material {
    /// What the pads touch. It has the texture.
    Disc,
    Hat,
    Caliper,
    Pads,
    Steel,
}

pub struct Part {
    pub material: Material,
    /// Turns with the wheel.
    pub spins: bool,
    pub mesh: MeshData,
}

pub fn triangles(parts: &[Part]) -> usize {
    parts.iter().map(|p| p.mesh.indices.len() / 3).sum()
}

/// The colour of a material, and how metallic and how rough it is.
pub fn finish(kit: &Kit, m: Material) -> ([u8; 3], f32, f32) {
    match m {
        Material::Disc if matches!(kit.look.surface, Surface::Ceramic | Surface::Carbon) => ([255; 3], 0.0, 0.5),
        Material::Disc => ([255; 3], 0.9, 0.32),
        Material::Hat => match kit.look.surface {
            Surface::Plain | Surface::Drilled | Surface::DrilledSlotted => ([104, 100, 97], 0.7, 0.65),
            // Coated against rust.
            Surface::Dimpled => ([150, 152, 154], 0.6, 0.6),
            Surface::Slotted | Surface::Hooked => ([62, 64, 70], 0.8, 0.45),
            // Titanium.
            Surface::Carbon => ([138, 128, 116], 0.9, 0.35),
            _ => ([168, 171, 176], 0.9, 0.4),
        },
        Material::Caliper => (kit.look.caliper_rgb, if kit.look.surface == Surface::Skeleton { 0.9 } else { 0.1 }, 0.35),
        Material::Pads => ([46, 43, 41], 0.0, 0.9),
        Material::Steel => ([140, 142, 146], 0.9, 0.4),
    }
}

// ---- triangles ----------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Corner3 {
    p: Vec3,
    shade: f32,
}

#[derive(Default)]
struct Soup(Vec<[Corner3; 3]>);

/// The point at `r` from the axle and `a` round it, counted from ahead upwards.
fn polar(x: f32, r: f32, a: f32) -> Vec3 {
    Vec3::new(x, r * a.cos(), r * a.sin())
}

impl Soup {
    /// A triangle that faces `out`.
    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, out: Vec3, shade: f32) {
        let n = (b - a).cross(c - a);
        if n.length() < 1e-10 {
            return;
        }
        let k = |p| Corner3 { p, shade };
        self.0.push(if n.dot(out) >= 0.0 { [k(a), k(b), k(c)] } else { [k(a), k(c), k(b)] });
    }

    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, out: Vec3, shade: f32) {
        self.tri(a, b, c, out, shade);
        self.tri(a, c, d, out, shade);
    }

    /// Fill between two closed loops in a plane, each in order of its angle.
    fn between(&mut self, outer: &[(f32, Vec3)], inner: &[(f32, Vec3)], out: Vec3, shade: f32) {
        let (n, m) = (outer.len(), inner.len());
        let angle = |l: &[(f32, Vec3)], i: usize| l[i % l.len()].0 + TAU * (i / l.len()) as f32;
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            let (o, k) = (outer[i % n].1, inner[j % m].1);
            let go_outer = j >= m || (i < n && angle(outer, i + 1) + angle(outer, i) <= angle(inner, j + 1) + angle(inner, j));
            if go_outer {
                i += 1;
                self.tri(o, outer[i % n].1, k, out, shade);
            } else {
                j += 1;
                self.tri(o, inner[j % m].1, k, out, shade);
            }
        }
    }

    /// A round bar from `a` to `b` with both ends closed.
    fn bar(&mut self, a: Vec3, b: Vec3, radius: f32, sides: usize) {
        let axis = (b - a).normalized();
        let side = if axis.x.abs() > 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::X };
        let u = axis.cross(side).normalized();
        let v = axis.cross(u);
        let at = |i: usize| {
            let t = TAU * i as f32 / sides as f32;
            u * (radius * t.cos()) + v * (radius * t.sin())
        };
        for i in 0..sides {
            let (p, q) = (at(i), at(i + 1));
            self.quad(a + p, a + q, b + q, b + p, p + q, 1.0);
            self.tri(a, a + p, a + q, axis * -1.0, 1.0);
            self.tri(b, b + p, b + q, axis, 1.0);
        }
    }

    /// A ring with this cross-section: (x, radius) in order round it, closed.
    fn ring(&mut self, section: &[(f32, f32)], sides: usize) {
        let sense = winding(section);
        for k in 0..section.len() {
            let (p, q) = (section[k], section[(k + 1) % section.len()]);
            for i in 0..sides {
                let (a, b) = (TAU * i as f32 / sides as f32, TAU * (i + 1) as f32 / sides as f32);
                // Outwards of an edge of the section, by the way it goes round.
                let n = ((q.1 - p.1) * sense, (p.0 - q.0) * sense);
                let m = (a + b) * 0.5;
                let out = Vec3::new(n.0, n.1 * m.cos(), n.1 * m.sin());
                self.quad(polar(p.0, p.1, a), polar(q.0, q.1, a), polar(q.0, q.1, b), polar(p.0, p.1, b), out, 1.0);
            }
        }
    }

    /// A body along an arc round the axle: its cross-section (x, radius) at
    /// each of the angles, all with as many points. Both ends are closed.
    fn arc(&mut self, stations: &[(f32, Vec<(f32, f32)>)], shade: f32) {
        for w in stations.windows(2) {
            let ((a, s), (b, t)) = (&w[0], &w[1]);
            let sense = winding(s);
            let m = (a + b) * 0.5;
            for k in 0..s.len() {
                let l = (k + 1) % s.len();
                let n = ((s[l].1 - s[k].1) * sense, (s[k].0 - s[l].0) * sense);
                let out = Vec3::new(n.0, n.1 * m.cos(), n.1 * m.sin());
                self.quad(polar(s[k].0, s[k].1, *a), polar(s[l].0, s[l].1, *a), polar(t[l].0, t[l].1, *b), polar(t[k].0, t[k].1, *b), out, shade);
            }
        }
        for (end, next) in [(0, 1), (stations.len() - 1, stations.len() - 2)] {
            let (a, s) = &stations[end];
            let ahead = (stations[next].0 - a).signum();
            let out = Vec3::new(0.0, a.sin(), -a.cos()) * ahead;
            for k in 1..s.len() - 1 {
                self.tri(polar(s[0].0, s[0].1, *a), polar(s[k].0, s[k].1, *a), polar(s[k + 1].0, s[k + 1].1, *a), out, shade);
            }
        }
    }

    /// As a mesh: edges sharper than 32 degrees stay sharp, the rest is round.
    fn mesh(&self, texture_radius: Option<f32>) -> MeshData {
        let key = |p: Vec3| [p.x, p.y, p.z].map(|v| (v * 20_000.0).round() as i32);
        let faces: Vec<Vec3> = self.0.iter().map(|t| (t[1].p - t[0].p).cross(t[2].p - t[0].p)).collect();
        let mut around: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
        for (i, t) in self.0.iter().enumerate() {
            for c in t {
                around.entry(key(c.p)).or_default().push(i);
            }
        }
        let mut m = MeshData::default();
        let mut known: HashMap<([i32; 3], [i32; 3], i32), u32> = HashMap::new();
        for (i, t) in self.0.iter().enumerate() {
            let own = faces[i].normalized();
            for c in t {
                let n = around[&key(c.p)].iter().map(|&j| faces[j]).filter(|f| f.normalized().dot(own) > 0.848).fold(Vec3::ZERO, |a, b| a + b).normalized();
                let id = (key(c.p), [n.x, n.y, n.z].map(|v| (v * 500.0).round() as i32), (c.shade * 100.0) as i32);
                let v = *known.entry(id).or_insert_with(|| {
                    m.positions.push(c.p.to_array());
                    m.normals.push(n.to_array());
                    m.colors.push([c.shade; 3]);
                    if let Some(r) = texture_radius {
                        m.uvs.push([0.5 + c.p.y / (2.0 * r), 0.5 - c.p.z / (2.0 * r)]);
                    }
                    m.positions.len() as u32 - 1
                });
                m.indices.push(v);
            }
        }
        m
    }
}

/// 1 when the section goes round so that (dr, -dx) points out of it, else -1.
fn winding(s: &[(f32, f32)]) -> f32 {
    let area: f32 = (0..s.len()).map(|i| (s[i], s[(i + 1) % s.len()])).map(|(p, q)| p.0 * q.1 - q.0 * p.1).sum();
    if area >= 0.0 {
        1.0
    } else {
        -1.0
    }
}

// ---- the disc -----------------------------------------------------------------------

/// How a face of the disc is divided.
struct Face {
    outer: f32,
    inner: f32,
    columns: usize,
    rows: usize,
    /// How far the columns lean from the inner edge to the outer one, radians.
    lean: f32,
    /// Which cells have one, by column and row; with slots the column counts from the slot.
    hole: Option<fn(usize, usize) -> bool>,
    hole_radius: f32,
    hole_sides: usize,
    /// A hole this deep has a floor; 0: it goes on into the disc.
    dimple: f32,
    slots: usize,
    /// The slots are short: one half of them outside, the other inside.
    hooks: bool,
}

const SLOT_WIDTH: f32 = 0.0045;
const SLOT_DEPTH: f32 = 0.0014;

impl Face {
    fn radius(&self, row: usize) -> f32 {
        let t = row as f32 / self.rows as f32;
        // With slots the first and the last row are narrow: the slots end there.
        let t = if self.slots == 0 { t } else if row == 0 { 0.0 } else if row == self.rows { 1.0 } else { 0.07 + 0.86 * (row - 1) as f32 / (self.rows - 2) as f32 };
        self.inner + (self.outer - self.inner) * t
    }

    fn angle(&self, column: usize, row: usize) -> f32 {
        let r = self.radius(row);
        let t = (r - self.inner) / (self.outer - self.inner);
        // A hook bends more and more on its way out.
        let lean = self.lean * if self.hooks { t * t * t } else { t };
        if self.slots == 0 {
            return TAU * column as f32 / self.columns as f32 + lean;
        }
        // The first column of each slot's share is the slot.
        let per = self.columns / self.slots;
        let (slot, k) = (column / per, column % per);
        let width = SLOT_WIDTH / r;
        let share = TAU / self.slots as f32;
        let a = if k == 0 { 0.0 } else { width + (share - width) * (k - 1) as f32 / (per - 1) as f32 };
        share * slot as f32 + a + lean
    }

    fn at(&self, x: f32, column: usize, row: usize) -> Vec3 {
        polar(x, self.radius(row), self.angle(column, row))
    }

    /// A cell is part of a slot.
    fn slot(&self, column: usize, row: usize) -> bool {
        if self.slots == 0 || row == 0 || row + 1 >= self.rows {
            return false;
        }
        let per = self.columns / self.slots;
        let outside = (column / per) % 2 == 0;
        column % per == 0 && (!self.hooks || if outside { row >= self.rows / 2 } else { row <= self.rows / 2 })
    }

    /// The face at `x`, facing `side` (1 or -1); its holes go `deep` into it.
    fn draw(&self, s: &mut Soup, x: f32, side: f32, deep: f32, shade: f32) {
        let out = Vec3::X * side;
        for row in 0..self.rows {
            for c in 0..self.columns {
                let q = [(c, row), (c + 1, row), (c + 1, row + 1), (c, row + 1)].map(|(c, r)| self.at(x, c, r));
                if shade == 1.0 && self.slot(c, row) {
                    let down = out * -SLOT_DEPTH;
                    let f = q.map(|p| p + down);
                    s.quad(f[0], f[1], f[2], f[3], out, 0.3);
                    s.quad(q[0], q[3], f[3], f[0], q[1] - q[0], 0.45);
                    s.quad(q[1], q[2], f[2], f[1], q[0] - q[1], 0.45);
                    if !self.slot(c, row - 1) {
                        s.quad(q[0], q[1], f[1], f[0], q[3] - q[0], 0.45);
                    }
                    if !self.slot(c, row + 1) {
                        s.quad(q[3], q[2], f[2], f[3], q[0] - q[3], 0.45);
                    }
                    continue;
                }
                let k = if self.slots > 0 { c % (self.columns / self.slots) } else { c };
                if !self.hole.is_some_and(|h| h(k, row)) {
                    s.quad(q[0], q[1], q[2], q[3], out, shade);
                    continue;
                }
                let mid = (q[0] + q[1] + q[2] + q[3]) * 0.25;
                let a = mid.z.atan2(mid.y);
                let (up, along) = (polar(0.0, 1.0, a), polar(0.0, 1.0, a + PI / 2.0));
                let turn = |p: Vec3| (p - mid).dot(up).atan2((p - mid).dot(along));
                let mut corners: Vec<(f32, Vec3)> = q.iter().map(|p| (turn(*p), *p)).collect();
                corners.sort_by(|a, b| a.0.total_cmp(&b.0));
                let rim: Vec<(f32, Vec3)> = (0..self.hole_sides)
                    .map(|i| -PI + TAU * (i as f32 + 0.5) / self.hole_sides as f32)
                    .map(|t| (t, mid + along * (self.hole_radius * t.cos()) + up * (self.hole_radius * t.sin())))
                    .collect();
                s.between(&corners, &rim, out, shade);
                let deep = if self.dimple > 0.0 { self.dimple } else { deep };
                if self.dimple > 0.0 {
                    let floor = mid - out * deep;
                    for i in 0..rim.len() {
                        s.tri(floor, rim[i].1 - out * deep, rim[(i + 1) % rim.len()].1 - out * deep, out, 0.45);
                    }
                }
                if deep > 0.0 {
                    let down = out * -deep;
                    for i in 0..rim.len() {
                        let (p, n) = (rim[i].1, rim[(i + 1) % rim.len()].1);
                        s.quad(p, n, n + down, p + down, mid - (p + n) * 0.5, 0.35);
                    }
                }
            }
        }
    }

    /// The upright edge between `x0` and `x1` at the outer or the inner radius.
    fn edge(&self, s: &mut Soup, x0: f32, x1: f32, row: usize, shade: f32) {
        for c in 0..self.columns {
            let (a, b) = (self.at(0.0, c, row), self.at(0.0, c + 1, row));
            let out = if row == 0 { (a + b) * -1.0 } else { a + b };
            s.quad(a + Vec3::X * x0, b + Vec3::X * x0, b + Vec3::X * x1, a + Vec3::X * x1, out, shade);
        }
    }
}

fn face_of(kit: &Kit, outer: f32, inner: f32, lod: usize) -> Face {
    let plain = Face { outer, inner, columns: [60, 40, 16][lod], rows: 1, lean: 0.0, hole: None, hole_radius: 0.0, hole_sides: [8, 5, 3][lod], dimple: 0.0, slots: 0, hooks: false };
    if lod == 2 {
        return plain;
    }
    match kit.look.surface {
        Surface::Plain | Surface::Carbon => plain,
        Surface::Dimpled => Face { columns: [54, 30][lod], rows: kit.look.holes, lean: -0.14, hole: Some(|c, r| (c + 2 * r) % 3 == 0), hole_radius: 0.0046, dimple: 0.0012, ..plain },
        Surface::Drilled => Face { columns: 48, rows: kit.look.holes, lean: 0.18, hole: Some(|c, r| (c + r) % 3 == 0), hole_radius: 0.0042, ..plain },
        Surface::Slotted => Face { columns: kit.look.slots * [6, 4][lod], rows: [7, 5][lod], lean: -0.42, slots: kit.look.slots, ..plain },
        Surface::DrilledSlotted => Face { columns: kit.look.slots * [8, 6][lod], rows: 5, lean: -0.36, hole: Some(|k, r| k != 0 && (1..4).contains(&r) && (k + r) % 3 == 0), hole_radius: 0.0040, slots: kit.look.slots, ..plain },
        Surface::Hooked => Face { columns: kit.look.slots * 2 * [4, 3][lod], rows: [9, 5][lod], lean: -0.34, slots: kit.look.slots * 2, hooks: true, ..plain },
        Surface::Skeleton => Face { columns: 36, rows: kit.look.holes, lean: 0.12, hole: Some(|c, r| (c + r) % 2 == 0), hole_radius: (outer - inner) * 0.17, hole_sides: [12, 6][lod], ..plain },
        Surface::Ceramic => Face { columns: [60, 48][lod], rows: kit.look.holes, lean: -0.3, hole: Some(|c, r| (c + 2 * r) % 3 == 0), hole_radius: 0.0044, ..plain },
    }
}

/// Where the hat's mounting face is, from the middle of the disc.
const HAT: f32 = 0.040;
const HUB: f32 = 0.034;

fn disc(kit: &Kit, corner: &Corner, scale: f32, lod: usize) -> (Soup, Soup, Soup) {
    let (mut disc, mut hat, mut steel) = (Soup::default(), Soup::default(), Soup::default());
    let ro = corner.rotor.diameter_mm / 2000.0 * scale;
    let ri = ro - corner.rotor.face_mm / 1000.0 * scale;
    let half = corner.rotor.thickness_mm / 2000.0;
    let vented = corner.rotor.fill < 0.8;
    let wave = kit.look.wave_mm / 1000.0 * scale;
    // The pads' ring ends where the waves begin.
    let face = face_of(kit, ro - wave * 1.4 - 0.001, ri, lod);
    let plate = if vented { half * 0.62 } else { half };

    for side in [1.0, -1.0] {
        // Through a vented disc one sees into it, through a solid one past it.
        let deep = match (vented, lod) {
            (true, 0) => plate,
            (true, _) => 0.0,
            (false, _) => half,
        };
        face.draw(&mut disc, half * side, side, deep, 1.0);
        // From the ring to the edge: a chamfer, or the waves.
        let steps = if wave > 0.0 { [3, 2, 1][lod] } else { 1 };
        let n = face.columns * steps;
        let first = face.angle(0, face.rows);
        let rim = |i: usize| {
            let a = first + TAU * i as f32 / n as f32;
            (a, ro - wave * (0.5 - 0.5 * (a * 12.0).cos()).powi(2))
        };
        let edge = half * side - side * 0.001;
        let at = |i: usize, x: f32| polar(x, rim(i).1, rim(i).0);
        let outer: Vec<(f32, Vec3)> = (0..n).map(|i| (rim(i).0 - first, at(i, edge))).collect();
        let inner: Vec<(f32, Vec3)> = (0..face.columns).map(|c| (face.angle(c, face.rows) - first, face.at(half * side, c, face.rows))).collect();
        disc.between(&outer, &inner, Vec3::X * side, 1.0);
        let inside = if vented { (half - plate) * side } else { 0.0 };
        for i in 0..n {
            let mid = polar(0.0, 1.0, (rim(i).0 + rim(i + 1).0) * 0.5);
            disc.quad(at(i, edge), at(i + 1, edge), at(i + 1, inside), at(i, inside), mid, 0.9);
        }
        if lod < 2 {
            face.edge(&mut disc, half * side, inside, 0, 0.7);
        }
        if vented && lod == 0 {
            // The plates' inner sides, seen through the holes and the edge.
            let inner_side = Face { outer: ro, slots: 0, columns: if face.slots > 0 { 60 } else { face.columns }, rows: if face.slots > 0 { 1 } else { face.rows }, ..face_of(kit, ro, ri, 0) };
            inner_side.draw(&mut disc, inside, -side, 0.0, 0.3);
        }
    }
    if vented {
        let gap = half - plate;
        if lod == 0 {
            let curl = if matches!(kit.look.surface, Surface::Slotted | Surface::Hooked) { 0.5 } else { 0.0 };
            let steps = if curl == 0.0 { 1 } else { 4 };
            for v in 0..kit.look.vanes {
                let at = |k: usize, off: f32| {
                    let t = k as f32 / steps as f32;
                    let r = ri + 0.002 + (ro - ri - 0.005) * t;
                    (r, TAU * v as f32 / kit.look.vanes as f32 + curl * t + off / r)
                };
                for (off, way) in [(-0.0019, -1.0), (0.0019, 1.0)] {
                    for k in 0..steps {
                        let ((r0, a0), (r1, a1)) = (at(k, off), at(k + 1, off));
                        let out = polar(0.0, 1.0, (a0 + a1) * 0.5 + PI / 2.0) * way;
                        disc.quad(polar(-gap, r0, a0), polar(gap, r0, a0), polar(gap, r1, a1), polar(-gap, r1, a1), out, 0.45);
                    }
                }
                for k in [0, steps] {
                    let ((r, a), (_, b)) = (at(k, -0.0019), at(k, 0.0019));
                    let out = polar(0.0, if k == 0 { -1.0 } else { 1.0 }, a);
                    disc.quad(polar(-gap, r, a), polar(gap, r, a), polar(gap, r, b), polar(-gap, r, b), out, 0.55);
                }
            }
        } else {
            // A dark core where the vanes are.
            let n = face.columns;
            for (r, sign) in [(ro - 0.004, 1.0), (ri + 0.004, -1.0)].into_iter().take(LODS - lod) {
                for i in 0..n {
                    let (a, b) = (TAU * i as f32 / n as f32, TAU * (i + 1) as f32 / n as f32);
                    disc.quad(polar(-gap, r, a), polar(gap, r, a), polar(gap, r, b), polar(-gap, r, b), polar(0.0, sign, (a + b) * 0.5), 0.25);
                }
            }
            if lod == 1 && face.hole.is_some() {
                for side in [1.0, -1.0] {
                    let back = Face { hole: None, rows: 1, ..face_of(kit, ro - 0.002, ri + 0.002, 1) };
                    back.draw(&mut disc, gap * side, side, 0.0, 0.2);
                }
            }
        }
    }

    // The hat carries the disc on the hub.
    let sides = [48, 28, 12][lod];
    if lod == 2 {
        hat.ring(&[(0.0, ri + 0.002), (HAT, ri - 0.012), (HAT, 0.004), (0.0, 0.004)], sides);
        return (disc, hat, steel);
    }
    if kit.look.surface == Surface::Skeleton {
        hat.ring(&[(HAT, HUB), (HAT, 0.052), (HAT - 0.009, 0.052), (HAT - 0.009, HUB)], sides);
        const ARMS: usize = 6;
        for k in 0..ARMS {
            let a = TAU * k as f32 / ARMS as f32;
            let across = polar(0.0, 1.0, a + PI / 2.0);
            // Out along the mounting face, then in to the disc.
            let path = [(HAT - 0.0045, 0.050, 0.013), (HAT - 0.0045, ri * 0.62, 0.009), (0.0, ri - 0.001, 0.008), (0.0, ri + 0.004, 0.011)];
            let thick = 0.0035;
            for w in path.windows(2) {
                let ((x0, r0, w0), (x1, r1, w1)) = (w[0], w[1]);
                let (p, q) = (polar(x0, r0, a), polar(x1, r1, a));
                let n = (q - p).cross(across).normalized() * thick;
                let (c0, c1) = (across * w0, across * w1);
                for (off, out) in [(n, n), (n * -1.0, n * -1.0)] {
                    hat.quad(p + off - c0, p + off + c0, q + off + c1, q + off - c1, out, 1.0);
                }
                for way in [1.0, -1.0] {
                    hat.quad(p + c0 * way - n, p + c0 * way + n, q + c1 * way + n, q + c1 * way - n, across * way, 0.8);
                }
            }
        }
    } else {
        // Two-piece: the hat is smaller than the disc's hole and holds it by pins.
        let r = if kit.look.two_piece { ri - 0.010 } else { ri + 0.001 };
        let foot = if kit.look.two_piece { -0.004 } else { half - 0.004 };
        hat.ring(&[(foot, r), (HAT - 0.004, r - 0.006), (HAT, r - 0.011), (HAT, HUB), (HAT - 0.007, HUB), (HAT - 0.007, r - 0.016), (foot, r - 0.008)], sides);
    }
    if kit.look.two_piece {
        let n = match kit.look.surface {
            Surface::Slotted => 12,
            Surface::Hooked => 14,
            Surface::Ceramic => 10,
            Surface::Carbon => 16,
            _ => 6,
        };
        for k in 0..n {
            let a = TAU * k as f32 / n as f32;
            if kit.look.surface != Surface::Skeleton {
                let lug = |r: f32, w: f32| (r, w / r);
                let ((r0, w0), (r1, w1)) = (lug(ri - 0.013, 0.010), lug(ri - 0.0012, 0.007));
                let sect = |r: f32| (0.004, -0.004, r);
                let (x1, x0, _) = sect(0.0);
                let p = |x: f32, r: f32, w: f32| polar(x, r, a + w);
                for (x, way) in [(x1, 1.0), (x0, -1.0)] {
                    hat.quad(p(x, r0, -w0), p(x, r0, w0), p(x, r1, w1), p(x, r1, -w1), Vec3::X * way, 1.0);
                }
                for way in [1.0, -1.0] {
                    hat.quad(p(x0, r0, w0 * way), p(x1, r0, w0 * way), p(x1, r1, w1 * way), p(x0, r1, w1 * way), polar(0.0, way, a + PI / 2.0), 0.8);
                }
            }
            // Inside the pads, which reach almost to the ring's inner edge.
            let c = polar(0.0, ri - 0.0038, a);
            let long = half + 0.0016;
            steel.bar(c - Vec3::X * long, c + Vec3::X * long, 0.0046, [12, 6][lod]);
        }
    }
    // The hub's end and what the wheel is bolted to.
    steel.ring(&[(-0.02, 0.006), (-0.02, HUB), (HAT + 0.012, HUB - 0.002), (HAT + 0.014, HUB - 0.006), (HAT + 0.014, 0.006)], sides.min(28));
    steel.bar(Vec3::X * (HAT + 0.004), Vec3::X * (HAT + 0.0125), 0.02, [16, 8][lod]);
    for k in 0..5 {
        let c = polar(0.0, (HUB + 0.0115).min(ri - 0.03), TAU * (k as f32 + 0.5) / 5.0);
        steel.bar(c + Vec3::X * (HAT - 0.002), c + Vec3::X * (HAT + 0.026), 0.0062, [8, 5][lod]);
    }
    (disc, hat, steel)
}

// ---- the caliper --------------------------------------------------------------------

/// Where on the disc the caliper sits: behind the front axle, ahead of the rear.
fn seat(front: bool) -> f32 {
    if front {
        PI - 0.30
    } else {
        0.30
    }
}

fn caliper(corner: &Corner, front: bool, scale: f32, lod: usize) -> (Soup, Soup, Soup) {
    let (mut body, mut pads, mut steel) = (Soup::default(), Soup::default(), Soup::default());
    let c = &corner.caliper;
    let ro = corner.rotor.diameter_mm / 2000.0 * scale;
    let face = corner.rotor.face_mm / 1000.0 * scale;
    let half = corner.rotor.thickness_mm / 2000.0;
    let (top, low) = (ro + c.over_mm / 1000.0, ro - face * 0.84);
    let (near, far) = (half + 0.0125, c.width_mm / 2000.0);
    let mid = seat(front);
    let reach = c.arc_deg.to_radians() * 0.5;
    let pads_at = ro - face * 0.5;
    let bridge_low = ro + 0.0045;
    let sides = [20, 10, 6][lod];

    if lod == 2 {
        // One saddle over the edge of the disc, and nothing of what is in it.
        for way in [1.0, -1.0] {
            body.arc(&[mid - reach, mid, mid + reach].map(|a| (a, vec![(near * way, low), (far * way, low), (far * way, top - 0.008), (near * way, top)])), 1.0);
        }
        body.arc(&[mid - reach, mid, mid + reach].map(|a| (a, vec![(-near, bridge_low), (near, bridge_low), (near, top), (-near, top)])), 1.0);
        return (body, pads, steel);
    }

    // The pads: a steel plate with the lining on it, on both sides.
    let pad = reach * if c.style == Style::Sliding { 0.74 } else { 0.86 };
    let steps = [6, 2][lod];
    for way in [1.0, -1.0] {
        for (x0, x1, grow, soup) in [(half + 0.0007, half + 0.0075, 0.0, &mut pads), (half + 0.0075, half + 0.0122, 0.0015, &mut steel)] {
            let stations: Vec<_> = (0..=steps)
                .map(|k| mid + (pad + grow / ro) * (2.0 * k as f32 / steps as f32 - 1.0))
                .map(|a| (a, vec![(x0 * way, ro - face * 0.93), (x1 * way, ro - face * 0.93), (x1 * way, ro - 0.0015 + grow), (x0 * way, ro - 0.0015 + grow)]))
                .collect();
            soup.arc(&stations, 1.0);
        }
    }

    // One half of the body, from the pads outwards, between two angles.
    // `soft`: how much it gets smaller towards its ends; `bulge`: over each piston.
    let half_body = |s: &mut Soup, way: f32, from: f32, to: f32, far: f32, soft: f32, bulge: usize, n: usize| {
        let stations: Vec<_> = (0..=n)
            .map(|k| {
                let t = 2.0 * k as f32 / n as f32 - 1.0;
                let e = soft * (t.abs() - 0.55).max(0.0).powi(2) / 0.2;
                let b = if bulge == 0 { 0.0 } else { 0.0035 * (0.5 - 0.5 * ((t + 1.0) * PI * bulge as f32).cos()) };
                let (far, low, top) = (far - 0.016 * e + b - 0.0035, low + 0.018 * e, top - 0.010 * e);
                let cut = (far - near).min(0.030) * 0.32;
                let sect = vec![(near * way, low), ((far - cut) * way, low), (far * way, low + cut), (far * way, top - cut * 2.2), ((far - cut) * way, top - cut * 0.7), ((near + cut * 0.4) * way, top), (near * way, top)];
                (from + (to - from) * (t + 1.0) * 0.5, sect)
            })
            .collect();
        s.arc(&stations, 1.0);
    };
    let bridge = |s: &mut Soup, from: f32, to: f32, high: f32| {
        let n = if lod == 0 { (((to - from) * ro / 0.012) as usize).max(1) } else { 1 };
        let stations: Vec<_> = (0..=n).map(|k| from + (to - from) * k as f32 / n as f32).map(|a| (a, vec![(-near, bridge_low), (near, bridge_low), (near, high), (near * 0.55, high + 0.0012), (-near * 0.55, high + 0.0012), (-near, high)])).collect();
        s.arc(&stations, 0.92);
    };
    let n = if lod == 0 { 22 } else { 6 };
    let per_side = (c.pistons / 2).max(1);
    let deg = |d: f32| d.to_radians();

    match c.style {
        Style::Sliding => {
            // One piston or two inboard in round housings, two fingers outboard.
            let r = face * if c.pistons > 1 { 0.42 } else { 0.52 };
            half_body(&mut body, -1.0, mid - reach * 0.62, mid + reach * 0.62, near + 0.016, 0.7, 0, n / 2);
            for k in 0..c.pistons {
                let at = polar(0.0, pads_at + 0.002, mid + (k as f32 - (c.pistons - 1) as f32 * 0.5) * (2.0 * r + 0.003) / pads_at);
                body.bar(at - Vec3::X * (near + 0.002), at - Vec3::X * far, r, sides + 4);
                body.bar(at - Vec3::X * far, at - Vec3::X * (far + 0.004), r * 0.72, sides + 4);
            }
            for way in [1.0, -1.0] {
                half_body(&mut body, 1.0, mid + way * reach * 0.10, mid + way * reach * 0.60, near + 0.0155, 0.5, 0, n / 4);
            }
            bridge(&mut body, mid - reach * 0.60, mid + reach * 0.60, top - 0.0022);
            // The bracket holds the pads' ends; the body slides on its two pins.
            for way in [1.0, -1.0] {
                let (a, b) = (mid + way * reach * 0.78, mid + way * reach);
                for x in [1.0, -1.0] {
                    let sect = vec![(near * 0.96 * x, low + 0.004), ((near + 0.011) * x, low + 0.004), ((near + 0.011) * x, ro + 0.012), (near * 0.96 * x, ro + 0.012)];
                    steel.arc(&[(a, sect.clone()), (b, sect)], 0.75);
                }
                let sect = vec![(-near, bridge_low), (near, bridge_low), (near, ro + 0.012), (-near, ro + 0.012)];
                steel.arc(&[(a, sect.clone()), (b, sect)], 0.75);
                let pin = polar(0.0, ro + 0.004, mid + way * reach * 0.89);
                steel.bar(pin - Vec3::X * (near + 0.011), pin - Vec3::X * (near + 0.036), 0.0062, sides / 2);
                if lod == 0 {
                    for k in 0..3 {
                        let x = near + 0.013 + 0.006 * k as f32;
                        pads.bar(pin - Vec3::X * x, pin - Vec3::X * (x + 0.0042), 0.0088, sides / 2);
                    }
                }
            }
        }
        Style::Fixed | Style::Monobloc => {
            let whole = c.style == Style::Monobloc;
            for way in [1.0, -1.0] {
                half_body(&mut body, way, mid - reach, mid + reach, far, 1.0, if whole { 0 } else { per_side }, if whole { n } else { n.max(per_side * 8) / (1 + 2 * (lod == 1) as usize) });
            }
            // Over the disc: the ends and a bar between; the window shows the pads.
            let end = deg(if whole { 13.0 } else { 9.0 });
            for way in [1.0, -1.0] {
                let (a, b) = (mid + way * (reach - end), mid + way * (reach - 0.02));
                bridge(&mut body, a.min(b), a.max(b), top - 0.010);
            }
            let bars: &[f32] = if whole { &[-0.26, 0.26] } else { &[0.0] };
            for b in bars {
                bridge(&mut body, mid + reach * b - deg(2.6), mid + reach * b + deg(2.6), top - 0.003);
            }
            // The pistons, the larger ones behind.
            for k in 0..per_side {
                let t = (k as f32 + 0.5) / per_side as f32 * 2.0 - 1.0;
                let a = mid + t * reach * 0.80;
                let r = (face * 0.36).min(reach * 0.80 * pads_at / per_side as f32 * 0.82) * (1.0 - 0.07 * k as f32);
                let at = polar(0.0, pads_at + 0.003, a);
                for way in [1.0, -1.0] {
                    let x = Vec3::X * way;
                    if whole {
                        // Cast in one piece: ribs to cool it instead of caps.
                        for rib in [-0.5, 0.5] {
                            let a = a + rib * r * 1.1 / pads_at;
                            let sect = vec![(far * 0.9 * way, low + 0.016), ((far + 0.0016) * way, low + 0.018), ((far + 0.0016) * way, top - 0.026), (far * 0.9 * way, top - 0.020)];
                            let w = 0.0022 / pads_at;
                            body.arc(&[(a - w, sect.clone()), (a + w, sect)], 1.0);
                        }
                    } else {
                        body.bar(at + x * (far - 0.006), at + x * (far + 0.0024), r, sides);
                        steel.bar(at + x * (far + 0.0024), at + x * (far + 0.0034), r * 0.62, sides);
                    }
                    if lod == 0 {
                        steel.bar(at + x * (half + 0.0122), at + x * (near + 0.003), r * 0.9, sides);
                    }
                }
            }
            if lod == 0 {
                // Pins that keep the pads in, bleeders, and a pipe between the halves.
                for t in if whole { [-0.5, 0.5] } else { [-0.42, 0.42] } {
                    let p = polar(0.0, ro + 0.009, mid + t * reach);
                    steel.bar(p - Vec3::X * (near + 0.004), p + Vec3::X * (near + 0.004), 0.0026, 8);
                }
                for way in [1.0, -1.0] {
                    let a = mid + reach * 0.80 * if front { -1.0 } else { 1.0 };
                    let x = (near + far) * 0.5 * way;
                    steel.bar(polar(x, top - 0.016, a), polar(x, top - 0.001, a), 0.0038, 6);
                }
                if !whole {
                    let a = mid + reach * if front { 1.0 } else { -1.0 } + 0.012 * if front { 1.0 } else { -1.0 };
                    let r = ro + 0.0105;
                    steel.bar(polar(-far * 0.72, r - 0.006, a), polar(-near * 0.5, r, a), 0.0024, 8);
                    steel.bar(polar(-near * 0.5, r, a), polar(near * 0.5, r, a), 0.0024, 8);
                    steel.bar(polar(near * 0.5, r, a), polar(far * 0.72, r - 0.006, a), 0.0024, 8);
                }
            }
        }
        Style::Billet => {
            // Two small blocks, cut from the solid, held together over the disc.
            for way in [1.0, -1.0] {
                half_body(&mut body, way, mid - reach, mid + reach, far, 0.35, 0, n / 3);
                let x = Vec3::X * way;
                let r = face * if per_side > 1 { 0.28 } else { 0.34 };
                for k in 0..per_side {
                    let at = polar(0.0, pads_at + 0.003, mid + (k as f32 - (per_side - 1) as f32 * 0.5) * (2.0 * r + 0.006) / pads_at);
                    body.bar(at + x * (far - 0.006), at + x * (far + 0.002), r, sides + 4);
                    steel.bar(at + x * (far + 0.002), at + x * (far + 0.003), r * 0.65, 6);
                }
                for t in [-0.72, 0.72] {
                    let p = polar(0.0, ro + 0.0105, mid + t * reach);
                    steel.bar(p + x * (near - 0.001), p + x * (far + 0.002), 0.005, 6);
                }
            }
            for t in [-0.72, 0.72] {
                let p = polar(0.0, ro + 0.0105, mid + t * reach);
                body.bar(p - Vec3::X * near, p + Vec3::X * near, 0.0056, sides / 2);
            }
        }
    }

    // What holds it: a bracket inboard, towards the hub, with two bolts.
    let deep = match c.style {
        Style::Billet => 0.020,
        _ => 0.030,
    };
    let stations: Vec<_> = (0..=[6, 2][lod])
        .map(|k| k as f32 / [6, 2][lod] as f32 * 2.0 - 1.0)
        .map(|t| (mid + t * reach * 0.72, vec![(-near - 0.002, low - deep * (1.0 - 0.45 * t * t)), (-near - 0.013, low - deep * (1.0 - 0.45 * t * t)), (-near - 0.013, low + 0.006), (-near - 0.002, low + 0.006)]))
        .collect();
    steel.arc(&stations, 0.7);
    for t in [-0.52, 0.52] {
        let p = polar(0.0, low - deep * 0.40, mid + t * reach);
        steel.bar(p - Vec3::X * (near + 0.012), p - Vec3::X * (near + 0.021), 0.0075, 6);
    }
    (body, pads, steel)
}

/// The brakes of one wheel. `scale` is what [`super::Table::fit`] says; only the
/// disc gets smaller, so the caliper moves inwards with its edge.
pub fn corner(kit: &Kit, front: bool, scale: f32, lod: usize) -> Vec<Part> {
    let lod = lod.min(LODS - 1);
    let c = if front { &kit.front } else { &kit.rear };
    let (d, hat, hub) = disc(kit, c, scale, lod);
    let (body, pads, steel) = caliper(c, front, scale, lod);
    let ro = c.rotor.diameter_mm / 2000.0 * scale;
    [
        (Material::Disc, true, d, Some(ro)),
        (Material::Hat, true, hat, None),
        (Material::Steel, true, hub, None),
        (Material::Caliper, false, body, None),
        (Material::Pads, false, pads, None),
        (Material::Steel, false, steel, None),
    ]
    .into_iter()
    .filter(|p| !p.2 .0.is_empty())
    .map(|(material, spins, soup, uv)| Part { material, spins, mesh: soup.mesh(uv) })
    .collect()
}

// ---- what the disc looks like ---------------------------------------------------------

struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

/// Pixels along each side.
pub const TEXTURE: usize = 512;

/// The disc seen along the axle: turned steel, ceramic with its fibres, or bare carbon.
pub fn texture(surface: Surface) -> Arc<TextureData> {
    static MADE: [OnceLock<Arc<TextureData>>; 3] = [const { OnceLock::new() }; 3];
    let (which, make): (usize, fn() -> TextureData) = match surface {
        Surface::Ceramic => (1, fibres),
        Surface::Carbon => (2, carbon),
        _ => (0, turned),
    };
    MADE[which].get_or_init(|| Arc::new(make())).clone()
}

fn pixels(gray: impl Fn(usize, usize) -> [f32; 3]) -> TextureData {
    let mut data = Vec::with_capacity(TEXTURE * TEXTURE * 4);
    for y in 0..TEXTURE {
        for x in 0..TEXTURE {
            data.extend(gray(x, y).map(|v| v.clamp(0.0, 255.0) as u8));
            data.push(255);
        }
    }
    TextureData::rgba8(TEXTURE as u32, TEXTURE as u32, data)
}

fn turned() -> TextureData {
    let mut dice = Dice(0x1F2E_3D4C);
    // Fine grooves the pads have left, each its own shade.
    let grooves: Vec<f32> = (0..TEXTURE).map(|_| dice.next() - 0.5).collect();
    let grain: Vec<f32> = (0..TEXTURE * TEXTURE).map(|_| dice.next() - 0.5).collect();
    let half = TEXTURE as f32 * 0.5;
    pixels(|x, y| {
        let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
        let r = (dx * dx + dy * dy).sqrt();
        let groove = grooves[((r * 1.4) as usize).min(TEXTURE - 1)] * 20.0 + grooves[((r * 0.35) as usize).min(TEXTURE - 1)] * 9.0;
        // How turned steel shines: in two fans, whatever the light.
        let shine = 14.0 * (2.0 * dy.atan2(dx) + 0.9).cos();
        let v = 168.0 + groove + shine + grain[y * TEXTURE + x] * 7.0;
        [v, v * 1.005, v * 1.02]
    })
}

/// Nearly black, rubbed smooth in rings.
fn carbon() -> TextureData {
    let mut dice = Dice(0x0C0C_1BAD);
    let rings: Vec<f32> = (0..TEXTURE).map(|_| dice.next() - 0.5).collect();
    let grain: Vec<f32> = (0..TEXTURE * TEXTURE).map(|_| dice.next() - 0.5).collect();
    let half = TEXTURE as f32 * 0.5;
    pixels(|x, y| {
        let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
        let r = (dx * dx + dy * dy).sqrt();
        let v = 46.0 + rings[(r as usize).min(TEXTURE - 1)] * 12.0 + 5.0 * (2.0 * dy.atan2(dx) + 0.9).cos() + grain[y * TEXTURE + x] * 9.0;
        [v, v, v * 1.03]
    })
}

fn fibres() -> TextureData {
    let mut dice = Dice(0x5EED_CAFE);
    let mut field = vec![74.0f32; TEXTURE * TEXTURE];
    for _ in 0..15_000 {
        let (x, y, a) = (dice.next() * TEXTURE as f32, dice.next() * TEXTURE as f32, dice.next() * PI);
        let (long, shade) = (4.0 + dice.next() * 11.0, 44.0 + dice.next() * dice.next() * 92.0);
        let mut t = 0.0;
        while t < long {
            let (px, py) = ((x + a.cos() * t) as usize % TEXTURE, (y + a.sin() * t) as usize % TEXTURE);
            let p = &mut field[py * TEXTURE + px];
            *p = *p * 0.35 + shade * 0.65;
            t += 0.7;
        }
    }
    pixels(|x, y| {
        let v = field[y * TEXTURE + x];
        [v, v * 1.01, v * 1.04]
    })
}

// ---- in the 3D view -------------------------------------------------------------------

/// In the id of an instance: it does not turn.
const STILL: u64 = 1 << 40;

/// The parts as the view draws them, turned by `spin` radians about the axle
/// and the whole of it by `heading` degrees.
pub fn instances(kit: &Kit, front: bool, scale: f32, lod: usize, spin: f32, heading: f32) -> Vec<MeshInstance> {
    corner(kit, front, scale, lod).into_iter().enumerate().map(|(i, p)| instance(kit, i as u64, p, spin, heading)).collect()
}

fn instance(kit: &Kit, id: u64, part: Part, spin: f32, heading: f32) -> MeshInstance {
    let mut m = MeshInstance {
        id: 0x6272_6B00 + id + if part.spins { 0 } else { STILL },
        version: 1,
        texture: (part.material == Material::Disc).then(|| texture(kit.look.surface)),
        data: Arc::new(part.mesh),
        offset: [0.0; 3],
        heading,
        basis: None,
        surface: Default::default(),
        color: {
            let [r, g, b] = finish(kit, part.material).0;
            Color32::from_rgb(r, g, b)
        },
    };
    turn(&mut m, if part.spins { spin } else { 0.0 }, heading);
    m
}

/// Which of the instances [`instances`] made turn with the wheel.
pub fn spins(parts: &[MeshInstance]) -> impl Iterator<Item = bool> + '_ {
    parts.iter().map(|m| m.id & STILL == 0)
}

/// Turn a part about the axle by `spin` radians.
pub fn turn(m: &mut MeshInstance, spin: f32, heading: f32) {
    let (s, c) = spin.sin_cos();
    m.basis = Some([Vec3::X, Vec3::new(0.0, c, s), Vec3::new(0.0, -s, c)].map(|a| a.rotated_z(heading).to_array()));
}

/// A plain rim of this inner radius round the brakes, to see them in their
/// place: it stands for no wheel of the game.
pub fn wheel(kit: &Kit, front: bool, rim_radius: f32) -> MeshInstance {
    let c = if front { &kit.front } else { &kit.rear };
    let face = c.caliper.width_mm / 2000.0 + 0.012;
    let mut s = Soup::default();
    let (r, lip) = (rim_radius, rim_radius + 0.004);
    s.ring(&[(face - 0.17, r), (face + 0.028, r), (face + 0.028, r + 0.012), (face + 0.022, lip + 0.009), (face + 0.016, lip), (face - 0.17, lip)], 64);
    s.ring(&[(face, 0.03), (face, 0.072), (face + 0.016, 0.066), (face + 0.016, 0.03)], 36);
    for k in 0..5 {
        let a = TAU * k as f32 / 5.0 + PI / 2.0;
        let at = |x: f32, r: f32, w: f32| (x, r, w / r);
        let ends = [at(face, 0.066, 0.017), at(face + 0.006, r + 0.001, 0.011)];
        let p = |e: (f32, f32, f32), x: f32, way: f32| polar(e.0 + x, e.1, a + e.2 * way);
        let [i, o] = ends;
        for (x, way) in [(0.015, 1.0), (0.0, -1.0)] {
            s.quad(p(i, x, -1.0), p(i, x, 1.0), p(o, x, 1.0), p(o, x, -1.0), Vec3::X * way, 1.0);
        }
        for way in [1.0, -1.0] {
            s.quad(p(i, 0.0, way), p(i, 0.015, way), p(o, 0.015, way), p(o, 0.0, way), polar(0.0, way, a + PI / 2.0), 0.85);
        }
    }
    let part = Part { material: Material::Steel, spins: true, mesh: s.mesh(None) };
    let mut m = instance(kit, 99, part, 0.0, 0.0);
    m.color = Color32::from_rgb(70, 73, 80);
    m
}

#[cfg(test)]
mod tests {
    use super::super::table;
    use super::*;
    use std::collections::HashSet;

    fn each(mut f: impl FnMut(&Kit, bool, f32, usize, Vec<Part>)) {
        for k in &table().kits {
            for front in [true, false] {
                for scale in [1.0, table().fit.smallest_scale] {
                    for lod in 0..LODS {
                        f(k, front, scale, lod, corner(k, front, scale, lod));
                    }
                }
            }
        }
    }

    #[test]
    fn every_kit_is_whole_and_within_its_budget() {
        each(|k, front, scale, lod, parts| {
            let name = format!("{} front {front} x{scale} lod {lod}", k.id);
            for p in &parts {
                p.mesh.validate().unwrap_or_else(|e| panic!("{name} {:?}: {e}", p.material));
                assert!(p.mesh.positions.iter().chain(&p.mesh.normals).flatten().all(|v| v.is_finite()), "{name}");
                assert!(p.mesh.normals.iter().all(|n| (Vec3::from(*n).length() - 1.0).abs() < 1e-3), "{name} {:?}: a normal is no direction", p.material);
                assert_eq!(p.mesh.uvs.is_empty(), p.material != Material::Disc, "{name}");
                assert!(p.mesh.uvs.iter().flatten().all(|v| (-0.001..=1.001).contains(v)), "{name}: outside the texture");
            }
            assert!(parts.iter().any(|p| p.spins) && parts.iter().any(|p| !p.spins), "{name}");
            let n = triangles(&parts);
            assert!(n <= BUDGET[lod] && n > BUDGET[lod] / 5, "{name}: {n} triangles");
        });
    }

    #[test]
    fn triangles_face_where_their_normals_say() {
        each(|k, front, _, lod, parts| {
            for p in &parts {
                for t in p.mesh.indices.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(p.mesh.positions[t[i] as usize]));
                    let n = Vec3::from(p.mesh.normals[t[0] as usize]);
                    assert!((b - a).cross(c - a).dot(n) > 0.0, "{} front {front} lod {lod} {:?}", k.id, p.material);
                }
            }
        });
    }

    #[test]
    fn it_stays_inside_the_wheel() {
        each(|k, front, scale, lod, parts| {
            let c = if front { &k.front } else { &k.rear };
            let most = c.rotor.diameter_mm / 2000.0 * scale + c.caliper.over_mm / 1000.0;
            for p in &parts {
                for v in &p.mesh.positions {
                    let r = v[1].hypot(v[2]);
                    assert!(r <= most + 0.0005, "{} front {front} lod {lod} {:?}: {r} is beyond {most}", k.id, p.material);
                }
            }
        });
    }

    /// Where the parts are when seen as (x, distance from the axle), in cells
    /// of half a millimetre: what turns sweeps all of its cells.
    fn swept(parts: &[Part], spins: bool) -> Vec<bool> {
        let mut cells = vec![false; 600 * 600];
        for p in parts.iter().filter(|p| p.spins == spins) {
            for t in p.mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(p.mesh.positions[t[i] as usize]));
                let n = (((b - a).length().max((c - a).length()).max((c - b).length())) / 0.0008).ceil().max(1.0) as usize;
                for i in 0..=n {
                    for j in 0..=n - i {
                        let q = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32);
                        cells[(q.x * 2000.0 + 300.0).round() as usize * 600 + (q.y.hypot(q.z) * 2000.0).round() as usize] = true;
                    }
                }
            }
        }
        cells
    }

    #[test]
    fn nothing_that_turns_meets_what_does_not() {
        for k in &table().kits {
            for front in [true, false] {
                for scale in [1.0, table().fit.smallest_scale] {
                    let parts = corner(k, front, scale, 0);
                    let (a, b) = (swept(&parts, true), swept(&parts, false));
                    let both: Vec<_> = (0..a.len()).filter(|&i| a[i] && b[i]).map(|i| (i as f32 / 1200.0 - 150.0, i % 600 / 2)).take(5).collect();
                    assert!(both.is_empty(), "{} front {front} x{scale} at (millimetres) {both:?}", k.id);
                }
            }
        }
    }

    #[test]
    fn kits_differ_in_shape_not_only_in_colour() {
        for lod in [0, 1] {
            let shapes: Vec<(String, HashSet<[i32; 3]>)> = table()
                .kits
                .iter()
                .map(|k| {
                    let all = corner(k, true, 1.0, lod).iter().flat_map(|p| p.mesh.positions.iter().map(|v| v.map(|x| (x * 1000.0).round() as i32)).collect::<Vec<_>>()).collect();
                    (k.id.clone(), all)
                })
                .collect();
            for (i, (a, pa)) in shapes.iter().enumerate() {
                for (b, pb) in &shapes[i + 1..] {
                    let same = pa.intersection(pb).count() as f32 / pa.len().min(pb.len()) as f32;
                    assert!(same < 0.25, "{a} and {b} share {:.0} % of their points at lod {lod}", same * 100.0);
                }
            }
        }
    }

    #[test]
    fn the_disc_turns_and_the_caliper_stays() {
        let k = table().find("race").unwrap();
        let (still, turned) = (instances(k, true, 1.0, 0, 0.0, 0.0), instances(k, true, 1.0, 0, 1.0, 0.0));
        let spins: Vec<bool> = corner(k, true, 1.0, 0).iter().map(|p| p.spins).collect();
        assert_eq!(super::spins(&still).collect::<Vec<_>>(), spins);
        for ((a, b), spins) in still.iter().zip(&turned).zip(spins) {
            assert_eq!(a.basis != b.basis, spins);
            // About the axle: a point keeps its place along it and its distance.
            let p = Vec3::from(b.data.positions[0]);
            let q = b.model().transform_point(p);
            assert!((p.x - q.x).abs() < 1e-5 && (p.y.hypot(p.z) - q.y.hypot(q.z)).abs() < 1e-5);
        }
    }

    #[test]
    fn textures_are_whole_and_differ() {
        let (steel, ceramic) = (texture(Surface::Plain), texture(Surface::Ceramic));
        steel.validate().unwrap();
        ceramic.validate().unwrap();
        let mean = |t: &TextureData| t.data.chunks(4).map(|p| p[0] as f32).sum::<f32>() / (TEXTURE * TEXTURE) as f32;
        assert!(mean(&steel) > mean(&ceramic) + 60.0, "{} {}", mean(&steel), mean(&ceramic));
        let carbon = texture(Surface::Carbon);
        carbon.validate().unwrap();
        assert!(mean(&ceramic) > mean(&carbon) + 15.0, "{} {}", mean(&ceramic), mean(&carbon));
        wheel(&table().kits[0], true, 0.2).data.validate().unwrap();
    }
}

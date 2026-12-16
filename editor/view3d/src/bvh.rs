//! A bounding-volume hierarchy over world-space triangles, for the many rays the
//! inspection tools cast (surface picking, doorway surveys, enclosure tests).
//!
//! Every triangle remembers which scene instance it came from, so a hit can tell
//! "the door leaf is an object of its own" from "the door is part of the wall".

use crate::camera::Ray;
use crate::math::Vec3;
use crate::scene::{MeshId, MeshInstance};

/// Triangles per leaf.
const LEAF: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Tri {
    a: Vec3,
    e1: Vec3,
    e2: Vec3,
    /// Index into the instance slice the hierarchy was built from.
    inst: u32,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Leaf: first triangle. Inner: index of the second child (the first is next).
    at: u32,
    /// Leaf: number of triangles. Inner: 0.
    count: u32,
}

/// Where a ray met a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit {
    pub point: Vec3,
    /// Unit geometric normal, from the triangle's winding.
    pub normal: Vec3,
    pub distance: f32,
    /// The instance hit: its index in the slice the hierarchy was built from.
    pub instance: usize,
    /// True when the ray met the side the normal points to.
    pub front: bool,
}

/// What is known about one source instance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanceInfo {
    pub id: MeshId,
    /// World bounds of the whole instance, also of parts outside the crop.
    pub lo: Vec3,
    pub hi: Vec3,
    /// Number of the object it is a part of: a door's frame and its glass are
    /// two instances and one object.
    pub object: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    /// Width, height and thickness of every object that stands upright.
    upright: Vec<Option<[f32; 3]>>,
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    info: Vec<Option<InstanceInfo>>,
}

fn axis(v: Vec3, k: usize) -> f32 {
    match k {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

impl Bvh {
    /// Over every triangle of `instances`.
    pub fn build(instances: &[MeshInstance]) -> Bvh {
        Bvh::build_near(instances, [0.0; 3], f32::INFINITY)
    }

    /// Over the triangles whose bounds touch the cube of half-size `radius`
    /// around `center`. A wall whose corners are all outside the cube but which
    /// passes through it is kept: dropping it would make a room look open.
    pub fn build_near(instances: &[MeshInstance], center: [f32; 3], radius: f32) -> Bvh {
        let c = Vec3::from(center);
        let r = Vec3::new(radius, radius, radius);
        let (wlo, whi) = (c - r, c + r);
        let touches = |lo: Vec3, hi: Vec3| radius.is_infinite() || (0..3).all(|k| axis(lo, k) <= axis(whi, k) && axis(hi, k) >= axis(wlo, k));
        let mut out = Bvh { info: vec![None; instances.len()], ..Bvh::default() };
        let mut object_of = Vec::with_capacity(instances.len());
        for (n, parts) in crate::finddoors::objects(instances).enumerate() {
            object_of.resize(parts.end, n);
            let near = parts.clone().any(|i| {
                let i = &instances[i];
                i.data.bounds().is_some_and(|(a, b)| {
                    let reach = [0, 1, 2].map(|k| a[k].abs().max(b[k].abs()));
                    let far = i.axes().iter().zip(reach).map(|(a, r)| a.length() * r).sum::<f32>();
                    let at = Vec3::from(i.offset);
                    let far = Vec3::new(far, far, far);
                    touches(at - far, at + far)
                })
            });
            out.upright.push(if near { crate::finddoors::upright(&instances[parts]).map(|u| u.2) } else { None });
        }
        for (n, inst) in instances.iter().enumerate() {
            let world = inst.scene_positions();
            let Some(&first) = world.first() else { continue };
            let (lo, hi) = world.iter().fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            if !touches(lo, hi) {
                continue;
            }
            out.info[n] = Some(InstanceInfo { id: inst.id, lo, hi, object: object_of[n] });
            for t in inst.data.indices.as_chunks::<3>().0 {
                let g = |i: u32| world.get(i as usize).copied();
                let (Some(a), Some(b), Some(d)) = (g(t[0]), g(t[1]), g(t[2])) else { continue };
                if ![a, b, d].iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
                    continue;
                }
                if touches(a.min(b).min(d), a.max(b).max(d)) {
                    out.tris.push(Tri { a, e1: b - a, e2: d - a, inst: n as u32 });
                }
            }
        }
        let n = out.tris.len();
        if n > 0 {
            out.split(0, n);
        }
        out
    }

    fn split(&mut self, from: usize, to: usize) {
        let bounds = |t: &Tri| {
            let (b, c) = (t.a + t.e1, t.a + t.e2);
            (t.a.min(b).min(c), t.a.max(b).max(c))
        };
        let (mut lo, mut hi) = bounds(&self.tris[from]);
        for t in &self.tris[from + 1..to] {
            let (l, h) = bounds(t);
            lo = lo.min(l);
            hi = hi.max(h);
        }
        let me = self.nodes.len();
        self.nodes.push(Node { lo, hi, at: from as u32, count: (to - from) as u32 });
        if to - from <= LEAF {
            return;
        }
        let size = hi - lo;
        let k = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        let mid = (from + to) / 2;
        let centre = |t: &Tri| axis(t.a * 3.0 + t.e1 + t.e2, k);
        self.tris[from..to].select_nth_unstable_by(mid - from, |a, b| centre(a).total_cmp(&centre(b)));
        self.split(from, mid);
        let second = self.nodes.len() as u32;
        self.split(mid, to);
        self.nodes[me].at = second;
        self.nodes[me].count = 0;
    }

    pub fn triangles(&self) -> usize {
        self.tris.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    /// Bounds of the triangles held, or `None` when there are none.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.nodes.first().map(|n| (n.lo, n.hi))
    }

    /// The source instance `index`; `None` when it has nothing in the crop.
    pub fn instance(&self, index: usize) -> Option<&InstanceInfo> {
        self.info.get(index)?.as_ref()
    }

    /// All source instances with something in the crop, with their index.
    /// Width, height and thickness of an object that stands upright.
    pub fn upright(&self, object: usize) -> Option<[f32; 3]> {
        self.upright.get(object).copied().flatten()
    }

    pub fn instances(&self) -> impl Iterator<Item = (usize, &InstanceInfo)> {
        self.info.iter().enumerate().filter_map(|(i, n)| Some((i, n.as_ref()?)))
    }

    /// The nearest surface along `ray` further than `min` and within `max` metres.
    pub fn cast(&self, ray: &Ray, min: f32, max: f32) -> Option<SurfaceHit> {
        self.cast_where(ray, min, max, |_| true)
    }

    /// As [`Bvh::cast`], over the instances `keep` says yes to.
    pub fn cast_where(&self, ray: &Ray, min: f32, max: f32, keep: impl Fn(usize) -> bool) -> Option<SurfaceHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let (o, d) = (ray.origin, ray.dir);
        let inv = [1.0 / d.x, 1.0 / d.y, 1.0 / d.z];
        let enters = |n: &Node, far: f32| -> bool {
            let (mut t0, mut t1) = (min, far);
            for k in 0..3 {
                let (from, slope) = (axis(o, k), inv[k]);
                if slope.is_infinite() {
                    if from < axis(n.lo, k) || from > axis(n.hi, k) {
                        return false;
                    }
                    continue;
                }
                let (a, b) = ((axis(n.lo, k) - from) * slope, (axis(n.hi, k) - from) * slope);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
            // A little slack: a flat wall has a box without thickness.
            t0 <= t1 + 1e-4
        };
        let mut best: Option<(f32, usize)> = None;
        let mut stack = vec![0usize];
        while let Some(i) = stack.pop() {
            let n = &self.nodes[i];
            let far = best.map_or(max, |b| b.0);
            if !enters(n, far) {
                continue;
            }
            if n.count == 0 {
                stack.push(n.at as usize);
                stack.push(i + 1);
                continue;
            }
            for j in n.at as usize..(n.at + n.count) as usize {
                let t = &self.tris[j];
                if let Some(at) = hit(o, d, t) {
                    if at > min && at <= best.map_or(max, |b| b.0) && keep(t.inst as usize) {
                        best = Some((at, j));
                    }
                }
            }
        }
        best.map(|(distance, j)| {
            let t = &self.tris[j];
            let normal = t.e1.cross(t.e2).normalized();
            SurfaceHit { point: o + d * distance, normal, distance, instance: t.inst as usize, front: normal.dot(d) < 0.0 }
        })
    }
}

/// Möller–Trumbore. The edges are inclusive with a little slack, so that a ray
/// through the seam of two triangles does not slip between them.
fn hit(o: Vec3, d: Vec3, t: &Tri) -> Option<f32> {
    const SLACK: f32 = 1e-5;
    let p = d.cross(t.e2);
    let det = t.e1.dot(p);
    if det.abs() <= 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t.a;
    let u = s.dot(p) * inv;
    if !(-SLACK..=1.0 + SLACK).contains(&u) {
        return None;
    }
    let q = s.cross(t.e1);
    let v = d.dot(q) * inv;
    if v < -SLACK || u + v > 1.0 + SLACK {
        return None;
    }
    Some(t.e2.dot(q) * inv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::MeshData;
    use std::sync::Arc;

    fn inst(id: u64, positions: Vec<[f32; 3]>, offset: [f32; 3]) -> MeshInstance {
        let indices: Vec<u32> = (0..positions.len() as u32).collect();
        MeshInstance {
            id,
            version: 1,
            data: Arc::new(MeshData::flat_from_triangles(&positions, &indices)),
            offset,
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: egui::Color32::WHITE,
            texture: None,
            material: Default::default(),
        }
    }

    /// Many small triangles at made-up places, so the tree is several levels deep.
    fn cloud(n: usize) -> Vec<MeshInstance> {
        let mut seed = 7u32;
        let mut r = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 20.0 - 10.0
        };
        (0..4)
            .map(|k| {
                let mut p = Vec::new();
                for _ in 0..n {
                    let c = [r(), r(), r()];
                    p.push(c);
                    p.push([c[0] + r() * 0.2, c[1] + r() * 0.2, c[2] + r() * 0.2]);
                    p.push([c[0] + r() * 0.2, c[1] + r() * 0.2, c[2] + r() * 0.2]);
                }
                inst(k, p, [0.0; 3])
            })
            .collect()
    }

    #[test]
    fn finds_the_same_nearest_hit_as_testing_every_triangle() {
        let scene = cloud(200);
        let b = Bvh::build(&scene);
        assert_eq!(b.triangles(), 800);
        let mut hits = 0;
        for i in 0..400 {
            let a = i as f32 * 0.7;
            let ray = Ray {
                origin: Vec3::new(a.sin() * 12.0, a.cos() * 12.0, (a * 0.37).sin() * 8.0),
                dir: Vec3::new(-a.sin(), -a.cos(), (a * 1.3).sin() * 0.4).normalized(),
            };
            let brute = b.tris.iter().filter_map(|t| hit(ray.origin, ray.dir, t)).filter(|t| *t > 0.0).fold(f32::INFINITY, f32::min);
            match b.cast(&ray, 0.0, 1e6) {
                Some(h) => {
                    assert!((h.distance - brute).abs() < 1e-4);
                    hits += 1;
                }
                None => assert!(brute.is_infinite()),
            }
        }
        assert!(hits > 50, "the rays must actually meet something ({hits})");
    }

    #[test]
    fn a_hit_names_its_instance_and_side() {
        let tri = vec![[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 0.0, 1.0]]; // faces -y
        let scene = [inst(10, tri.clone(), [0.0, 5.0, 0.0]), inst(20, tri, [0.0, 2.0, 0.0])];
        let b = Bvh::build(&scene);
        let north = Ray { origin: Vec3::ZERO, dir: Vec3::new(0.0, 1.0, 0.0) };
        let h = b.cast(&north, 0.0, 100.0).unwrap();
        assert_eq!((h.instance, h.front), (1, true));
        assert_eq!(b.instance(h.instance).unwrap().id, 20);
        assert!((h.distance - 2.0).abs() < 1e-5);
        let behind = b.cast_where(&north, 0.0, 100.0, |i| i != 1).unwrap();
        assert_eq!(behind.instance, 0);
        let south = Ray { origin: Vec3::new(0.0, 9.0, 0.0), dir: Vec3::new(0.0, -1.0, 0.0) };
        assert!(!b.cast(&south, 0.0, 100.0).unwrap().front, "met from behind");
        assert!(b.cast(&north, 0.0, 1.0).is_none(), "beyond the range");
    }

    #[test]
    fn the_crop_keeps_a_wall_whose_corners_are_all_outside() {
        let wall = vec![[-100.0, 3.0, -100.0], [100.0, 3.0, -100.0], [0.0, 3.0, 100.0]];
        let far = vec![[500.0, 0.0, 0.0], [501.0, 0.0, 0.0], [500.0, 1.0, 0.0]];
        let b = Bvh::build_near(&[inst(1, wall, [0.0; 3]), inst(2, far, [0.0; 3])], [0.0; 3], 5.0);
        assert_eq!(b.triangles(), 1);
        assert!(b.instance(0).is_some() && b.instance(1).is_none());
        assert!(b.cast(&Ray { origin: Vec3::ZERO, dir: Vec3::new(0.0, 1.0, 0.0) }, 0.0, 10.0).is_some());
    }

    #[test]
    fn nothing_in_nothing_out() {
        let b = Bvh::build(&[]);
        assert!(b.is_empty() && b.bounds().is_none());
        assert!(b.cast(&Ray { origin: Vec3::ZERO, dir: Vec3::new(1.0, 0.0, 0.0) }, 0.0, 10.0).is_none());
    }
}

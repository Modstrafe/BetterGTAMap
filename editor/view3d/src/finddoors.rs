//! Door-shaped objects among the things placed in a scene.
//!
//! A door that can move is an object of its own: about as tall as a door, about
//! as wide, and thin. [`find`] lists those from their sizes alone. A poster or
//! a board has the same shape, so a place found here is only where to look:
//! [`crate::doorway::survey`] says what is there.

use crate::bvh::Bvh;
use crate::camera::{wrap_degrees, Ray};
use crate::math::{heading_forward, Vec3};
use crate::scene::MeshInstance;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The parts of the object, as a range of the scene's instances.
    pub parts: std::ops::Range<usize>,
    /// Middle of the object.
    pub at: [f32; 3],
    /// One of the two ways it faces, degrees; the other is opposite.
    pub heading: f32,
    /// Width, height, thickness in metres.
    pub size: [f32; 3],
}

/// The objects of a scene, each as the range of its parts: instances that follow
/// each other and are placed the same way by a basis, as the world's models are.
/// Anything else is an object by itself.
pub fn objects(instances: &[MeshInstance]) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let same = |a: &MeshInstance, b: &MeshInstance| a.basis.is_some() && a.basis == b.basis && a.offset == b.offset;
    let mut from = 0;
    std::iter::from_fn(move || {
        let first = instances.get(from)?;
        let to = (from + 1..instances.len()).find(|&i| !same(first, &instances[i])).unwrap_or(instances.len());
        let parts = from..to;
        from = to;
        Some(parts)
    })
}

/// Objects shaped like a door, in the order of the scene.
pub fn find(instances: &[MeshInstance]) -> Vec<Found> {
    objects(instances)
        .filter_map(|parts| {
            let (at, heading, size) = upright(&instances[parts.clone()])?;
            let door = (0.6..=1.6).contains(&size[0]) && (1.8..=3.2).contains(&size[1]) && size[2] <= 0.4;
            door.then_some(Found { parts, at, heading, size })
        })
        .collect()
}

/// Middle, heading of the thin side, and width, height and thickness of an
/// object, measured in its own frame. `None` when it does not stand upright.
pub(crate) fn upright(parts: &[MeshInstance]) -> Option<([f32; 3], f32, [f32; 3])> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (a, b) in parts.iter().filter_map(|p| p.data.bounds()) {
        for k in 0..3 {
            lo[k] = lo[k].min(a[k]);
            hi[k] = hi[k].max(b[k]);
        }
    }
    if lo[0] > hi[0] {
        return None;
    }
    let axes = parts[0].axes();
    let long = axes.map(|a| a.length());
    if long.iter().any(|l| !l.is_finite() || *l < 1e-3) || axes[2].z / long[2] < 0.98 {
        return None;
    }
    let size = [0, 1, 2].map(|k| (hi[k] - lo[k]) * long[k]);
    let (wide, thin) = if size[0] >= size[1] { (0, 1) } else { (1, 0) };
    let mut at = Vec3::from(parts[0].offset);
    for k in 0..3 {
        at += axes[k] * ((lo[k] + hi[k]) * 0.5);
    }
    let n = axes[thin];
    Some((at.to_array(), wrap_degrees((-n.x).atan2(n.y).to_degrees()), [size[wide], size[2], size[thin]]))
}

/// Which of the two ways is out of the building: the side with the open sky
/// above it. `None` when both or neither are under a roof.
pub fn outward(world: &Bvh, found: &Found) -> Option<f32> {
    let open = |heading: f32| {
        let clear = [0.8, 1.6, 2.4].into_iter().filter(|far| {
            let origin = Vec3::from(found.at) + heading_forward(heading) * *far;
            world.cast(&Ray { origin, dir: Vec3::Z }, 0.0, 200.0).is_none()
        });
        clear.count()
    };
    let back = wrap_degrees(found.heading + 180.0);
    match open(found.heading).cmp(&open(back)) {
        std::cmp::Ordering::Greater => Some(found.heading),
        std::cmp::Ordering::Less => Some(back),
        std::cmp::Ordering::Equal => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::{House, Leaf};

    /// A house somewhere, its door last.
    fn scene(turn: f32) -> Vec<MeshInstance> {
        let mut all = House { leaf: Leaf::Object, furniture: 2, ..House::default() }.instances();
        for i in &mut all {
            i.heading = turn;
            i.offset = [100.0, 50.0, 3.0];
        }
        all.sort_by_key(|i| i.id == crate::synthetic::DOOR);
        all
    }

    #[test]
    fn the_door_is_found_and_faces_the_open_side() {
        for turn in [0.0f32, 33.0, 200.0] {
            let all = scene(turn);
            let found = find(&all);
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(all[found[0].parts.start].id, crate::synthetic::DOOR);
            let out = outward(&Bvh::build(&all), &found[0]).unwrap();
            assert!(wrap_degrees(out - (180.0 + turn)).abs() < 1.0, "{turn}: {out}");
        }
    }

    #[test]
    fn parts_at_one_place_are_one_object() {
        let mut all = scene(0.0);
        for i in &mut all {
            i.basis = Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        }
        assert!(find(&all).is_empty(), "a door that is one part of the house's model is not an object");
        all.last_mut().unwrap().offset[2] += 0.01;
        let glass = all.last().unwrap().clone();
        all.push(glass);
        let found = find(&all);
        assert_eq!((found.len(), found[0].parts.len()), (1, 2));
        assert_eq!(objects(&all).last().unwrap().len(), 2);
        assert_eq!(objects(&[]).count(), 0);
    }

    #[test]
    fn what_lies_or_leans_is_not_a_door() {
        let mut all = scene(0.0);
        let door = all.last_mut().unwrap();
        door.basis = Some([[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]);
        assert!(find(&all).is_empty());
    }
}

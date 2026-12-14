//! Picking boxes with the mouse and dragging them.

use crate::camera::Ray;
use crate::math::Vec3;
use crate::scene::{BoxId, BoxItem};

/// Distance along `ray` to the oriented box, or `None` when it misses.
///
/// From inside the box the far side counts (the exit distance), so a large
/// box around the camera does not hide the smaller boxes in it.
pub fn ray_box(ray: &Ray, center: Vec3, size: Vec3, heading_deg: f32) -> Option<f32> {
    // Into the box's own frame: turn back by the heading.
    let o = (ray.origin - center).rotated_z(-heading_deg);
    let d = ray.dir.rotated_z(-heading_deg);
    let half = size * 0.5;
    let (mut t_min, mut t_max) = (f32::NEG_INFINITY, f32::INFINITY);
    for (o, d, h) in [(o.x, d.x, half.x), (o.y, d.y, half.y), (o.z, d.z, half.z)] {
        if d.abs() < 1e-9 {
            if o.abs() > h {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h - o) / d, (h - o) / d);
        t_min = t_min.max(a.min(b));
        t_max = t_max.min(a.max(b));
        if t_min > t_max {
            return None;
        }
    }
    if t_max < 0.0 {
        return None;
    }
    Some(if t_min >= 0.0 { t_min } else { t_max })
}

/// The nearest box under the ray: its index in `boxes` and the distance.
pub fn pick(ray: &Ray, boxes: &[BoxItem]) -> Option<(usize, f32)> {
    boxes
        .iter()
        .enumerate()
        .filter_map(|(i, b)| ray_box(ray, b.center.into(), b.size.into(), b.heading).map(|t| (i, t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Where the ray meets the horizontal plane at height `z` (in front of the
/// camera and not further than `max_dist`).
pub fn ray_plane_z(ray: &Ray, z: f32, max_dist: f32) -> Option<Vec3> {
    if ray.dir.z.abs() < 1e-6 {
        return None;
    }
    let t = (z - ray.origin.z) / ray.dir.z;
    (t > 0.0 && t <= max_dist).then(|| ray.at(t))
}

/// Where the ray meets the plane through `point` with the normal `normal`.
pub fn ray_plane(ray: &Ray, point: Vec3, normal: Vec3, max_dist: f32) -> Option<Vec3> {
    let denom = ray.dir.dot(normal);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (point - ray.origin).dot(normal) / denom;
    (t > 0.0 && t <= max_dist).then(|| ray.at(t))
}

/// The point on the axis line (through `origin`, along `axis`) that is closest
/// to the mouse `ray` — the target for an axis-constrained translate-gizmo drag.
///
/// `axis` need not be unit length; the result is independent of its length. When
/// the ray is (near) parallel to the axis the closest point is ill-defined, so
/// this returns `None` and the caller should keep the handle where it was.
pub fn ray_axis(ray: &Ray, origin: Vec3, axis: Vec3) -> Option<Vec3> {
    let d1 = axis.normalized();
    if d1 == Vec3::ZERO {
        return None;
    }
    let d2 = ray.dir;
    let r = origin - ray.origin;
    // Lines A(s)=origin+s*d1 and R(t)=ray.origin+t*d2; minimise |A(s)-R(t)|.
    let a = d1.dot(d1); // == 1 after normalize, kept for clarity
    let b = d1.dot(d2);
    let c = d2.dot(d2);
    let d = d1.dot(r);
    let e = d2.dot(r);
    let denom = a * c - b * b;
    if denom.abs() < 1e-9 {
        return None; // ray parallel to the axis
    }
    let s = (b * e - c * d) / denom;
    Some(origin + d1 * s)
}

/// Where the ray first goes from above the ground to below it, searched in
/// steps along the ray (0.1 m near the camera, growing with the distance up
/// to 16 m) and then narrowed down by halving. `ground` gives the ground's
/// height under a point, `None` where it is not known (a gap in the
/// search). The point returned lies on the ground: its z is the ground's.
/// A ray that starts below the ground hits only after it came up above it.
pub fn ray_ground(ray: &Ray, ground: &dyn Fn(f32, f32) -> Option<f32>, max_dist: f32) -> Option<Vec3> {
    let above = |t: f32| {
        let p = ray.at(t);
        ground(p.x, p.y).map(|g| p.z - g)
    };
    let mut prev_t = 0.0f32;
    let mut prev = above(0.0);
    let mut t = 0.0f32;
    while t < max_dist {
        t = (t + (t * 0.004).clamp(0.1, 16.0)).min(max_dist);
        let cur = above(t);
        if let (Some(a), Some(b)) = (prev, cur) {
            if a >= 0.0 && b < 0.0 {
                let (mut lo, mut hi) = (prev_t, t);
                for _ in 0..24 {
                    let mid = 0.5 * (lo + hi);
                    match above(mid) {
                        Some(m) if m < 0.0 => hi = mid,
                        _ => lo = mid,
                    }
                }
                let p = ray.at(hi);
                let z = ground(p.x, p.y).unwrap_or(p.z);
                return Some(Vec3::new(p.x, p.y, z));
            }
        }
        prev_t = t;
        prev = cur;
    }
    None
}

/// Rays that would meet a drag plane further than this are ignored, so the
/// box does not jump to the horizon.
pub const MAX_DRAG_DISTANCE: f32 = 1500.0;

/// How far from the ground a box's bottom may be and still count as standing on it (metres).
pub const ON_GROUND_TOLERANCE: f32 = 0.05;

/// A box being moved with the mouse.
///
/// Normal drag: the point that was grabbed slides on the horizontal plane at
/// its own height, so the box keeps its height. Vertical drag (Shift): the
/// grabbed point slides on an upright plane facing the camera and only the
/// height changes. Switching between the two during a drag starts again from
/// where the box is.
///
/// On the ground ([`DragState::update_with_ground`], not vertical): the box
/// moves by as much as the point where the mouse ray meets the ground moves,
/// and its bottom sits on the ground under its new centre. A box that does
/// not stand on the ground when it is grabbed (an upper floor, or a room under
/// a roof) keeps its height as in a normal drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragState {
    pub id: BoxId,
    /// The box's centre now.
    pub center: Vec3,
    /// The centre when the drag began.
    pub start_center: Vec3,
    vertical: bool,
    on_ground: bool,
    /// Where the ray met the drag plane when the current mode began; `None`
    /// until the ray meets it.
    anchor: Option<Vec3>,
    anchor_center: Vec3,
    /// The grabbed point minus the centre.
    grab: Vec3,
    plane_normal: Vec3,
}

impl DragState {
    /// Starts a drag of box `id` (centre `center`) grabbed at `grab_point`,
    /// a point on the ray that picked it.
    pub fn begin(id: BoxId, center: Vec3, grab_point: Vec3, vertical: bool, camera_forward: Vec3) -> DragState {
        DragState {
            id,
            center,
            start_center: center,
            vertical,
            on_ground: false,
            anchor: Some(grab_point),
            anchor_center: center,
            grab: grab_point - center,
            plane_normal: upright_normal(camera_forward),
        }
    }

    /// Follows the mouse ray; returns the new centre.
    pub fn update(&mut self, ray: &Ray, vertical: bool, camera_forward: Vec3) -> Vec3 {
        self.update_with_ground(ray, vertical, camera_forward, None, 0.0)
    }

    /// [`DragState::update`], following `ground` when it is given and the
    /// drag is not vertical. `half_height` is half the box's height (its
    /// centre is that far above the ground).
    pub fn update_with_ground(
        &mut self,
        ray: &Ray,
        vertical: bool,
        camera_forward: Vec3,
        ground: Option<&dyn Fn(f32, f32) -> Option<f32>>,
        half_height: f32,
    ) -> Vec3 {
        // A box that does not stand on the known ground was put there on
        // purpose: on an upper floor, or under a roof (the ground of a height
        // map is the roof). It keeps its height; only a box that stands on the
        // ground follows it.
        let lifted = ground
            .and_then(|g| g(self.center.x, self.center.y))
            .is_some_and(|z| (self.center.z - half_height - z).abs() > ON_GROUND_TOLERANCE);
        let on_ground = ground.is_some() && !vertical && !lifted;
        if vertical != self.vertical || on_ground != self.on_ground {
            self.vertical = vertical;
            self.on_ground = on_ground;
            self.anchor = None;
            self.anchor_center = self.center;
            self.plane_normal = upright_normal(camera_forward);
        }
        if let (true, Some(g)) = (on_ground, ground) {
            // Where no ground is known along the ray: the level of the box's bottom.
            let hit = ray_ground(ray, g, MAX_DRAG_DISTANCE)
                .or_else(|| ray_plane_z(ray, self.center.z - half_height, MAX_DRAG_DISTANCE));
            let Some(hit) = hit else {
                return self.center;
            };
            let Some(anchor) = self.anchor else {
                self.anchor = Some(hit);
                return self.center;
            };
            let (x, y) = (self.anchor_center.x + hit.x - anchor.x, self.anchor_center.y + hit.y - anchor.y);
            let z = g(x, y).map(|z| z + half_height).unwrap_or(self.center.z);
            self.center = Vec3::new(x, y, z);
            return self.center;
        }
        let grab_point = self.anchor_center + self.grab;
        let hit = if self.vertical {
            ray_plane(ray, self.anchor.unwrap_or(grab_point), self.plane_normal, MAX_DRAG_DISTANCE)
        } else {
            ray_plane_z(ray, grab_point.z, MAX_DRAG_DISTANCE)
        };
        let Some(hit) = hit else {
            return self.center;
        };
        let Some(anchor) = self.anchor else {
            self.anchor = Some(hit);
            return self.center;
        };
        let d = hit - anchor;
        self.center = if self.vertical {
            self.anchor_center + Vec3::new(0.0, 0.0, d.z)
        } else {
            self.anchor_center + Vec3::new(d.x, d.y, 0.0)
        };
        self.center
    }
}

/// A horizontal normal facing the camera (for the upright drag plane).
fn upright_normal(camera_forward: Vec3) -> Vec3 {
    let n = Vec3::new(camera_forward.x, camera_forward.y, 0.0).normalized();
    if n == Vec3::ZERO {
        Vec3::Y
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{close, close3};
    use crate::scene::BoxItem;

    fn ray(o: [f32; 3], d: [f32; 3]) -> Ray {
        Ray { origin: o.into(), dir: Vec3::from(d).normalized() }
    }

    #[test]
    fn ray_hits_and_misses_an_upright_box() {
        let c = Vec3::new(0.0, 10.0, 1.0);
        let s = Vec3::new(2.0, 2.0, 2.0);
        // Looking north from the south: front face at y = 9.
        let r = ray([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
        assert!(close(ray_box(&r, c, s, 0.0).unwrap(), 9.0, 1e-5));
        // Passing beside it.
        assert!(ray_box(&ray([1.5, 0.0, 1.0], [0.0, 1.0, 0.0]), c, s, 0.0).is_none());
        // Pointing away.
        assert!(ray_box(&ray([0.0, 0.0, 1.0], [0.0, -1.0, 0.0]), c, s, 0.0).is_none());
        // Above it, parallel.
        assert!(ray_box(&ray([0.0, 0.0, 2.5], [0.0, 1.0, 0.0]), c, s, 0.0).is_none());
        // From above, looking down.
        assert!(close(ray_box(&ray([0.0, 10.0, 5.0], [0.0, 0.0, -1.0]), c, s, 0.0).unwrap(), 3.0, 1e-5));
    }

    #[test]
    fn ray_against_a_rotated_box() {
        // 4 m wide, 1 m deep: east-west at heading 0, north-south at 90.
        let c = Vec3::new(10.0, 10.0, 0.5);
        let s = Vec3::new(4.0, 1.0, 1.0);
        let along_x = ray([10.0 + 1.8, 0.0, 0.5], [0.0, 1.0, 0.0]);
        assert!(ray_box(&along_x, c, s, 0.0).is_some());
        assert!(ray_box(&along_x, c, s, 90.0).is_none());
        let along_y = ray([0.0, 10.0 + 1.8, 0.5], [1.0, 0.0, 0.0]);
        assert!(ray_box(&along_y, c, s, 0.0).is_none());
        let t = ray_box(&along_y, c, s, 90.0).unwrap();
        assert!(close(t, 9.5, 1e-4), "{t}");
        // At 45 degrees the long axis lies on the diagonal x = y.
        let diag = ray([0.0, 0.0, 0.5], [1.0, 1.0, 0.0]);
        let t45 = ray_box(&diag, c, s, 45.0).unwrap();
        assert!(close(t45, (200f32).sqrt() - 2.0, 1e-3), "{t45}");
        // 1.41 m beside the diagonal: misses the 1 m deep box, hits it turned the other way.
        let off = ray([0.0, 2.0, 0.5], [1.0, 1.0, 0.0]);
        assert!(ray_box(&off, c, s, 45.0).is_none());
        assert!(ray_box(&off, c, s, -45.0).is_some());
    }

    #[test]
    fn ray_from_inside_reports_the_far_side() {
        let c = Vec3::new(0.0, 0.0, 0.0);
        let s = Vec3::new(10.0, 10.0, 10.0);
        let t = ray_box(&ray([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), c, s, 0.0).unwrap();
        assert!(close(t, 5.0, 1e-4));
        // Turned 30 degrees, the east-going ray leaves through a slanted wall.
        let t = ray_box(&ray([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), c, s, 30.0).unwrap();
        assert!(close(t, 5.0 / 30f32.to_radians().cos(), 1e-4), "{t}");
        // A small box inside is nearer and wins the pick.
        let mut big = BoxItem::standing(1, [0.0, 0.0], -5.0, [10.0, 10.0, 10.0], 0.0);
        big.center = [0.0, 0.0, 0.0];
        let mut small = BoxItem::standing(2, [0.0, 0.0], 0.0, [1.0, 1.0, 1.0], 0.0);
        small.center = [3.0, 0.0, 0.0];
        let boxes = vec![big, small];
        let (i, t) = pick(&ray([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), &boxes).unwrap();
        assert_eq!(boxes[i].id, 2);
        assert!(close(t, 2.5, 1e-4));
        assert!(pick(&ray([0.0, 0.0, 20.0], [0.0, 0.0, 1.0]), &boxes).is_none());
    }

    #[test]
    fn planes() {
        let r = ray([0.0, 0.0, 10.0], [0.0, 1.0, -1.0]);
        assert!(close3(ray_plane_z(&r, 0.0, 100.0).unwrap(), Vec3::new(0.0, 10.0, 0.0), 1e-4));
        assert!(ray_plane_z(&r, 20.0, 100.0).is_none(), "behind");
        assert!(ray_plane_z(&r, 0.0, 5.0).is_none(), "too far");
        assert!(ray_plane_z(&ray([0.0; 3], [1.0, 0.0, 0.0]), 0.0, 100.0).is_none(), "parallel");
        let p = ray_plane(&ray([0.0; 3], [0.0, 1.0, 0.0]), Vec3::new(5.0, 7.0, 3.0), Vec3::Y, 100.0).unwrap();
        assert!(close3(p, Vec3::new(0.0, 7.0, 0.0), 1e-5));
    }

    #[test]
    fn dragging_on_the_ground_keeps_the_height_and_the_grab_offset() {
        // A camera above and south of the box, looking north and down.
        let eye = [0.0, -10.0, 10.0];
        let center = Vec3::new(0.0, 0.0, 0.5);
        // The grab: top face point 0.3 m east of the centre.
        let grab = Vec3::new(0.3, 0.0, 1.0);
        let fwd = Vec3::new(0.0, 1.0, -1.0).normalized();
        let mut d = DragState::begin(9, center, grab, false, fwd);
        // Pointing at the grab point again: nothing moves.
        let same = Ray { origin: eye.into(), dir: (grab - Vec3::from(eye)).normalized() };
        assert!(close3(d.update(&same, false, fwd), center, 1e-4));
        // Pointing where the grab point should go: (2.3, 4, 1).
        let target = Vec3::new(2.3, 4.0, 1.0);
        let r = Ray { origin: eye.into(), dir: (target - Vec3::from(eye)).normalized() };
        let c = d.update(&r, false, fwd);
        assert!(close3(c, Vec3::new(2.0, 4.0, 0.5), 1e-3), "{c:?}");
        // A ray into the sky changes nothing.
        let sky = ray(eye, [0.0, 1.0, 0.5]);
        assert!(close3(d.update(&sky, false, fwd), c, 1e-6));
        assert_eq!(d.start_center, center);
    }

    #[test]
    fn ray_against_known_ground() {
        // Flat ground at z = 2: from 12 m up, 45 degrees down, it is met 10 m ahead.
        let flat = |_: f32, _: f32| Some(2.0f32);
        let r = ray([0.0, 0.0, 12.0], [0.0, 1.0, -1.0]);
        let p = ray_ground(&r, &flat, 1000.0).unwrap();
        assert!(close3(p, Vec3::new(0.0, 10.0, 2.0), 1e-3), "{p:?}");
        // A slope rising to the north by 0.5 m per metre (z = 0.5 y), seen
        // from (0, 0, 30) looking along -z+y: meets where 30 - t' = 0.5 t'.
        let slope = |_: f32, y: f32| Some(0.5 * y);
        let p = ray_ground(&r_from([0.0, 0.0, 30.0], [0.0, 1.0, -1.0]), &slope, 1000.0).unwrap();
        assert!(close3(p, Vec3::new(0.0, 20.0, 10.0), 1e-2), "{p:?}");
        // A 10 m block (a building) at y 40..60 on flat ground at 0, seen
        // level from 5 m up: the ray hits its wall and the point is on its top.
        let block = |_: f32, y: f32| Some(if (40.0..=60.0).contains(&y) { 10.0 } else { 0.0 });
        let p = ray_ground(&ray([0.0, 0.0, 5.0], [0.0, 1.0, 0.0]), &block, 1000.0).unwrap();
        assert!(close(p.y, 40.0, 0.05) && p.z == 10.0, "{p:?}");
        // Far away (3 km) the step is coarse but the hit is still found.
        let p = ray_ground(&ray([0.0, 0.0, 300.0], [0.0, 10.0, -1.0]), &flat, 20000.0).unwrap();
        assert!(close(p.y, 2980.0, 0.5), "{p:?}");
        // Into the sky, beyond the reach, or over no known ground: nothing.
        assert!(ray_ground(&ray([0.0, 0.0, 5.0], [0.0, 1.0, 0.1]), &flat, 1000.0).is_none());
        assert!(ray_ground(&r, &flat, 5.0).is_none());
        assert!(ray_ground(&r, &|_, _| None, 1000.0).is_none());
        // A gap with no ground on the way does not hide the ground beyond it.
        let gap = |_: f32, y: f32| if y < 8.0 { None } else { Some(2.0) };
        let p = ray_ground(&r, &gap, 1000.0).unwrap();
        assert!(close(p.y, 10.0, 1e-2));
        // Starting under the ground: no hit until the ray has come up.
        assert!(ray_ground(&ray([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]), &flat, 1000.0).is_none());
    }

    fn r_from(o: [f32; 3], d: [f32; 3]) -> Ray {
        ray(o, d)
    }

    #[test]
    fn ray_axis_projects_onto_the_handle() {
        let origin = Vec3::new(5.0, 5.0, 2.0);
        // Mouse ray crosses the X axis handle above x = 8: looking straight
        // down from (8, 5, 10). Closest point on the X axis line is (8,5,2).
        let down = ray([8.0, 5.0, 10.0], [0.0, 0.0, -1.0]);
        let p = ray_axis(&down, origin, Vec3::X).unwrap();
        assert!(close3(p, Vec3::new(8.0, 5.0, 2.0), 1e-4), "{p:?}");
        // Offset in Y: the X-constrained point ignores the Y miss, keeps x = 3.
        let off = ray([3.0, 9.0, 10.0], [0.0, 0.0, -1.0]);
        let p = ray_axis(&off, origin, Vec3::X).unwrap();
        assert!(close(p.x, 3.0, 1e-4) && close(p.y, 5.0, 1e-6) && close(p.z, 2.0, 1e-6), "{p:?}");
        // Z axis handle: a horizontal ray toward the gizmo pins the height.
        let side = ray([5.0, -5.0, 7.5], [0.0, 1.0, 0.0]);
        let p = ray_axis(&side, origin, Vec3::Z).unwrap();
        assert!(close3(p, Vec3::new(5.0, 5.0, 7.5), 1e-4), "{p:?}");
        // Axis length does not matter (non-unit input).
        let p2 = ray_axis(&down, origin, Vec3::X * 42.0).unwrap();
        assert!(close3(p2, Vec3::new(8.0, 5.0, 2.0), 1e-4), "{p2:?}");
        // A ray parallel to the axis is rejected (ill-defined), as is a zero axis.
        assert!(ray_axis(&ray([0.0, 5.0, 2.0], [1.0, 0.0, 0.0]), origin, Vec3::X).is_none());
        assert!(ray_axis(&down, origin, Vec3::ZERO).is_none());
    }

    #[test]
    fn dragging_follows_the_ground() {
        // Ground at 0, a 4 m high block at x >= 10 (a roof).
        let ground = |x: f32, _: f32| Some(if x >= 10.0 { 4.0 } else { 0.0 });
        let g: &dyn Fn(f32, f32) -> Option<f32> = &ground;
        let eye = Vec3::new(0.0, -20.0, 20.0);
        let fwd = Vec3::new(0.0, 1.0, -1.0).normalized();
        let center = Vec3::new(0.0, 0.0, 0.5);
        let at = |p: Vec3| Ray { origin: eye, dir: (p - eye).normalized() };
        let mut d = DragState::begin(3, center, Vec3::new(0.0, 0.0, 1.0), false, fwd);
        // The first ground update only anchors.
        assert!(close3(d.update_with_ground(&at(Vec3::new(0.0, 0.0, 0.0)), false, fwd, Some(g), 0.5), center, 1e-5));
        // 3 m east on the ground: the box moves 3 m and stays on the ground.
        let c = d.update_with_ground(&at(Vec3::new(3.0, 0.0, 0.0)), false, fwd, Some(g), 0.5);
        assert!(close3(c, Vec3::new(3.0, 0.0, 0.5), 1e-2), "{c:?}");
        // Onto the roof: x 12, bottom at 4.
        let c = d.update_with_ground(&at(Vec3::new(12.0, 0.0, 4.0)), false, fwd, Some(g), 0.5);
        assert!(close(c.x, 12.0, 0.05) && close(c.z, 4.5, 1e-4), "{c:?}");
        // Shift (vertical) leaves the ground alone; back without Shift it
        // anchors again and follows the ground from there.
        let up = d.update_with_ground(&at(Vec3::new(12.0, 0.0, 4.0)), true, fwd, Some(g), 0.5);
        assert!(close3(up, c, 1e-5));
        let back = d.update_with_ground(&at(Vec3::new(12.0, 0.0, 4.0)), false, fwd, Some(g), 0.5);
        assert!(close3(back, c, 1e-5));
        // A ground that knows nothing: the box slides at its bottom's level.
        let none = |_: f32, _: f32| None;
        let mut q = DragState::begin(5, center, Vec3::new(0.0, 0.0, 1.0), false, fwd);
        q.update_with_ground(&at(Vec3::new(0.0, 0.0, 0.0)), false, fwd, Some(&none), 0.5);
        let c = q.update_with_ground(&at(Vec3::new(2.0, 1.0, 0.0)), false, fwd, Some(&none), 0.5);
        assert!(close3(c, Vec3::new(2.0, 1.0, 0.5), 1e-3), "{c:?}");
        // Without a ground the old plane drag is used.
        let mut p = DragState::begin(4, center, Vec3::new(0.0, 0.0, 1.0), false, fwd);
        let c = p.update_with_ground(&at(Vec3::new(2.0, 0.0, 1.0)), false, fwd, None, 0.5);
        assert!(close3(c, Vec3::new(2.0, 0.0, 0.5), 1e-3), "{c:?}");
    }

    #[test]
    fn a_box_that_was_lifted_or_stands_under_a_roof_keeps_its_height() {
        let eye = Vec3::new(0.0, -20.0, 12.0);
        let fwd = Vec3::Y;
        let at = |p: Vec3| Ray { origin: eye, dir: (p - eye).normalized() };
        // Flat ground at 0, and a roof 10 m up over x in 20..30 (what a height map knows of a building).
        let g: &dyn Fn(f32, f32) -> Option<f32> = &|x, _| Some(if (20.0..=30.0).contains(&x) { 10.0 } else { 0.0 });

        // On an upper floor, 3 m above the ground: a drag slides it at that height.
        let center = Vec3::new(0.0, 0.0, 3.5);
        let grab = Vec3::new(0.0, 0.0, 4.0);
        let mut d = DragState::begin(1, center, grab, false, fwd);
        assert!(close3(d.update_with_ground(&at(grab), false, fwd, Some(g), 0.5), center, 1e-4));
        let c = d.update_with_ground(&at(Vec3::new(5.0, 2.0, 4.0)), false, fwd, Some(g), 0.5);
        assert!(close3(c, Vec3::new(5.0, 2.0, 3.5), 1e-3), "{c:?}");

        // Inside the building, on its floor, 10 m under the roof: it stays on the floor.
        let center = Vec3::new(25.0, 0.0, 0.5);
        let grab = Vec3::new(25.0, 0.0, 1.0);
        let mut d = DragState::begin(2, center, grab, false, fwd);
        let c = d.update_with_ground(&at(Vec3::new(27.0, 1.0, 1.0)), false, fwd, Some(g), 0.5);
        assert!(close3(c, Vec3::new(27.0, 1.0, 0.5), 1e-3), "not thrown onto the roof: {c:?}");
        // Dragged out through the wall it is on the ground outside, and follows it from there.
        let c = d.update_with_ground(&at(Vec3::new(33.0, 1.0, 1.0)), false, fwd, Some(g), 0.5);
        assert!(close(c.z, 0.5, 1e-3) && c.x > 30.0, "{c:?}");

        // A box that stands on the ground still climbs onto what the ground does.
        let center = Vec3::new(0.0, 0.0, 0.5);
        let mut d = DragState::begin(3, center, Vec3::new(0.0, 0.0, 1.0), false, fwd);
        d.update_with_ground(&at(Vec3::new(0.0, 0.0, 0.0)), false, fwd, Some(g), 0.5);
        let c = d.update_with_ground(&at(Vec3::new(25.0, 0.0, 10.0)), false, fwd, Some(g), 0.5);
        assert!(close(c.z, 10.5, 1e-3), "{c:?}");
    }

    #[test]
    fn shift_drag_changes_only_the_height() {
        let eye = Vec3::new(0.0, -10.0, 1.0);
        let fwd = Vec3::Y;
        let center = Vec3::new(1.0, 0.0, 0.5);
        let grab = Vec3::new(1.0, -0.5, 0.5);
        let mut d = DragState::begin(1, center, grab, false, fwd);
        // Switch to vertical: the first update only sets the anchor.
        let r0 = Ray { origin: eye, dir: (grab - eye).normalized() };
        assert!(close3(d.update(&r0, true, fwd), center, 1e-5));
        // Aim 1.5 m higher on the upright plane through the grab point.
        let up = grab + Vec3::new(0.4, 0.0, 1.5);
        let r1 = Ray { origin: eye, dir: (up - eye).normalized() };
        let c = d.update(&r1, true, fwd);
        assert!(close3(c, Vec3::new(1.0, 0.0, 2.0), 1e-3), "{c:?}");
        // Back to the ground drag: anchored again at the new height.
        let c2 = d.update(&r1, false, fwd);
        assert!(close3(c2, c, 1e-5));
        let ahead = Ray { origin: eye, dir: (Vec3::new(1.0, 3.0, 2.0) - eye).normalized() };
        let c3 = d.update(&ahead, false, fwd);
        assert!(close(c3.z, 2.0, 1e-4), "height kept: {c3:?}");
        assert!(c3.y > c2.y);
    }
}

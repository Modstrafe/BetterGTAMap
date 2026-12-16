//! Handles on the selection: an arrow along each axis of the world, a square to
//! move over the ground, a ring to turn about the vertical axis. They keep their
//! size on the screen and lie over everything, so a thing inside a wall can
//! still be taken hold of.

use crate::camera::{Camera, Ray};
use crate::math::Vec3;
use crate::pick::{ray_axis, ray_plane, MAX_DRAG_DISTANCE};
use crate::view::DragPhase;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Length of an arrow on the screen, in points.
const REACH: f32 = 84.0;
/// How near the mouse must be to a handle, in points.
const NEAR: f32 = 7.0;
/// The square begins and ends at these parts of an arrow's length.
const SQUARE: (f32, f32) = (0.28, 0.52);
/// The ring's radius, in arrows.
const RING: f32 = 1.2;
const RING_STEPS: usize = 64;

/// Where the handles are, scene metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gizmo {
    pub at: [f32; 3],
    /// With the ring.
    pub turns: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    East,
    North,
    Up,
    /// East and north together.
    Ground,
    Turn,
}

impl Handle {
    pub const ALL: [Handle; 5] = [Handle::East, Handle::North, Handle::Up, Handle::Ground, Handle::Turn];

    fn axis(self) -> Vec3 {
        match self {
            Handle::East => Vec3::X,
            Handle::North => Vec3::Y,
            _ => Vec3::Z,
        }
    }

    fn color(self) -> Color32 {
        match self {
            Handle::East => Color32::from_rgb(226, 84, 74),
            Handle::North => Color32::from_rgb(112, 196, 84),
            Handle::Up => Color32::from_rgb(84, 148, 236),
            Handle::Ground => Color32::from_rgb(236, 206, 92),
            Handle::Turn => Color32::from_rgb(228, 232, 238),
        }
    }
}

/// How far a handle was moved since it was taken hold of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub handle: Handle,
    /// Metres; zero while turning.
    pub by: [f32; 3],
    /// Degrees counter-clockwise; zero while moving.
    pub turn: f32,
    pub phase: DragPhase,
}

/// A handle being held.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub handle: Handle,
    at: Vec3,
    /// The point or, for the ring, the direction it was taken at.
    from: Vec3,
    by: Vec3,
    turn: f32,
}

impl Held {
    pub fn begin(handle: Handle, at: Vec3, ray: &Ray) -> Option<Held> {
        let from = on_handle(handle, at, ray)?;
        Some(Held { handle, at, from, by: Vec3::ZERO, turn: 0.0 })
    }

    /// Follows the mouse. Where its ray meets nothing (along the axis, over the
    /// horizon) everything stays as it was.
    pub fn update(&mut self, ray: &Ray) {
        let Some(p) = on_handle(self.handle, self.at, ray) else { return };
        if self.handle == Handle::Turn {
            let angle = |v: Vec3| (v.y - self.at.y).atan2(v.x - self.at.x).to_degrees();
            // On from where it was, so that several turns in one drag count.
            let now = angle(p) - angle(self.from);
            self.turn += crate::camera::wrap_degrees(now - self.turn);
        } else {
            self.by = p - self.from;
        }
    }

    pub fn grip(&self, phase: DragPhase) -> Grip {
        Grip { handle: self.handle, by: self.by.to_array(), turn: self.turn, phase }
    }

    /// The handles while this one is held: moved along, not turned.
    pub fn gizmo(&self, g: Gizmo) -> Gizmo {
        Gizmo { at: (self.at + self.by).to_array(), ..g }
    }
}

fn on_handle(handle: Handle, at: Vec3, ray: &Ray) -> Option<Vec3> {
    let p = match handle {
        Handle::East | Handle::North | Handle::Up => ray_axis(ray, at, handle.axis())?,
        Handle::Ground | Handle::Turn => ray_plane(ray, at, Vec3::Z, MAX_DRAG_DISTANCE)?,
    };
    ((p - ray.origin).length() < MAX_DRAG_DISTANCE).then_some(p)
}

/// Metres that are one arrow long on the screen at the handles' place.
fn reach(g: &Gizmo, camera: &Camera, rect: Rect) -> Option<f32> {
    let depth = camera.depth_of(g.at.into());
    if depth <= camera.near {
        return None;
    }
    Some(depth * 2.0 * (camera.fov_y.to_radians() * 0.5).tan() / rect.height().max(1.0) * REACH)
}

/// The outline of a handle in the scene.
fn outline(handle: Handle, g: &Gizmo, reach: f32) -> Vec<Vec3> {
    let at = Vec3::from(g.at);
    match handle {
        Handle::East | Handle::North | Handle::Up => vec![at + handle.axis() * (0.12 * reach), at + handle.axis() * reach],
        Handle::Ground => {
            let (a, b) = (SQUARE.0 * reach, SQUARE.1 * reach);
            [(a, a), (b, a), (b, b), (a, b)].map(|(x, y)| at + Vec3::new(x, y, 0.0)).to_vec()
        }
        Handle::Turn => (0..=RING_STEPS)
            .map(|i| {
                let (s, c) = (i as f32 / RING_STEPS as f32 * std::f32::consts::TAU).sin_cos();
                at + Vec3::new(c, s, 0.0) * (RING * reach)
            })
            .collect(),
    }
}

/// The handle under the mouse.
pub(crate) fn hit(g: &Gizmo, camera: &Camera, rect: Rect, mouse: Pos2) -> Option<Handle> {
    let reach = reach(g, camera, rect)?;
    let mut best: Option<(f32, Handle)> = None;
    for handle in Handle::ALL {
        if handle == Handle::Turn && !g.turns {
            continue;
        }
        let line: Vec<Option<Pos2>> = outline(handle, g, reach).into_iter().map(|p| camera.project(rect, p)).collect();
        let d = if handle == Handle::Ground {
            let Some(corners) = line.into_iter().collect::<Option<Vec<_>>>() else { continue };
            if inside(&corners, mouse) {
                0.0
            } else {
                f32::INFINITY
            }
        } else {
            line.windows(2).filter_map(|w| Some(to_segment(mouse, w[0]?, w[1]?))).fold(f32::INFINITY, f32::min)
        };
        // At a tie the earlier one: an arrow before the ring that crosses it.
        if d <= NEAR && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, handle));
        }
    }
    best.map(|b| b.1)
}

fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

fn inside(corners: &[Pos2], p: Pos2) -> bool {
    let side = |i: usize| {
        let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
        (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
    };
    let first = side(0);
    first != 0.0 && (1..corners.len()).all(|i| side(i) * first > 0.0)
}

pub(crate) fn draw(g: &Gizmo, camera: &Camera, rect: Rect, painter: &Painter, lit: Option<Handle>) {
    let Some(reach) = reach(g, camera, rect) else { return };
    let dark = Color32::from_black_alpha(140);
    for handle in Handle::ALL.into_iter().rev() {
        if handle == Handle::Turn && !g.turns {
            continue;
        }
        let color = if lit == Some(handle) { Color32::WHITE } else { handle.color() };
        let width = if lit == Some(handle) { 4.0 } else { 2.5 };
        let line: Vec<Option<Pos2>> = outline(handle, g, reach).into_iter().map(|p| camera.project(rect, p)).collect();
        if handle == Handle::Ground {
            if let Some(corners) = line.into_iter().collect::<Option<Vec<_>>>() {
                painter.add(Shape::convex_polygon(corners, color.gamma_multiply(0.45), Stroke::new(1.5, color)));
            }
            continue;
        }
        for w in line.windows(2) {
            let [Some(a), Some(b)] = w else { continue };
            painter.line_segment([*a, *b], Stroke::new(width + 2.0, dark));
            painter.line_segment([*a, *b], Stroke::new(width, color));
        }
        if handle == Handle::Turn {
            continue;
        }
        if let [Some(a), Some(b)] = line[..] {
            let along = b - a;
            // Seen from its end an arrow is a dot.
            if along.length() < 10.0 {
                painter.circle(b, 5.0, color, Stroke::new(1.0, dark));
            } else {
                let d = along.normalized();
                let side = Vec2::new(-d.y, d.x);
                painter.add(Shape::convex_polygon(vec![b + d * 12.0, b + side * 5.5, b - side * 5.5], color, Stroke::new(1.0, dark)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> (Gizmo, Camera, Rect) {
        let mut c = Camera::default();
        c.position = Vec3::new(-6.0, -8.0, 5.0);
        let (at, d) = ([1.0, 2.0, 0.5], Vec3::new(7.0, 10.0, -4.5));
        c.heading = -(d.x.atan2(d.y)).to_degrees();
        c.pitch = (d.z / d.length()).asin().to_degrees();
        (Gizmo { at, turns: true }, c, Rect::from_min_size(Pos2::new(40.0, 20.0), Vec2::new(900.0, 600.0)))
    }

    fn on_screen(c: &Camera, r: Rect, p: Vec3) -> Pos2 {
        c.project(r, p).unwrap()
    }

    #[test]
    fn each_handle_is_hit_where_it_is_drawn_and_nothing_beside() {
        let (g, c, r) = scene();
        let len = reach(&g, &c, r).unwrap();
        let at = Vec3::from(g.at);
        for (h, p) in [
            (Handle::East, at + Vec3::X * (0.9 * len)),
            (Handle::North, at + Vec3::Y * (0.9 * len)),
            (Handle::Up, at + Vec3::Z * (0.9 * len)),
            (Handle::Ground, at + Vec3::new(0.4, 0.4, 0.0) * len),
            (Handle::Turn, at + Vec3::new(-0.8, -0.6, 0.0) * (RING * len)),
        ] {
            assert_eq!(hit(&g, &c, r, on_screen(&c, r, p)), Some(h), "{h:?}");
        }
        assert_eq!(hit(&g, &c, r, on_screen(&c, r, at + Vec3::new(-0.6, 0.3, 0.0) * len)), None);
        let still = Gizmo { turns: false, ..g };
        assert_eq!(hit(&still, &c, r, on_screen(&c, r, at + Vec3::new(-0.8, -0.6, 0.0) * (RING * len))), None);
    }

    #[test]
    fn an_arrow_moves_along_its_axis_only_and_as_far_as_the_mouse() {
        let (g, c, r) = scene();
        let at = Vec3::from(g.at);
        for (h, axis) in [(Handle::East, Vec3::X), (Handle::North, Vec3::Y), (Handle::Up, Vec3::Z)] {
            let ray = |s: f32| c.ray(r, on_screen(&c, r, at + axis * s));
            let mut held = Held::begin(h, at, &ray(1.0)).unwrap();
            held.update(&ray(3.5));
            let d = Vec3::from(held.grip(DragPhase::Moved).by) - axis * 2.5;
            assert!(d.length() < 0.02, "{h:?}: {d:?}");
        }
    }

    #[test]
    fn the_square_moves_over_the_ground_and_keeps_the_height() {
        let (g, c, r) = scene();
        let at = Vec3::from(g.at);
        let ray = |x: f32, y: f32| c.ray(r, on_screen(&c, r, at + Vec3::new(x, y, 0.0)));
        let mut held = Held::begin(Handle::Ground, at, &ray(0.4, 0.4)).unwrap();
        held.update(&ray(2.4, -1.6));
        let by = held.grip(DragPhase::Moved).by;
        assert!((by[0] - 2.0).abs() < 0.02 && (by[1] + 2.0).abs() < 0.02 && by[2].abs() < 1e-3, "{by:?}");
        // Over the horizon it stays where it was.
        held.update(&Ray { origin: c.position, dir: Vec3::new(0.0, 0.8, 0.6) });
        assert_eq!(held.grip(DragPhase::Moved).by, by);
    }

    #[test]
    fn the_ring_turns_counter_clockwise_and_further_than_once_round() {
        let (g, c, r) = scene();
        let at = Vec3::from(g.at);
        let ray = |deg: f32| {
            let (s, co) = deg.to_radians().sin_cos();
            c.ray(r, on_screen(&c, r, at + Vec3::new(co, s, 0.0) * 1.5))
        };
        let mut held = Held::begin(Handle::Turn, at, &ray(10.0)).unwrap();
        for k in 1..=40 {
            held.update(&ray(10.0 + 10.0 * k as f32));
        }
        let grip = held.grip(DragPhase::Finished);
        assert!((grip.turn - 400.0).abs() < 0.5, "{}", grip.turn);
        assert_eq!(grip.by, [0.0; 3]);
    }

    #[test]
    fn handles_behind_the_camera_are_not_there() {
        let (g, mut c, r) = scene();
        c.heading += 180.0;
        c.pitch = 0.0;
        assert_eq!(hit(&g, &c, r, r.center()), None);
    }
}

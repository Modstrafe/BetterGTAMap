//! The free-fly camera: where it is, where it looks, and the mapping between
//! the 3D scene and the 2D view rectangle.

use crate::math::{heading_forward, heading_right, Mat4, Vec3};
use egui::{Pos2, Rect};

/// A ray from `origin` along the unit vector `dir`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }
}

/// Movement wanted this frame, each axis in -1..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fly {
    /// Along the view direction (W = +1, S = -1).
    pub forward: f32,
    /// Sideways (D = +1, A = -1).
    pub right: f32,
    /// Straight up or down in the world (E/Space = +1, Q/Ctrl = -1).
    pub up: f32,
    /// Shift held: four times faster.
    pub fast: bool,
}

/// The keys that matter to the camera, as held this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub w: bool,
    pub a: bool,
    pub s: bool,
    pub d: bool,
    pub e: bool,
    pub q: bool,
    pub space: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// The flying that the held keys ask for.
///
/// With Ctrl or Alt held the letters belong to shortcuts (Ctrl+S saves,
/// Ctrl+D duplicates, Alt orbits) and move nothing. The exception is Ctrl
/// while the right mouse button looks around (`looking`): there it flies down.
pub fn fly_from_keys(k: Keys, looking: bool) -> Fly {
    if (k.ctrl || k.alt) && !looking {
        return Fly { fast: k.shift, ..Fly::default() };
    }
    let axis = |pos: bool, neg: bool| (pos as i32 - neg as i32) as f32;
    Fly {
        forward: axis(k.w, k.s),
        right: axis(k.d, k.a),
        up: axis(k.e || k.space, k.q || (k.ctrl && looking)),
        fast: k.shift,
    }
}

pub const MIN_PITCH: f32 = -89.0;
pub const MAX_PITCH: f32 = 89.0;
pub const MIN_SPEED: f32 = 0.25;
pub const MAX_SPEED: f32 = 1000.0;
/// The nearest the near plane comes (metres).
pub const MIN_NEAR: f32 = 0.05;
/// The farthest the near plane goes when high up (metres).
pub const MAX_NEAR: f32 = 20.0;

/// A free-fly camera. Positions are metres in the scene (relative to the
/// place's origin); `heading` uses the game's convention (degrees
/// counter-clockwise from north); `pitch` is degrees above the horizon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    pub heading: f32,
    pub pitch: f32,
    /// Vertical field of view in degrees.
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
    /// Flying speed in metres per second (before Shift).
    pub speed: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            position: Vec3::new(0.0, -12.0, 7.0),
            heading: 0.0,
            pitch: -28.0,
            fov_y: 60.0,
            near: 0.05,
            far: 5000.0,
            speed: 6.0,
        }
    }
}

impl Camera {
    /// The unit view direction.
    pub fn forward(&self) -> Vec3 {
        let (s, c) = self.pitch.to_radians().sin_cos();
        heading_forward(self.heading) * c + Vec3::Z * s
    }

    /// The unit vector to the right of the view; always horizontal.
    pub fn right(&self) -> Vec3 {
        heading_right(self.heading)
    }

    /// The unit "up" of the picture.
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward())
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::view(self.position, self.right(), self.up(), self.forward())
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective(self.fov_y, aspect.max(1e-3), self.near, self.far)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view_matrix()
    }

    /// Where `p` appears in `rect` (egui points), or `None` when it is behind
    /// the camera or closer than the near plane. Points outside the rectangle
    /// are still returned; check `rect.contains` if that matters.
    pub fn project(&self, rect: Rect, p: Vec3) -> Option<Pos2> {
        let c = self.view_proj(aspect_of(rect)).mul_vec4([p.x, p.y, p.z, 1.0]);
        if c[3] < self.near {
            return None;
        }
        let (nx, ny) = (c[0] / c[3], c[1] / c[3]);
        Some(Pos2::new(
            rect.left() + (nx + 1.0) * 0.5 * rect.width(),
            rect.top() + (1.0 - ny) * 0.5 * rect.height(),
        ))
    }

    /// The ray from the camera through the screen point `pos` of `rect`.
    pub fn ray(&self, rect: Rect, pos: Pos2) -> Ray {
        let nx = (pos.x - rect.center().x) / (rect.width() * 0.5).max(1e-3);
        let ny = -(pos.y - rect.center().y) / (rect.height() * 0.5).max(1e-3);
        let t = (self.fov_y.to_radians() * 0.5).tan();
        let dir = self.forward() + self.right() * (nx * t * aspect_of(rect)) + self.up() * (ny * t);
        Ray { origin: self.position, dir: dir.normalized() }
    }

    /// Turns the view by a mouse movement in points.
    pub fn look(&mut self, dx: f32, dy: f32, degrees_per_point: f32) {
        self.heading = wrap_degrees(self.heading - dx * degrees_per_point);
        self.pitch = (self.pitch - dy * degrees_per_point).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Turns the camera about `pivot` by a mouse movement in points: the
    /// pivot stays where it is in the picture and at its distance, and the
    /// camera goes around it. With the pivot in the middle of the view this
    /// is the orbit of a modelling program.
    pub fn orbit(&mut self, pivot: Vec3, dx: f32, dy: f32, degrees_per_point: f32) {
        let rel = pivot - self.position;
        let (x, y, z) = (rel.dot(self.right()), rel.dot(self.up()), rel.dot(self.forward()));
        self.look(dx, dy, degrees_per_point);
        self.position = pivot - (self.right() * x + self.up() * y + self.forward() * z);
    }

    /// Slides the camera sideways and up or down by a mouse movement in
    /// points, so that what lies `distance` metres ahead follows the mouse in
    /// a view `view_height` points high.
    pub fn pan(&mut self, dx: f32, dy: f32, distance: f32, view_height: f32) {
        let per_point = 2.0 * distance.max(self.near) * (self.fov_y.to_radians() * 0.5).tan() / view_height.max(1.0);
        self.position += self.right() * (-dx * per_point) + self.up() * (dy * per_point);
    }

    /// How far ahead of the camera `p` lies (negative: behind it).
    pub fn depth_of(&self, p: Vec3) -> f32 {
        (p - self.position).dot(self.forward())
    }

    /// Moves for `dt` seconds.
    pub fn fly(&mut self, f: Fly, dt: f32) {
        let step = self.speed * if f.fast { 4.0 } else { 1.0 } * dt;
        let d = self.forward() * f.forward + self.right() * f.right + Vec3::Z * f.up;
        let len = d.length();
        if len > 1e-6 {
            // Diagonals are not faster than straight moves.
            self.position += d * (step / len.max(1.0));
        }
    }

    /// Multiplies the speed by 1.2 per wheel notch (negative slows down).
    pub fn change_speed(&mut self, notches: f32) {
        self.speed = (self.speed * 1.2f32.powf(notches)).clamp(MIN_SPEED, MAX_SPEED);
    }

    /// Sets the clip planes for a camera `height` metres above the ground
    /// that should see `far` metres: the near plane moves out by 1 cm per
    /// metre of height (between [`MIN_NEAR`] and [`MAX_NEAR`]), so the depth
    /// buffer still tells surfaces kilometres away apart.
    pub fn fit_clip(&mut self, height: f32, far: f32) {
        let h = if height.is_finite() { height.abs() } else { 0.0 };
        self.near = (h * 0.01).clamp(MIN_NEAR, MAX_NEAR);
        self.far = far.max(self.near * 100.0);
    }

    /// Puts the camera at `position` looking along `heading`, level.
    pub fn look_from(&mut self, position: Vec3, heading: f32) {
        self.position = position;
        self.heading = wrap_degrees(heading);
        self.pitch = 0.0;
    }

    /// Moves the camera, without turning it, to where all `points` just fit
    /// within `fill` (0..1) of the picture's width and height, in its middle:
    /// for pictures of one thing. Does nothing without points.
    pub fn fit_points(&mut self, points: impl Iterator<Item = Vec3>, aspect: f32, fill: f32) {
        let (f, r, u) = (self.forward(), self.right(), self.up());
        let ty = (self.fov_y.to_radians() * 0.5).tan() * fill.clamp(0.05, 1.0);
        let tx = ty * aspect.max(1e-3);
        // For each side of the picture the plane through it that touches the
        // points from outside; two opposite ones meet where the camera goes.
        let (mut high, mut low, mut nearest) = ([f32::MIN; 2], [f32::MAX; 2], f32::MAX);
        for p in points {
            let z = p.dot(f);
            nearest = nearest.min(z);
            for (k, (axis, t)) in [(r, tx), (u, ty)].into_iter().enumerate() {
                high[k] = high[k].max(p.dot(axis) - t * z);
                low[k] = low[k].min(p.dot(axis) + t * z);
            }
        }
        if nearest == f32::MAX {
            return;
        }
        let back = ((high[0] - low[0]) / (2.0 * tx)).max((high[1] - low[1]) / (2.0 * ty)).max(self.near * 2.0 - nearest);
        self.position = r * ((high[0] + low[0]) * 0.5) + u * ((high[1] + low[1]) * 0.5) - f * back;
    }

    /// Moves the camera back along its view direction so that the box
    /// `min..max` fills the view. A nearly level view is tilted down to 30
    /// degrees first, which reads better for a room seen from outside.
    pub fn frame_bounds(&mut self, min: Vec3, max: Vec3, aspect: f32) {
        let center = (min + max) * 0.5;
        let radius = ((max - min).length() * 0.5).max(0.5);
        if self.pitch > -15.0 {
            self.pitch = -30.0;
        }
        let half_y = (self.fov_y.to_radians() * 0.5).min(1.5);
        let half_x = (half_y.tan() * aspect.max(1e-3)).atan();
        let half = half_y.min(half_x);
        let dist = radius / half.sin() * 1.05;
        self.position = center - self.forward() * dist;
    }
}

/// Width / height of a rectangle, never zero.
pub fn aspect_of(rect: Rect) -> f32 {
    rect.width().max(1.0) / rect.height().max(1.0)
}

/// Keeps degrees within 0..360.
pub fn wrap_degrees(d: f32) -> f32 {
    let r = d.rem_euclid(360.0);
    if r >= 360.0 {
        0.0
    } else {
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_fitted_tightly_and_in_the_middle() {
        let mut c = Camera { heading: 145.0, pitch: -16.0, ..Camera::default() };
        let corners: Vec<Vec3> = (0..8).map(|k| Vec3::new([-1.0, 1.0][k & 1], [7.0, 12.0][k >> 1 & 1], [0.0, 1.5][k >> 2])).collect();
        for (w, h) in [(300.0, 100.0), (100.0, 300.0), (200.0, 200.0)] {
            c.fit_points(corners.iter().copied(), w / h, 0.9);
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
            let mut seen = Rect::NOTHING;
            for p in &corners {
                seen.extend_with(c.project(rect, *p).unwrap());
            }
            let (sx, sy) = (seen.width() / w, seen.height() / h);
            assert!((sx.max(sy) - 0.9).abs() < 1e-3, "{sx} {sy}");
            // The tight direction is in the middle to the point.
            let off = if sx > sy { seen.center().x - w * 0.5 } else { seen.center().y - h * 0.5 };
            assert!(off.abs() < 0.2, "{off}");
        }
        let before = c.position;
        c.fit_points(std::iter::empty(), 1.0, 0.9);
        assert_eq!(c.position, before);
    }
    use crate::math::{close, close3};
    use egui::vec2;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::new(100.0, 50.0), vec2(800.0, 400.0))
    }

    fn level_north(at: Vec3) -> Camera {
        Camera { position: at, heading: 0.0, pitch: 0.0, ..Camera::default() }
    }

    #[test]
    fn shortcut_keys_do_not_fly() {
        let held = |f: fn(&mut Keys)| {
            let mut k = Keys::default();
            f(&mut k);
            k
        };
        // Plain letters fly.
        let k = held(|k| {
            k.w = true;
            k.d = true;
            k.e = true;
        });
        assert_eq!(fly_from_keys(k, false), Fly { forward: 1.0, right: 1.0, up: 1.0, fast: false });
        assert_eq!(fly_from_keys(held(|k| k.s = true), false).forward, -1.0);
        assert_eq!(fly_from_keys(held(|k| k.space = true), false).up, 1.0);
        // Opposite keys cancel.
        let k = held(|k| {
            k.w = true;
            k.s = true;
            k.a = true;
            k.d = true;
        });
        assert_eq!(fly_from_keys(k, false), Fly::default());
        // Ctrl+S saves, Ctrl+D duplicates, Ctrl+A, Alt+anything: the camera stays.
        for with in [held(|k| k.ctrl = true), held(|k| k.alt = true)] {
            let k = Keys { w: true, a: true, s: false, d: false, q: true, space: true, ..with };
            assert_eq!(fly_from_keys(k, false), Fly::default(), "{k:?}");
            assert_eq!(fly_from_keys(Keys { s: true, shift: true, ..with }, false), Fly { fast: true, ..Fly::default() });
        }
        // While the right button looks around, Ctrl flies down and the letters still fly.
        let k = held(|k| {
            k.ctrl = true;
            k.w = true;
        });
        assert_eq!(fly_from_keys(k, true), Fly { forward: 1.0, right: 0.0, up: -1.0, fast: false });
        assert!(fly_from_keys(held(|k| k.shift = true), false).fast);
    }

    #[test]
    fn orbit_goes_around_the_pivot() {
        let r = rect();
        for (pivot, start) in [
            (Vec3::new(0.0, 0.0, 0.5), Camera::default()),
            (Vec3::new(4.0, 9.0, 2.0), Camera { position: Vec3::new(1.0, -3.0, 6.0), heading: 20.0, pitch: -35.0, ..Camera::default() }),
        ] {
            let mut c = start;
            let (dist, depth, on_screen) = ((pivot - c.position).length(), c.depth_of(pivot), c.project(r, pivot).unwrap());
            for (dx, dy) in [(40.0, 0.0), (-15.0, 25.0), (300.0, -60.0), (0.0, 80.0)] {
                c.orbit(pivot, dx, dy, 0.25);
                assert!(close((pivot - c.position).length(), dist, 1e-3), "distance kept");
                assert!(close(c.depth_of(pivot), depth, 1e-3));
                let now = c.project(r, pivot).unwrap();
                assert!((now - on_screen).length() < 0.05, "the pivot stays put in the picture: {now:?} vs {on_screen:?}");
            }
            assert!(c.position != start.position && c.heading != start.heading);
            assert!((MIN_PITCH..=MAX_PITCH).contains(&c.pitch));
        }
        // Dragging right takes the camera to the left of where it was: the scene turns with the mouse.
        let pivot = Vec3::new(0.0, 10.0, 0.0);
        let mut c = level_north(Vec3::ZERO);
        c.orbit(pivot, 100.0, 0.0, 0.25);
        assert!(c.position.x < -1.0 && close(c.position.z, 0.0, 1e-4));
        // Dragging down lifts it: more of the top is seen.
        let mut c = level_north(Vec3::ZERO);
        c.orbit(pivot, 0.0, 100.0, 0.25);
        assert!(c.position.z > 1.0 && c.pitch < -20.0);
        // Against the stops the camera does not flip over the top.
        for _ in 0..50 {
            c.orbit(pivot, 0.0, 100.0, 0.25);
        }
        assert_eq!(c.pitch, MIN_PITCH);
        assert!(close((pivot - c.position).length(), 10.0, 1e-2));
    }

    #[test]
    fn pan_makes_the_scene_follow_the_mouse() {
        let r = rect();
        let target = Vec3::new(2.0, 14.0, 1.0);
        for start in [level_north(Vec3::new(0.0, 0.0, 1.0)), Camera { position: Vec3::new(9.0, 3.0, 8.0), heading: 70.0, pitch: -25.0, ..Camera::default() }] {
            let mut c = start;
            let before = c.project(r, target).unwrap();
            c.pan(30.0, -12.0, c.depth_of(target), r.height());
            let after = c.project(r, target).unwrap();
            assert!(((after - before) - vec2(30.0, -12.0)).length() < 0.05, "{:?}", after - before);
            assert_eq!((c.heading, c.pitch), (start.heading, start.pitch));
            assert!(close(c.depth_of(target), start.depth_of(target), 1e-3));
        }
    }

    #[test]
    fn basis_is_orthonormal_and_right_handed() {
        for (h, p) in [(0.0, 0.0), (37.0, -20.0), (200.0, 60.0), (300.0, -89.0)] {
            let c = Camera { heading: h, pitch: p, ..Camera::default() };
            let (f, r, u) = (c.forward(), c.right(), c.up());
            assert!(close(f.length(), 1.0, 1e-5) && close(r.length(), 1.0, 1e-5) && close(u.length(), 1.0, 1e-5));
            assert!(close(f.dot(r), 0.0, 1e-5) && close(f.dot(u), 0.0, 1e-5) && close(r.dot(u), 0.0, 1e-5));
            assert!(close3(r.cross(f), u, 1e-5));
            assert!(u.z >= 0.0, "picture up never points down");
            assert!(close(r.z, 0.0, 1e-6), "no roll");
        }
    }

    #[test]
    fn a_known_point_lands_where_expected() {
        let cam = level_north(Vec3::new(0.0, 0.0, 1.5));
        let r = rect();
        // Straight ahead: the middle of the rectangle.
        let p = cam.project(r, Vec3::new(0.0, 10.0, 1.5)).unwrap();
        assert!(close(p.x, r.center().x, 1e-3) && close(p.y, r.center().y, 1e-3));
        // To the east (right) and above: right half, upper half.
        let p = cam.project(r, Vec3::new(2.0, 10.0, 3.0)).unwrap();
        assert!(p.x > r.center().x && p.y < r.center().y);
        // On the top edge of the view: fov 60, distance 10 -> 10*tan(30deg) above.
        let up = 10.0 * 30f32.to_radians().tan();
        let p = cam.project(r, Vec3::new(0.0, 10.0, 1.5 + up)).unwrap();
        assert!(close(p.y, r.top(), 1e-2));
        // Turned to face west (90), a point to the west is in the middle.
        let mut west = cam;
        west.heading = 90.0;
        let p = west.project(r, Vec3::new(-10.0, 0.0, 1.5)).unwrap();
        assert!(close(p.x, r.center().x, 1e-3));
        // North is then on the right-hand side.
        assert!(west.project(r, Vec3::new(-10.0, 3.0, 1.5)).unwrap().x > r.center().x);
        // Behind the camera: nothing.
        assert!(cam.project(r, Vec3::new(0.0, -5.0, 1.5)).is_none());
    }

    #[test]
    fn ray_and_project_are_inverse() {
        let r = rect();
        let cam = Camera { position: Vec3::new(3.0, -4.0, 6.0), heading: 25.0, pitch: -35.0, ..Camera::default() };
        for s in [Pos2::new(150.0, 70.0), r.center(), Pos2::new(880.0, 430.0), Pos2::new(512.3, 111.7)] {
            let ray = cam.ray(r, s);
            assert!(close(ray.dir.length(), 1.0, 1e-5));
            for t in [1.0, 7.5, 40.0] {
                let back = cam.project(r, ray.at(t)).unwrap();
                assert!(close(back.x, s.x, 2e-2) && close(back.y, s.y, 2e-2), "{s:?} -> {back:?}");
            }
        }
        // The middle ray is the view direction.
        assert!(close3(cam.ray(r, r.center()).dir, cam.forward(), 1e-5));
    }

    #[test]
    fn flying_moves_along_the_view() {
        let mut c = level_north(Vec3::ZERO);
        c.speed = 2.0;
        c.fly(Fly { forward: 1.0, ..Fly::default() }, 0.5);
        assert!(close3(c.position, Vec3::new(0.0, 1.0, 0.0), 1e-5));
        c.heading = 90.0;
        c.fly(Fly { forward: 1.0, fast: true, ..Fly::default() }, 0.5);
        assert!(close3(c.position, Vec3::new(-4.0, 1.0, 0.0), 1e-4));
        c.fly(Fly { up: -1.0, ..Fly::default() }, 1.0);
        assert!(close(c.position.z, -2.0, 1e-5));
        // Diagonal: same distance as straight.
        let before = c.position;
        c.fly(Fly { forward: 1.0, right: 1.0, ..Fly::default() }, 1.0);
        assert!(close((c.position - before).length(), 2.0, 1e-4));
    }

    #[test]
    fn looking_and_speed_limits() {
        let mut c = Camera::default();
        c.heading = 10.0;
        c.pitch = 0.0;
        // Mouse to the right turns clockwise (heading goes down), wraps.
        c.look(20.0, 0.0, 1.0);
        assert!(close(c.heading, 350.0, 1e-4));
        // Mouse down looks down, clamped.
        c.look(0.0, 500.0, 1.0);
        assert_eq!(c.pitch, MIN_PITCH);
        c.change_speed(1000.0);
        assert_eq!(c.speed, MAX_SPEED);
        c.change_speed(-1000.0);
        assert_eq!(c.speed, MIN_SPEED);
        c.look_from(Vec3::new(1.0, 2.0, 3.0), -90.0);
        assert_eq!(c.heading, 270.0);
        assert_eq!(c.pitch, 0.0);
        assert_eq!(wrap_degrees(360.0), 0.0);
    }

    #[test]
    fn clip_planes_for_a_big_map() {
        let mut c = Camera { position: Vec3::new(0.0, 0.0, 2.0), heading: 0.0, pitch: 0.0, ..Camera::default() };
        c.fit_clip(1.7, 20000.0);
        assert_eq!((c.near, c.far), (MIN_NEAR, 20000.0));
        c.fit_clip(500.0, 20000.0);
        assert!(close(c.near, 5.0, 1e-5));
        c.fit_clip(1e6, 20000.0);
        assert_eq!(c.near, MAX_NEAR);
        c.fit_clip(f32::NAN, 100.0);
        assert_eq!(c.near, MIN_NEAR);
        // A point 15 km ahead is in front and inside the depth range; one
        // beyond the far plane is outside it.
        c.fit_clip(2.0, 20000.0);
        let depth = |c: &Camera, p: Vec3| {
            let v = c.view_proj(2.0).mul_vec4([p.x, p.y, p.z, 1.0]);
            v[2] / v[3]
        };
        let d = depth(&c, Vec3::new(0.0, 15000.0, 0.0));
        assert!(d > 0.99 && d < 1.0, "{d}");
        assert!(depth(&c, Vec3::new(0.0, 25000.0, 0.0)) > 1.0);
        assert!(c.project(rect(), Vec3::new(0.0, 15000.0, 2.0)).is_some());
        // High up, two surfaces 1 km away and 2 m apart still get
        // different depths in a 24-bit buffer.
        c.fit_clip(600.0, 20000.0);
        let a = depth(&c, Vec3::new(0.0, 1000.0, 0.0));
        let b = depth(&c, Vec3::new(0.0, 1002.0, 0.0));
        assert!((b - a) * 0.5 * (1 << 24) as f32 > 4.0, "{a} {b}");
    }

    #[test]
    fn framing_shows_the_whole_box() {
        let r = rect();
        let (min, max) = (Vec3::new(-3.0, 2.0, 0.0), Vec3::new(5.0, 9.0, 2.5));
        for h in [0.0, 45.0, 180.0, 300.0] {
            let mut c = Camera { heading: h, ..Camera::default() };
            c.frame_bounds(min, max, aspect_of(r));
            for i in 0..8 {
                let p = Vec3::new(
                    if i & 1 == 0 { min.x } else { max.x },
                    if i & 2 == 0 { min.y } else { max.y },
                    if i & 4 == 0 { min.z } else { max.z },
                );
                let s = c.project(r, p).expect("in front");
                assert!(r.contains(s), "corner {p:?} at {s:?} outside for heading {h}");
            }
        }
    }
}

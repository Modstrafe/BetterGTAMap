//! Small vector and matrix math: just what the view needs.
//!
//! Matrices are column-major (`cols[column][row]`), as OpenGL expects, and act
//! on column vectors: `p' = M * p`.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// A 3D vector or point in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
    pub const X: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
    pub const Y: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
    pub const Z: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

    pub const fn new(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x, y, z }
    }

    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    /// The unit vector in the same direction, or zero for a (near) zero vector.
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 1e-12 {
            self / l
        } else {
            Vec3::ZERO
        }
    }

    pub fn min(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }

    pub fn max(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }

    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// Turns the vector about the vertical axis by `heading` degrees
    /// counter-clockwise (seen from above), like the editor's `geom::rotate`.
    pub fn rotated_z(self, heading_deg: f32) -> Vec3 {
        let (s, c) = heading_deg.to_radians().sin_cos();
        Vec3::new(self.x * c - self.y * s, self.x * s + self.y * c, self.z)
    }
}

impl From<[f32; 3]> for Vec3 {
    fn from(a: [f32; 3]) -> Vec3 {
        Vec3::new(a[0], a[1], a[2])
    }
}

impl From<Vec3> for [f32; 3] {
    fn from(v: Vec3) -> [f32; 3] {
        v.to_array()
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, s: f32) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Div<f32> for Vec3 {
    type Output = Vec3;
    fn div(self, s: f32) -> Vec3 {
        Vec3::new(self.x / s, self.y / s, self.z / s)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Vec3) {
        *self = *self + o;
    }
}

impl SubAssign for Vec3 {
    fn sub_assign(&mut self, o: Vec3) {
        *self = *self - o;
    }
}

/// The horizontal unit vector a heading points to: 0 = north (+y), 90 = west (-x).
pub fn heading_forward(heading_deg: f32) -> Vec3 {
    Vec3::Y.rotated_z(heading_deg)
}

/// The horizontal unit vector to the right of a heading: 0 = east (+x).
pub fn heading_right(heading_deg: f32) -> Vec3 {
    Vec3::X.rotated_z(heading_deg)
}

/// A 4x4 matrix, column-major.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub cols: [[f32; 4]; 4],
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4 {
        cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    /// Element at `row`, `col`.
    pub fn at(&self, row: usize, col: usize) -> f32 {
        self.cols[col][row]
    }

    pub fn translation(t: Vec3) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        m.cols[3] = [t.x, t.y, t.z, 1.0];
        m
    }

    pub fn scale(s: Vec3) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        m.cols[0][0] = s.x;
        m.cols[1][1] = s.y;
        m.cols[2][2] = s.z;
        m
    }

    /// Rotation about +z by `heading` degrees, counter-clockwise seen from above.
    pub fn rotation_z(heading_deg: f32) -> Mat4 {
        let (s, c) = heading_deg.to_radians().sin_cos();
        let mut m = Mat4::IDENTITY;
        m.cols[0] = [c, s, 0.0, 0.0];
        m.cols[1] = [-s, c, 0.0, 0.0];
        m
    }

    /// Translate * rotate about z * scale: places a unit object at `center`.
    pub fn trs(center: Vec3, heading_deg: f32, size: Vec3) -> Mat4 {
        Mat4::translation(center) * Mat4::rotation_z(heading_deg) * Mat4::scale(size)
    }

    /// A view matrix from the camera position and its right / up / forward
    /// unit vectors (orthonormal). Camera space: x right, y up, looking down -z.
    pub fn view(eye: Vec3, right: Vec3, up: Vec3, forward: Vec3) -> Mat4 {
        let b = -forward;
        Mat4 {
            cols: [
                [right.x, up.x, b.x, 0.0],
                [right.y, up.y, b.y, 0.0],
                [right.z, up.z, b.z, 0.0],
                [-right.dot(eye), -up.dot(eye), -b.dot(eye), 1.0],
            ],
        }
    }

    /// OpenGL perspective projection (clip z from -w to w), `fov_y` in degrees.
    pub fn perspective(fov_y_deg: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let f = 1.0 / (fov_y_deg.to_radians() / 2.0).tan();
        let nf = 1.0 / (near - far);
        Mat4 {
            cols: [
                [f / aspect, 0.0, 0.0, 0.0],
                [0.0, f, 0.0, 0.0],
                [0.0, 0.0, (far + near) * nf, -1.0],
                [0.0, 0.0, 2.0 * far * near * nf, 0.0],
            ],
        }
    }

    pub fn mul_vec4(&self, v: [f32; 4]) -> [f32; 4] {
        let mut r = [0.0; 4];
        for (row, out) in r.iter_mut().enumerate() {
            *out = (0..4).map(|c| self.cols[c][row] * v[c]).sum();
        }
        r
    }

    /// Transforms a point (w = 1) without a perspective divide.
    /// For a model-view-projection matrix: true when the box from `lo` to `hi`
    /// is certainly outside the view. It may say no for a box that is just
    /// outside a corner of it.
    pub fn misses_view(&self, lo: [f32; 3], hi: [f32; 3]) -> bool {
        // For each of the six planes: are all eight corners on its outer side?
        let mut outside = [true; 6];
        for n in 0..8 {
            let pick = |k: usize| if n >> k & 1 == 0 { lo[k] } else { hi[k] };
            let [x, y, z, w] = self.mul_vec4([pick(0), pick(1), pick(2), 1.0]);
            for (o, inside) in outside.iter_mut().zip([x >= -w, x <= w, y >= -w, y <= w, z >= -w, z <= w]) {
                *o &= !inside;
            }
        }
        outside.contains(&true)
    }

    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let r = self.mul_vec4([p.x, p.y, p.z, 1.0]);
        Vec3::new(r[0], r[1], r[2])
    }

    /// Transforms a direction (w = 0).
    pub fn transform_vector(&self, v: Vec3) -> Vec3 {
        let r = self.mul_vec4([v.x, v.y, v.z, 0.0]);
        Vec3::new(r[0], r[1], r[2])
    }

    /// The 16 numbers in column-major order, for `glUniformMatrix4fv`.
    pub fn to_cols_array(&self) -> [f32; 16] {
        let mut a = [0.0; 16];
        for c in 0..4 {
            a[c * 4..c * 4 + 4].copy_from_slice(&self.cols[c]);
        }
        a
    }
}

impl Mul for Mat4 {
    type Output = Mat4;
    fn mul(self, o: Mat4) -> Mat4 {
        let mut r = [[0.0f32; 4]; 4];
        for (c, col) in r.iter_mut().enumerate() {
            *col = self.mul_vec4(o.cols[c]);
        }
        Mat4 { cols: r }
    }
}

#[cfg(test)]
pub(crate) fn close(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

#[cfg(test)]
pub(crate) fn close3(a: Vec3, b: Vec3, eps: f32) -> bool {
    close(a.x, b.x, eps) && close(a.y, b.y, eps) && close(a.z, b.z, eps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_basics() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(-2.0, 0.5, 4.0);
        assert_eq!(a + b, Vec3::new(-1.0, 2.5, 7.0));
        assert_eq!(a - b, Vec3::new(3.0, 1.5, -1.0));
        assert_eq!(a * 2.0, Vec3::new(2.0, 4.0, 6.0));
        assert_eq!(-a, Vec3::new(-1.0, -2.0, -3.0));
        assert_eq!(a.dot(b), -2.0 + 1.0 + 12.0);
        // Right-handed: x cross y = z.
        assert_eq!(Vec3::X.cross(Vec3::Y), Vec3::Z);
        assert_eq!(Vec3::Y.cross(Vec3::Z), Vec3::X);
        let c = a.cross(b);
        assert!(close(c.dot(a), 0.0, 1e-5) && close(c.dot(b), 0.0, 1e-5));
        assert!(close(Vec3::new(3.0, 4.0, 0.0).length(), 5.0, 1e-6));
        assert!(close(a.normalized().length(), 1.0, 1e-6));
        assert_eq!(Vec3::ZERO.normalized(), Vec3::ZERO);
        assert_eq!(a.min(b), Vec3::new(-2.0, 0.5, 3.0));
        assert_eq!(a.max(b), Vec3::new(1.0, 2.0, 4.0));
    }

    #[test]
    fn headings_follow_the_game() {
        // 0 = north, 90 = west, 180 = south, 270 = east.
        assert!(close3(heading_forward(0.0), Vec3::Y, 1e-6));
        assert!(close3(heading_forward(90.0), -Vec3::X, 1e-6));
        assert!(close3(heading_forward(180.0), -Vec3::Y, 1e-6));
        assert!(close3(heading_forward(270.0), Vec3::X, 1e-6));
        // Right of north is east, right of west is north.
        assert!(close3(heading_right(0.0), Vec3::X, 1e-6));
        assert!(close3(heading_right(90.0), Vec3::Y, 1e-6));
        // Same as the editor's geom::rotate([0, 1], 90) = [-1, 0].
        let r = Vec3::new(0.0, 1.0, 5.0).rotated_z(90.0);
        assert!(close3(r, Vec3::new(-1.0, 0.0, 5.0), 1e-6));
    }

    #[test]
    fn matrix_products_and_transforms() {
        let t = Mat4::translation(Vec3::new(1.0, 2.0, 3.0));
        let r = Mat4::rotation_z(90.0);
        let s = Mat4::scale(Vec3::new(2.0, 3.0, 4.0));
        assert_eq!(Mat4::IDENTITY * t, t);
        assert_eq!(t * Mat4::IDENTITY, t);
        let p = Vec3::new(1.0, 0.0, 1.0);
        // Scale, then rotate, then translate.
        let m = Mat4::trs(Vec3::new(1.0, 2.0, 3.0), 90.0, Vec3::new(2.0, 3.0, 4.0));
        let manual = t.transform_point(r.transform_point(s.transform_point(p)));
        assert!(close3(m.transform_point(p), manual, 1e-5));
        // (2,0,4) turned 90 ccw is (0,2,4); moved: (1,4,7).
        assert!(close3(manual, Vec3::new(1.0, 4.0, 7.0), 1e-5));
        // Vectors ignore translation.
        assert!(close3(t.transform_vector(p), p, 1e-6));
        // Rotation agrees with Vec3::rotated_z.
        let q = Vec3::new(0.3, -1.2, 0.5);
        assert!(close3(Mat4::rotation_z(33.0).transform_point(q), q.rotated_z(33.0), 1e-5));
        // Column-major layout: translation sits in elements 12..15.
        let a = t.to_cols_array();
        assert_eq!(&a[12..16], &[1.0, 2.0, 3.0, 1.0]);
        assert_eq!(t.at(0, 3), 1.0);
        // Associativity on a sample.
        let lhs = (t * r) * s;
        let rhs = t * (r * s);
        for c in 0..4 {
            for row in 0..4 {
                assert!(close(lhs.cols[c][row], rhs.cols[c][row], 1e-5));
            }
        }
    }

    #[test]
    fn view_matrix_puts_the_eye_at_the_origin_looking_down_minus_z() {
        let eye = Vec3::new(10.0, -5.0, 2.0);
        // Looking north, level.
        let v = Mat4::view(eye, Vec3::X, Vec3::Z, Vec3::Y);
        assert!(close3(v.transform_point(eye), Vec3::ZERO, 1e-5));
        // A point 3 m north of the eye is 3 m in front: camera z = -3.
        assert!(close3(v.transform_point(eye + Vec3::Y * 3.0), Vec3::new(0.0, 0.0, -3.0), 1e-5));
        // East is camera right, up is camera up.
        assert!(close3(v.transform_point(eye + Vec3::X), Vec3::new(1.0, 0.0, 0.0), 1e-5));
        assert!(close3(v.transform_point(eye + Vec3::Z), Vec3::new(0.0, 1.0, 0.0), 1e-5));
    }

    #[test]
    fn perspective_maps_near_and_far_to_the_depth_range() {
        let p = Mat4::perspective(90.0, 2.0, 0.5, 100.0);
        let ndc = |v: Vec3| {
            let c = p.mul_vec4([v.x, v.y, v.z, 1.0]);
            Vec3::new(c[0] / c[3], c[1] / c[3], c[2] / c[3])
        };
        assert!(close(ndc(Vec3::new(0.0, 0.0, -0.5)).z, -1.0, 1e-5));
        assert!(close(ndc(Vec3::new(0.0, 0.0, -100.0)).z, 1.0, 1e-4));
        // fov 90: at distance 4 the top edge is y = 4; aspect 2: right edge x = 8.
        let top_right = ndc(Vec3::new(8.0, 4.0, -4.0));
        assert!(close(top_right.x, 1.0, 1e-5) && close(top_right.y, 1.0, 1e-5));
        // Points behind the camera get w < 0.
        assert!(p.mul_vec4([0.0, 0.0, 1.0, 1.0])[3] < 0.0);
    }

    #[test]
    fn boxes_outside_the_view_are_told_from_those_in_it() {
        let cam = crate::camera::Camera { position: Vec3::new(0.0, 0.0, 2.0), heading: 0.0, pitch: 0.0, ..Default::default() };
        let m = cam.view_proj(1.5);
        assert!(!m.misses_view([-1.0, 10.0, 0.0], [1.0, 12.0, 3.0]), "in front");
        assert!(m.misses_view([-1.0, -12.0, 0.0], [1.0, -10.0, 3.0]), "behind");
        assert!(m.misses_view([200.0, 10.0, 0.0], [210.0, 12.0, 3.0]), "far to the side");
        assert!(!m.misses_view([-500.0, -500.0, -1.0], [500.0, 500.0, 0.0]), "the ground around the camera");
        assert!(!m.misses_view([-1.0, -1.0, 0.0], [1.0, 1.0, 4.0]), "the camera is inside");
    }
}

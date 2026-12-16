//! Geometry built on the CPU: the unit box, the ground grid and the line
//! shapes (outlines, markers). No GL here, so all of it is unit-tested.

use crate::math::{heading_forward, heading_right, Vec3};
use crate::scene::{Marker, MarkerKind};
use egui::Color32;
use std::ops::Range;

/// A vertex of a lit triangle mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

/// A vertex of a line; colour is sRGB with straight (not premultiplied) alpha, 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
}

impl LineVertex {
    pub fn new(pos: Vec3, color: [f32; 4]) -> LineVertex {
        LineVertex { pos: pos.to_array(), color }
    }
}

/// Colour as straight-alpha floats 0..1 (sRGB values kept as they are).
pub fn rgba(c: Color32) -> [f32; 4] {
    // Color32 stores premultiplied alpha; undo it.
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0]
}

/// `c` with its alpha multiplied by `a`.
pub fn with_alpha(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
}

/// Mixes `a` towards `b` by `t` (0 = a, 1 = b), alpha included.
pub fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let mut r = [0.0; 4];
    for k in 0..4 {
        r[k] = a[k] + (b[k] - a[k]) * t;
    }
    r
}

/// A cube from -0.5 to 0.5 on each axis: 6 faces x 4 vertices with the face
/// normal (for flat shading), 12 triangles wound counter-clockwise when seen
/// from outside.
pub fn unit_box() -> (Vec<SolidVertex>, Vec<u32>) {
    // (normal, two in-face axes u and v with u x v = normal)
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ];
    let mut verts = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    for (n, u, v) in faces {
        let (n3, u3, v3) = (Vec3::from(n), Vec3::from(u), Vec3::from(v));
        let base = verts.len() as u32;
        for (su, sv) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            let p = n3 * 0.5 + u3 * su + v3 * sv;
            verts.push(SolidVertex { pos: p.to_array(), normal: n });
        }
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, idx)
}

/// The ground grid: lines every metre from `-half` to `half` metres in x and
/// y at height 0. Every `major_every`-th line is in the major range; the
/// others are minor. Alpha holds the line's strength; the shader fades it with
/// distance.
#[derive(Clone, Debug, PartialEq)]
pub struct GridLines {
    pub vertices: Vec<LineVertex>,
    pub minor: Range<usize>,
    pub major: Range<usize>,
}

pub fn grid_lines(half: i32, major_every: i32, color: Color32) -> GridLines {
    let c = rgba(color);
    let (minor_c, major_c) = (with_alpha(c, 0.35), with_alpha(c, 0.8));
    let h = half as f32;
    let mut minor = Vec::new();
    let mut major = Vec::new();
    for i in -half..=half {
        let f = i as f32;
        let (list, col) = if i % major_every == 0 { (&mut major, major_c) } else { (&mut minor, minor_c) };
        list.push(LineVertex::new(Vec3::new(f, -h, 0.0), col));
        list.push(LineVertex::new(Vec3::new(f, h, 0.0), col));
        list.push(LineVertex::new(Vec3::new(-h, f, 0.0), col));
        list.push(LineVertex::new(Vec3::new(h, f, 0.0), col));
    }
    let n_minor = minor.len();
    let mut vertices = minor;
    vertices.extend(major);
    GridLines { minor: 0..n_minor, major: n_minor..vertices.len(), vertices }
}

/// The eight corners of an oriented box. Bit 0 of the index picks +x, bit 1
/// +y (front), bit 2 +z (top), in the box's own frame.
pub fn box_corners(center: Vec3, size: Vec3, heading: f32) -> [Vec3; 8] {
    let h = size * 0.5;
    std::array::from_fn(|i| {
        let local = Vec3::new(
            if i & 1 == 0 { -h.x } else { h.x },
            if i & 2 == 0 { -h.y } else { h.y },
            if i & 4 == 0 { -h.z } else { h.z },
        );
        center + local.rotated_z(heading)
    })
}

/// The 12 edges of an oriented box, as line pairs.
pub fn box_edges(center: Vec3, size: Vec3, heading: f32, color: [f32; 4], out: &mut Vec<LineVertex>) {
    let c = box_corners(center, size, heading);
    for i in 0..8usize {
        for bit in [1usize, 2, 4] {
            if i & bit == 0 {
                out.push(LineVertex::new(c[i], color));
                out.push(LineVertex::new(c[i | bit], color));
            }
        }
    }
}

/// A tick on the top face from the middle to the front edge (shows the heading).
pub fn front_tick(center: Vec3, size: Vec3, heading: f32, color: [f32; 4], out: &mut Vec<LineVertex>) {
    let top = center + Vec3::new(0.0, 0.0, size.z * 0.5);
    let front = top + heading_forward(heading) * (size.y * 0.5);
    out.push(LineVertex::new(top + (front - top) * 0.4, color));
    out.push(LineVertex::new(front, color));
}

/// A cross over the top face (for boxes whose model failed).
pub fn top_cross(center: Vec3, size: Vec3, heading: f32, color: [f32; 4], out: &mut Vec<LineVertex>) {
    let c = box_corners(center, size, heading);
    out.extend([c[4], c[7], c[5], c[6]].map(|p| LineVertex::new(p, color)));
}

/// The line shape of a marker.
pub fn marker_lines(m: &Marker, out: &mut Vec<LineVertex>) {
    let col = rgba(m.color);
    let p = Vec3::from(m.position);
    let mut seg = |a: Vec3, b: Vec3| {
        out.push(LineVertex::new(a, col));
        out.push(LineVertex::new(b, col));
    };
    let lift = Vec3::new(0.0, 0.0, 0.02);
    match m.kind {
        MarkerKind::Origin => {
            seg(p + lift - Vec3::X, p + lift + Vec3::X);
            seg(p + lift - Vec3::Y, p + lift + Vec3::Y);
            seg(p, p + Vec3::Z * 2.0);
            // A small square around the foot.
            let s = 0.3;
            let q = [Vec3::new(-s, -s, 0.0), Vec3::new(s, -s, 0.0), Vec3::new(s, s, 0.0), Vec3::new(-s, s, 0.0)];
            for i in 0..4 {
                seg(p + lift + q[i], p + lift + q[(i + 1) % 4]);
            }
        }
        MarkerKind::Player => {
            let f = heading_forward(m.heading);
            let r = heading_right(m.heading);
            let base = p + lift;
            let (tip, l, rr) = (base + f * 0.8, base - f * 0.4 - r * 0.4, base - f * 0.4 + r * 0.4);
            seg(tip, l);
            seg(l, rr);
            seg(rr, tip);
            // Body and a short look line at eye height.
            seg(p, p + Vec3::Z * 1.8);
            let eye = p + Vec3::Z * 1.65;
            seg(eye, eye + f * 0.6);
        }
        MarkerKind::Spot => {}
        MarkerKind::Door => {
            let (w, hgt) = (0.45, 2.1);
            let a = p - Vec3::X * w;
            let b = p + Vec3::X * w;
            seg(a, a + Vec3::Z * hgt);
            seg(b, b + Vec3::Z * hgt);
            seg(a + Vec3::Z * hgt, b + Vec3::Z * hgt);
            seg(a, b);
        }
    }
}

/// Floats as little-endian bytes, for `glBufferData`.
pub fn f32_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// Indices as little-endian bytes.
pub fn u32_bytes(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// Floats per solid vertex: position, normal, colour.
pub const SOLID_FLOATS: usize = 9;

/// The colour of a vertex that has none of its own.
pub const WHITE3: [f32; 3] = [1.0, 1.0, 1.0];

/// Interleaves solid vertices as `px py pz nx ny nz r g b`.
pub fn solid_floats<'a>(v: impl IntoIterator<Item = (&'a [f32; 3], &'a [f32; 3], [f32; 3])>) -> Vec<f32> {
    v.into_iter()
        .flat_map(|(p, n, c)| [p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2]])
        .collect()
}

/// Floats per textured vertex: position, normal, colour, texture coordinate.
/// The first nine match [`SOLID_FLOATS`], so the solid shader's attribute
/// bindings carry over and only the extra `a_uv` at offset 36 bytes is added.
pub const TEXTURED_FLOATS: usize = 11;

/// Interleaves textured vertices as `px py pz nx ny nz r g b u v`.
pub fn textured_floats<'a>(v: impl IntoIterator<Item = (&'a [f32; 3], &'a [f32; 3], [f32; 3], &'a [f32; 2])>) -> Vec<f32> {
    v.into_iter()
        .flat_map(|(p, n, c, t)| [p[0], p[1], p[2], n[0], n[1], n[2], c[0], c[1], c[2], t[0], t[1]])
        .collect()
}

/// Floats per vertex of ground with four textures: `TEXTURED_FLOATS`, then three
/// bytes with the share of the first, second and third texture and one that is 0.
pub const LAYERED_FLOATS: usize = 12;

/// Adds the shares of the textures to what [`textured_floats`] made.
pub fn layered_floats(textured: &[f32], weights: &[[u8; 3]]) -> Vec<f32> {
    // the byte that is 0 is the one with the exponent: never a NaN
    let packed = |w: &[u8; 3]| f32::from_bits(u32::from_le_bytes([w[0], w[1], w[2], 0]));
    textured.chunks_exact(TEXTURED_FLOATS).zip(weights).flat_map(|(v, w)| v.iter().copied().chain([packed(w)])).collect()
}

/// Interleaves line vertices as `px py pz r g b a`.
pub fn line_floats(v: &[LineVertex]) -> Vec<f32> {
    v.iter()
        .flat_map(|l| [l.pos[0], l.pos[1], l.pos[2], l.color[0], l.color[1], l.color[2], l.color[3]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{close, close3};

    #[test]
    fn unit_box_counts_normals_and_winding() {
        let (v, idx) = unit_box();
        assert_eq!(v.len(), 24);
        assert_eq!(idx.len(), 36);
        assert!(idx.iter().all(|&i| (i as usize) < v.len()));
        for tri in idx.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(v[tri[k] as usize].pos));
            let n = Vec3::from(v[tri[0] as usize].normal);
            assert!(close(n.length(), 1.0, 1e-6));
            // All three corners share the face normal.
            for k in 1..3 {
                assert_eq!(v[tri[k] as usize].normal, v[tri[0] as usize].normal);
            }
            // Counter-clockwise from outside: the cross product points along the normal.
            let face = (b - a).cross(c - a);
            assert!(close3(face.normalized(), n, 1e-6), "winding of {tri:?}");
            // Every corner lies on the face plane at 0.5 out.
            for p in [a, b, c] {
                assert!(close(p.dot(n), 0.5, 1e-6));
                assert!(p.x.abs() <= 0.5 && p.y.abs() <= 0.5 && p.z.abs() <= 0.5);
            }
        }
        // Each axis direction appears once.
        let mut normals: Vec<[f32; 3]> = v.iter().map(|x| x.normal).collect();
        normals.dedup();
        assert_eq!(normals.len(), 6);
    }

    #[test]
    fn grid_counts_and_ranges() {
        let g = grid_lines(20, 10, Color32::WHITE);
        // 41 lines each way, 2 vertices each.
        assert_eq!(g.vertices.len(), 41 * 2 * 2);
        // Majors at -20, -10, 0, 10, 20.
        assert_eq!(g.major.len(), 5 * 2 * 2);
        assert_eq!(g.minor.len(), 36 * 2 * 2);
        assert_eq!(g.minor.end, g.major.start);
        assert!(g.vertices.iter().all(|v| v.pos[2] == 0.0));
        assert!(g.vertices[g.major.clone()].iter().all(|v| v.pos[0] % 10.0 == 0.0 || v.pos[1] % 10.0 == 0.0));
        // Majors are stronger than minors.
        assert!(g.vertices[g.major.start].color[3] > g.vertices[0].color[3]);
    }

    #[test]
    fn box_corners_and_edges() {
        let c = Vec3::new(1.0, 2.0, 3.0);
        let s = Vec3::new(4.0, 2.0, 1.0);
        let k = box_corners(c, s, 90.0);
        // Front-right-top corner: local (2, 1, 0.5) turned 90 -> (-1, 2, 0.5).
        assert!(close3(k[7], c + Vec3::new(-1.0, 2.0, 0.5), 1e-5));
        let mut e = Vec::new();
        box_edges(c, s, 90.0, [1.0; 4], &mut e);
        assert_eq!(e.len(), 24);
        // Every edge is as long as one of the sizes.
        for pair in e.chunks_exact(2) {
            let l = (Vec3::from(pair[1].pos) - Vec3::from(pair[0].pos)).length();
            assert!([4.0, 2.0, 1.0].iter().any(|&x| close(l, x, 1e-4)), "{l}");
        }
        let mut t = Vec::new();
        front_tick(c, s, 0.0, [1.0; 4], &mut t);
        assert_eq!(t.len(), 2);
        assert!(close3(Vec3::from(t[1].pos), Vec3::new(1.0, 3.0, 3.5), 1e-5));
        top_cross(c, s, 0.0, [1.0; 4], &mut t);
        assert_eq!(t.len(), 6);
    }

    #[test]
    fn markers_and_bytes() {
        let mut out = Vec::new();
        for m in [Marker::origin(), Marker::player([1.0, 2.0, 0.0], 90.0), Marker::door([0.0, 5.0, 0.0], "front")] {
            let before = out.len();
            marker_lines(&m, &mut out);
            assert!(out.len() > before && (out.len() - before) % 2 == 0);
        }
        // The player's arrow tip points west for heading 90.
        let mut p = Vec::new();
        marker_lines(&Marker::player([0.0; 3], 90.0), &mut p);
        assert!(close(p[0].pos[0], -0.8, 1e-5));
        assert_eq!(f32_bytes(&[1.0]), 1.0f32.to_le_bytes().to_vec());
        assert_eq!(u32_bytes(&[1, 2]).len(), 8);
        assert_eq!(line_floats(&p).len(), p.len() * 7);
        let (v, _) = unit_box();
        let f = solid_floats(v.iter().map(|x| (&x.pos, &x.normal, WHITE3)));
        assert_eq!(f.len(), 24 * SOLID_FLOATS);
        assert_eq!(&f[6..9], &[1.0, 1.0, 1.0], "the colour follows the normal");
    }

    #[test]
    fn textured_floats_layout() {
        let uv = [0.25, 0.75];
        let t = textured_floats(std::iter::once((&[1.0, 2.0, 3.0], &[0.0, 0.0, 1.0], [0.5, 0.6, 0.7], &uv)));
        assert_eq!(t.len(), TEXTURED_FLOATS);
        // First nine floats match the solid layout; the UV follows.
        assert_eq!(&t[0..3], &[1.0, 2.0, 3.0]);
        assert_eq!(&t[6..9], &[0.5, 0.6, 0.7]);
        assert_eq!(&t[9..11], &uv, "the texture coordinate follows the colour");
        assert!(TEXTURED_FLOATS > SOLID_FLOATS, "textured adds the uv past the solid layout");
    }

    #[test]
    fn layered_floats_keep_the_shares_as_bytes() {
        let uv = [0.25, 0.75];
        let t = textured_floats([(&[1.0; 3], &[0.0; 3], [1.0; 3], &uv), (&[2.0; 3], &[0.0; 3], [1.0; 3], &uv)]);
        let l = layered_floats(&t, &[[10, 20, 30], [255, 255, 255]]);
        assert_eq!(l.len(), 2 * LAYERED_FLOATS);
        assert_eq!((&l[..11], &l[12..23]), (&t[..11], &t[11..]));
        let bytes = f32_bytes(&l);
        assert_eq!(&bytes[44..48], &[10, 20, 30, 0]);
        assert_eq!(&bytes[92..96], &[255, 255, 255, 0]);
    }

    #[test]
    fn colours() {
        assert_eq!(rgba(Color32::from_rgb(255, 0, 0)), [1.0, 0.0, 0.0, 1.0]);
        let half = rgba(Color32::from_rgba_unmultiplied(200, 100, 0, 128));
        assert!(close(half[0], 200.0 / 255.0, 0.01) && close(half[3], 128.0 / 255.0, 1e-6));
        assert_eq!(mix([0.0; 4], [1.0; 4], 0.25), [0.25; 4]);
        assert_eq!(with_alpha([1.0; 4], 0.5)[3], 0.5);
    }
}

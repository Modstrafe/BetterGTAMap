//! Offscreen software rasteriser for a neutral `.mmscene`: a perspective,
//! z-buffered, optionally textured render of a placed world region to a PNG —
//! no GL context and no window, so an authentic textured 3D region can be
//! rendered and *visually* verified headlessly inside MapMaster Studio
//! (WORLD-02 acceptance render; REND-03 offscreen verification).
//!
//! The `.mmscene` format (little-endian) is written by the archive reader and
//! carries only world-space geometry (metres, Z up), UVs, indices and decoded
//! RGBA texture blocks — no asset names, hashes or keys:
//!
//! ```text
//! magic   : "MMSCENE1" (8 bytes)
//! u32       texture_count
//!   repeat: u32 mmtx_len, then mmtx bytes ("MMTX",1,u32 w,u32 h,RGBA8)
//! u32       mesh_count
//!   repeat: u32 vcount, then vcount*(f32 x,y,z, f32 u,v)   // world metres
//!           u32 icount, then icount*u32 indices
//!           i32 texture_index   (-1 = untextured)
//! ```
//!
//! Textures are optional: an untextured scene renders solid, shaded by a fixed
//! directional light, which verifies geometry and placement. A textured scene
//! samples the per-mesh diffuse. Nothing here is a wireframe or point cloud.

use image::{Rgb, RgbImage};

#[derive(Clone, Copy)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}
impl V3 {
    fn new(x: f32, y: f32, z: f32) -> V3 {
        V3 { x, y, z }
    }
    fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    fn scale(self, s: f32) -> V3 {
        V3::new(self.x * s, self.y * s, self.z * s)
    }
    fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn cross(self, o: V3) -> V3 {
        V3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-9 {
            self.scale(1.0 / l)
        } else {
            self
        }
    }
}

/// One decoded texture: RGBA8, row-major, `w*h*4` bytes.
struct Tex {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}
impl Tex {
    /// Nearest-texel sample; `u,v` in [0,1] with v pointing down.
    fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        if self.w == 0 || self.h == 0 {
            return [0.7, 0.7, 0.7];
        }
        let uu = u - u.floor();
        let vv = v - v.floor();
        let x = ((uu * self.w as f32) as u32).min(self.w - 1);
        let y = ((vv * self.h as f32) as u32).min(self.h - 1);
        let i = ((y * self.w + x) * 4) as usize;
        [
            self.rgba[i] as f32 / 255.0,
            self.rgba[i + 1] as f32 / 255.0,
            self.rgba[i + 2] as f32 / 255.0,
        ]
    }
}

struct Mesh {
    /// Interleaved per vertex: world x,y,z then u,v.
    verts: Vec<[f32; 5]>,
    indices: Vec<u32>,
    tex: i32,
}

/// A parsed scene: meshes in world space plus their textures.
pub struct Scene {
    meshes: Vec<Mesh>,
    textures: Vec<Tex>,
}

fn rd_u32(b: &[u8], p: &mut usize) -> Option<u32> {
    let v = b.get(*p..*p + 4)?;
    *p += 4;
    Some(u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}
fn rd_i32(b: &[u8], p: &mut usize) -> Option<i32> {
    rd_u32(b, p).map(|v| v as i32)
}
fn rd_f32(b: &[u8], p: &mut usize) -> Option<f32> {
    rd_u32(b, p).map(f32::from_bits)
}

impl Scene {
    /// Parse a `.mmscene` buffer. Returns an error string on any malformed field
    /// (every length is bounded against the remaining bytes, so a corrupt file
    /// cannot over-allocate).
    pub fn parse(b: &[u8]) -> Result<Scene, String> {
        if b.len() < 12 || &b[0..8] != b"MMSCENE1" {
            return Err("not an MMSCENE1 file".into());
        }
        let mut p = 8usize;
        let tcount = rd_u32(b, &mut p).ok_or("short texture count")? as usize;
        if tcount > 1_000_000 {
            return Err("texture count out of range".into());
        }
        let mut textures = Vec::with_capacity(tcount.min(1024));
        for _ in 0..tcount {
            let len = rd_u32(b, &mut p).ok_or("short texture length")? as usize;
            let blob = b.get(p..p + len).ok_or("texture blob out of range")?;
            p += len;
            // mmtx: "MMTX",1,u32 w,u32 h,RGBA8
            if blob.len() < 13 || &blob[0..4] != b"MMTX" {
                return Err("bad mmtx magic".into());
            }
            let w = u32::from_le_bytes([blob[5], blob[6], blob[7], blob[8]]);
            let h = u32::from_le_bytes([blob[9], blob[10], blob[11], blob[12]]);
            let need = 13usize + (w as usize) * (h as usize) * 4;
            if blob.len() < need {
                return Err("mmtx pixel data truncated".into());
            }
            textures.push(Tex { w, h, rgba: blob[13..need].to_vec() });
        }
        let mcount = rd_u32(b, &mut p).ok_or("short mesh count")? as usize;
        if mcount > 10_000_000 {
            return Err("mesh count out of range".into());
        }
        let mut meshes = Vec::with_capacity(mcount.min(65536));
        for _ in 0..mcount {
            let vcount = rd_u32(b, &mut p).ok_or("short vertex count")? as usize;
            if vcount > 50_000_000 {
                return Err("vertex count out of range".into());
            }
            let mut verts = Vec::with_capacity(vcount.min(1 << 20));
            for _ in 0..vcount {
                let x = rd_f32(b, &mut p).ok_or("short vertex")?;
                let y = rd_f32(b, &mut p).ok_or("short vertex")?;
                let z = rd_f32(b, &mut p).ok_or("short vertex")?;
                let u = rd_f32(b, &mut p).ok_or("short vertex")?;
                let v = rd_f32(b, &mut p).ok_or("short vertex")?;
                verts.push([x, y, z, u, v]);
            }
            let icount = rd_u32(b, &mut p).ok_or("short index count")? as usize;
            if icount > 150_000_000 {
                return Err("index count out of range".into());
            }
            let mut indices = Vec::with_capacity(icount.min(1 << 21));
            for _ in 0..icount {
                indices.push(rd_u32(b, &mut p).ok_or("short index")?);
            }
            let tex = rd_i32(b, &mut p).ok_or("short texture index")?;
            meshes.push(Mesh { verts, indices, tex });
        }
        Ok(Scene { meshes, textures })
    }

    /// Total vertices / triangles across all meshes (for reporting).
    pub fn stats(&self) -> (usize, usize, usize, usize) {
        let v: usize = self.meshes.iter().map(|m| m.verts.len()).sum();
        let t: usize = self.meshes.iter().map(|m| m.indices.len() / 3).sum();
        let textured = self.meshes.iter().filter(|m| m.tex >= 0).count();
        (self.meshes.len(), v, t, textured)
    }

    /// World-space axis-aligned bounds across the meshes in `which` (all when
    /// empty).
    fn bounds_of(&self, which: &[usize]) -> Option<(V3, V3)> {
        let mut lo = V3::new(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = V3::new(f32::MIN, f32::MIN, f32::MIN);
        let mut any = false;
        let iter: Vec<&Mesh> = if which.is_empty() {
            self.meshes.iter().collect()
        } else {
            which.iter().filter_map(|&i| self.meshes.get(i)).collect()
        };
        for m in iter {
            for v in &m.verts {
                any = true;
                lo.x = lo.x.min(v[0]);
                lo.y = lo.y.min(v[1]);
                lo.z = lo.z.min(v[2]);
                hi.x = hi.x.max(v[0]);
                hi.y = hi.y.max(v[1]);
                hi.z = hi.z.max(v[2]);
            }
        }
        any.then_some((lo, hi))
    }

    /// Render to a `px`-by-`px` PNG image from an elevated 3/4 view framing the
    /// region. World is Z-up. With `solo = Some(i)`, draws and frames only mesh
    /// `i` (for inspecting one drawable). Returns the image and the triangle
    /// count actually drawn (after clipping/culling).
    pub fn render(&self, px: u32, solo: Option<usize>) -> (RgbImage, usize) {
        let px = px.clamp(64, 8192);
        let bg = Rgb([16, 18, 24]);
        let mut img = RgbImage::from_pixel(px, px, bg);
        let which: Vec<usize> = match solo {
            Some(i) if i < self.meshes.len() => vec![i],
            Some(_) => return (img, 0),
            None => Vec::new(),
        };
        let (lo, hi) = match self.bounds_of(&which) {
            Some(b) => b,
            None => return (img, 0),
        };
        let center = lo.add(hi).scale(0.5);
        let diag = hi.sub(lo).len().max(1.0);

        // Camera: elevated 3/4 view, world up = +Z.
        let up = V3::new(0.0, 0.0, 1.0);
        let az = 45.0f32.to_radians();
        let el = 32.0f32.to_radians();
        let dir = V3::new(el.cos() * az.cos(), el.cos() * az.sin(), el.sin());
        let eye = center.add(dir.scale(diag * 1.15));
        let fwd = center.sub(eye).norm();
        let right = fwd.cross(up).norm();
        let camup = right.cross(fwd).norm();

        let fov = 42.0f32.to_radians();
        let focal = 1.0 / (fov * 0.5).tan();
        let near = diag * 1e-3;
        let light = V3::new(0.4, 0.5, 0.75).norm();

        let mut zbuf = vec![f32::INFINITY; (px * px) as usize];
        let w = px as f32;
        // Project a world point to (screen_x, screen_y, depth), or None if behind.
        let project = |pw: V3| -> Option<(f32, f32, f32)> {
            let rel = pw.sub(eye);
            let cz = rel.dot(fwd);
            if cz <= near {
                return None;
            }
            let cx = rel.dot(right);
            let cy = rel.dot(camup);
            let sx = (cx / cz * focal * 0.5 + 0.5) * w;
            let sy = (1.0 - (cy / cz * focal * 0.5 + 0.5)) * w;
            Some((sx, sy, cz))
        };

        let mut drawn = 0usize;
        let render_set: Vec<&Mesh> = if which.is_empty() {
            self.meshes.iter().collect()
        } else {
            which.iter().filter_map(|&i| self.meshes.get(i)).collect()
        };
        for m in render_set {
            let tex = if m.tex >= 0 { self.textures.get(m.tex as usize) } else { None };
            for tri in m.indices.chunks_exact(3) {
                let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                let (Some(&a), Some(&b), Some(&c)) =
                    (m.verts.get(ia), m.verts.get(ib), m.verts.get(ic))
                else {
                    continue;
                };
                let wa = V3::new(a[0], a[1], a[2]);
                let wb = V3::new(b[0], b[1], b[2]);
                let wc = V3::new(c[0], c[1], c[2]);
                // Flat shade from the world-space face normal.
                let n = wb.sub(wa).cross(wc.sub(wa)).norm();
                let diff = n.dot(light).abs();
                let shade = 0.30 + 0.70 * diff;

                let (Some(pa), Some(pb), Some(pc)) = (project(wa), project(wb), project(wc)) else {
                    continue;
                };
                // Screen-space bounding box.
                let minx = pa.0.min(pb.0).min(pc.0).floor().max(0.0) as i32;
                let maxx = pa.0.max(pb.0).max(pc.0).ceil().min(w - 1.0) as i32;
                let miny = pa.1.min(pb.1).min(pc.1).floor().max(0.0) as i32;
                let maxy = pa.1.max(pb.1).max(pc.1).ceil().min(w - 1.0) as i32;
                if minx > maxx || miny > maxy {
                    continue;
                }
                // Edge-function area; skip degenerate/back-to-front handled by |n·l|.
                let area = (pb.0 - pa.0) * (pc.1 - pa.1) - (pb.1 - pa.1) * (pc.0 - pa.0);
                if area.abs() < 1e-6 {
                    continue;
                }
                let inv_area = 1.0 / area;
                // Perspective-correct interpolation helpers.
                let (iza, izb, izc) = (1.0 / pa.2, 1.0 / pb.2, 1.0 / pc.2);
                let mut hit = false;
                for y in miny..=maxy {
                    for x in minx..=maxx {
                        let fx = x as f32 + 0.5;
                        let fy = y as f32 + 0.5;
                        // Barycentric via edge functions.
                        let l0 = ((pb.0 - fx) * (pc.1 - fy) - (pb.1 - fy) * (pc.0 - fx)) * inv_area;
                        let l1 = ((pc.0 - fx) * (pa.1 - fy) - (pc.1 - fy) * (pa.0 - fx)) * inv_area;
                        let l2 = 1.0 - l0 - l1;
                        if l0 < 0.0 || l1 < 0.0 || l2 < 0.0 {
                            continue;
                        }
                        let iz = l0 * iza + l1 * izb + l2 * izc;
                        if iz <= 0.0 {
                            continue;
                        }
                        let depth = 1.0 / iz;
                        let idx = (y as u32 * px + x as u32) as usize;
                        if depth >= zbuf[idx] {
                            continue;
                        }
                        zbuf[idx] = depth;
                        hit = true;
                        let base = if let Some(t) = tex {
                            // Perspective-correct UV.
                            let u = (l0 * a[3] * iza + l1 * b[3] * izb + l2 * c[3] * izc) * depth;
                            let v = (l0 * a[4] * iza + l1 * b[4] * izb + l2 * c[4] * izc) * depth;
                            t.sample(u, v)
                        } else {
                            [0.72, 0.73, 0.76]
                        };
                        let col = [
                            (base[0] * shade * 255.0).clamp(0.0, 255.0) as u8,
                            (base[1] * shade * 255.0).clamp(0.0, 255.0) as u8,
                            (base[2] * shade * 255.0).clamp(0.0, 255.0) as u8,
                        ];
                        img.put_pixel(x as u32, y as u32, Rgb(col));
                    }
                }
                if hit {
                    drawn += 1;
                }
            }
        }
        (img, drawn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal single-triangle mmscene (one untextured mesh).
    fn one_triangle() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"MMSCENE1");
        b.extend_from_slice(&0u32.to_le_bytes()); // 0 textures
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 mesh
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 verts
        for v in [
            [0.0f32, 0.0, 0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0, 1.0, 0.0],
            [0.0, 10.0, 5.0, 0.0, 1.0],
        ] {
            for f in v {
                b.extend_from_slice(&f.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 indices
        for i in [0u32, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&(-1i32).to_le_bytes()); // untextured
        b
    }

    #[test]
    fn parses_and_reports_stats() {
        let s = Scene::parse(&one_triangle()).unwrap();
        let (meshes, verts, tris, textured) = s.stats();
        assert_eq!((meshes, verts, tris, textured), (1, 3, 1, 0));
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(Scene::parse(b"NOPE____").is_err());
    }

    #[test]
    fn renders_some_pixels() {
        let s = Scene::parse(&one_triangle()).unwrap();
        let (img, drawn) = s.render(128, None);
        assert_eq!(drawn, 1, "the single triangle is drawn");
        let bg = Rgb([16, 18, 24]);
        let painted = img.pixels().filter(|p| **p != bg).count();
        assert!(painted > 20, "a 10 m triangle fills several pixels, got {painted}");
        assert_eq!(img.dimensions(), (128, 128));
    }

    #[test]
    fn textured_scene_samples_texture() {
        // 2x2 red texture; a quad should render red-ish pixels.
        let mut b = Vec::new();
        b.extend_from_slice(b"MMSCENE1");
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 texture
        let mut mmtx = Vec::new();
        mmtx.extend_from_slice(b"MMTX");
        mmtx.push(1);
        mmtx.extend_from_slice(&2u32.to_le_bytes());
        mmtx.extend_from_slice(&2u32.to_le_bytes());
        for _ in 0..4 {
            mmtx.extend_from_slice(&[220u8, 20, 20, 255]);
        }
        b.extend_from_slice(&(mmtx.len() as u32).to_le_bytes());
        b.extend_from_slice(&mmtx);
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 mesh
        b.extend_from_slice(&4u32.to_le_bytes()); // 4 verts
        for v in [
            [0.0f32, 0.0, 0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0, 1.0, 0.0],
            [20.0, 20.0, 0.0, 1.0, 1.0],
            [0.0, 20.0, 0.0, 0.0, 1.0],
        ] {
            for f in v {
                b.extend_from_slice(&f.to_le_bytes());
            }
        }
        b.extend_from_slice(&6u32.to_le_bytes());
        for i in [0u32, 1, 2, 0, 2, 3] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&0i32.to_le_bytes()); // texture 0
        let s = Scene::parse(&b).unwrap();
        let (img, drawn) = s.render(128, None);
        assert!(drawn >= 1);
        let reddish = img
            .pixels()
            .filter(|p| p.0[0] > p.0[1] + 20 && p.0[0] > p.0[2] + 20)
            .count();
        assert!(reddish > 20, "textured quad shows red pixels, got {reddish}");
    }

    /// A clearly SYNTHETIC fixture (not an authentic GTA VI asset, per
    /// `docs/TESTING.md`): a unit-ish cube, 8 verts and 12 triangles, built from
    /// the given corner span. Untextured so the render is pure geometry + flat
    /// shading.
    fn synthetic_cube(lo: f32, hi: f32) -> Vec<u8> {
        let v = |x: f32, y: f32, z: f32| [x, y, z, 0.0, 0.0];
        let verts = [
            v(lo, lo, lo), // 0
            v(hi, lo, lo), // 1
            v(hi, hi, lo), // 2
            v(lo, hi, lo), // 3
            v(lo, lo, hi), // 4
            v(hi, lo, hi), // 5
            v(hi, hi, hi), // 6
            v(lo, hi, hi), // 7
        ];
        // Two triangles per face; winding is irrelevant (shading uses |n·l|).
        let idx: [u32; 36] = [
            0, 1, 2, 0, 2, 3, // bottom (z=lo)
            4, 6, 5, 4, 7, 6, // top (z=hi)
            0, 5, 1, 0, 4, 5, // y=lo
            3, 2, 6, 3, 6, 7, // y=hi
            0, 3, 7, 0, 7, 4, // x=lo
            1, 5, 6, 1, 6, 2, // x=hi
        ];
        let mut b = Vec::new();
        b.extend_from_slice(b"MMSCENE1");
        b.extend_from_slice(&0u32.to_le_bytes()); // 0 textures
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 mesh
        b.extend_from_slice(&(verts.len() as u32).to_le_bytes());
        for vv in verts {
            for f in vv {
                b.extend_from_slice(&f.to_le_bytes());
            }
        }
        b.extend_from_slice(&(idx.len() as u32).to_le_bytes());
        for i in idx {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&(-1i32).to_le_bytes()); // untextured
        b
    }

    /// Coarse `g`x`g` occupancy grid over the image: a cell is `true` when more
    /// than a quarter of its pixels differ from the background. This silhouette
    /// signature is stable against single-pixel jitter but catches any change to
    /// projection, framing, culling or the z-buffer.
    fn occupancy(img: &RgbImage, g: u32) -> Vec<bool> {
        let bg = Rgb([16, 18, 24]);
        let (w, h) = img.dimensions();
        let (cw, ch) = (w / g, h / g);
        let mut cells = Vec::with_capacity((g * g) as usize);
        for gy in 0..g {
            for gx in 0..g {
                let (mut painted, mut total) = (0u32, 0u32);
                for y in gy * ch..(gy + 1) * ch {
                    for x in gx * cw..(gx + 1) * cw {
                        total += 1;
                        if *img.get_pixel(x, y) != bg {
                            painted += 1;
                        }
                    }
                }
                cells.push(painted * 4 > total);
            }
        }
        cells
    }

    #[test]
    fn synthetic_cube_render_is_a_stable_centred_silhouette() {
        let s = Scene::parse(&synthetic_cube(-5.0, 5.0)).unwrap();
        let (img, drawn) = s.render(256, None);

        // A solid cube: the three faces toward the camera are drawn (back faces
        // are overdrawn but still register a hit before being occluded), so at
        // least the visible half.
        assert!(drawn >= 6, "a cube shows several faces, drew {drawn}");
        assert_eq!(img.dimensions(), (256, 256));

        // Determinism: the software rasteriser must be byte-for-byte reproducible
        // (no hashed iteration order, no uninitialised reads) — the core property
        // a visual-regression baseline relies on.
        let (img2, drawn2) = s.render(256, None);
        assert_eq!(drawn, drawn2);
        assert_eq!(img.as_raw(), img2.as_raw(), "render is not deterministic");

        // Silhouette signature: the cube sits in the middle of the frame. The
        // four centre cells are painted; the four frame corners are background
        // (the 1.15x framing margin keeps the solid clear of the edges).
        let g = 8u32;
        let cells = occupancy(&img, g);
        let at = |gx: u32, gy: u32| cells[(gy * g + gx) as usize];
        for (gx, gy) in [(3, 3), (4, 3), (3, 4), (4, 4)] {
            assert!(at(gx, gy), "centre cell ({gx},{gy}) should be painted");
        }
        for (gx, gy) in [(0, 0), (g - 1, 0), (0, g - 1), (g - 1, g - 1)] {
            assert!(!at(gx, gy), "corner cell ({gx},{gy}) should be empty");
        }

        // The painted silhouette covers a sane fraction of the frame — enough to
        // be a solid, far from filling it.
        let painted = img.pixels().filter(|p| **p != Rgb([16, 18, 24])).count();
        let frac = painted as f32 / (256.0 * 256.0);
        assert!((0.08..0.75).contains(&frac), "cube covers {frac:.3} of frame");
    }

    #[test]
    fn solo_render_of_a_missing_mesh_is_blank() {
        let s = Scene::parse(&synthetic_cube(-5.0, 5.0)).unwrap();
        let (_img, drawn) = s.render(128, Some(9));
        assert_eq!(drawn, 0, "soloing an out-of-range mesh draws nothing");
    }
}

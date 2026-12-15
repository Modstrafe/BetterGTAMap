//! Load a neutral `.mmscene` (authentic world geometry + diffuse textures,
//! written by the archive reader) into the renderer's own scene types, so the
//! same interactive glow viewport that draws the map tiles also draws an
//! authentic world region. This is the bridge from the offscreen-verified
//! `.mmscene` to the live MapMaster Studio viewport (not the software
//! rasteriser, which only verifies).
//!
//! `.mmscene` format (little-endian), as written by `gamefiles-toc region-scene`
//! and consumed by [`crate::sceneraster`]:
//!
//! ```text
//! magic   : "MMSCENE1" (8 bytes)
//! u32 texture_count
//!   per texture: u32 byte_len, then an .mmtx blob
//!                ("MMTX", 1, u32 w, u32 h, w*h*4 RGBA8)
//! u32 mesh_count
//!   per mesh: u32 vcount, vcount * (f32 x, y, z, u, v),
//!             u32 icount, icount * u32 index,
//!             i32 texture_index (-1 = untextured)
//! ```
//!
//! Positions are world metres. Meshes carry no normals (the source drawable's
//! are not re-exported here), so flat per-face normals are generated while the
//! per-vertex UVs are preserved — correct for flat-shaded textured geometry.
//! The whole region is recentred on its bounding-box centre via each instance's
//! offset, so it sits around the view origin without copying vertex data.

use eframe::egui;
use std::sync::Arc;
use vodka_view3d::scene::TextureData;
use vodka_view3d::{MeshData, MeshInstance};

/// A parsed `.mmscene`, ready to hand to the viewport.
pub struct WorldScene {
    /// One instance per source placement, in renderer scene types.
    pub instances: Vec<MeshInstance>,
    /// World-space bounds of all geometry, or `None` if empty.
    pub bounds: Option<([f32; 3], [f32; 3])>,
    /// How many instances carry a decoded diffuse texture.
    pub textured: usize,
    /// Distinct textures decoded.
    pub textures: usize,
}

impl WorldScene {
    /// The instances where they are in the world, for the view of a place at
    /// `place` (`scene = world - place + [0, 0, 1]`, see `scene3d`).
    pub fn placed(&self, place: [f64; 3]) -> Vec<MeshInstance> {
        let offset = crate::scene3d::world_to_scene(place, [0.0; 3]);
        self.instances.iter().map(|i| MeshInstance { offset, ..i.clone() }).collect()
    }

    /// The middle of it in the world, at the height of its lowest point.
    pub fn middle(&self) -> Option<[f64; 3]> {
        let (lo, hi) = self.bounds?;
        Some([(lo[0] + hi[0]) as f64 * 0.5, (lo[1] + hi[1]) as f64 * 0.5, lo[2] as f64])
    }
}

struct Cursor<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Cursor<'a> {
    fn new(b: &'a [u8]) -> Cursor<'a> {
        Cursor { b, p: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.p + n > self.b.len() {
            return Err(format!("truncated: want {n} bytes at {}, have {}", self.p, self.b.len() - self.p));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
}

/// A hard cap on a single mesh's vertex/index count, so a corrupt length field
/// cannot make the loader allocate wildly. Authentic region drawables are well
/// under this.
const MAX_ELEMS: u32 = 8_000_000;

/// Parse a `.mmscene` buffer into renderer scene instances. Validates every
/// field and every built mesh; returns an error string on any malformed input
/// rather than panicking.
pub fn load_mmscene(bytes: &[u8]) -> Result<WorldScene, String> {
    let mut c = Cursor::new(bytes);
    if c.take(8)? != b"MMSCENE1" {
        return Err("not an MMSCENE1 file (bad magic)".into());
    }

    // Texture table.
    let tex_count = c.u32()?;
    if tex_count > 100_000 {
        return Err(format!("implausible texture count {tex_count}"));
    }
    let mut textures: Vec<Arc<TextureData>> = Vec::with_capacity(tex_count as usize);
    for i in 0..tex_count {
        let len = c.u32()? as usize;
        let blob = c.take(len)?;
        let t = TextureData::from_mmtx(blob).map_err(|e| format!("texture {i}: {e}"))?;
        textures.push(Arc::new(t));
    }

    // Meshes.
    let mesh_count = c.u32()?;
    if mesh_count > 10_000_000 {
        return Err(format!("implausible mesh count {mesh_count}"));
    }

    // First pass: read raw verts/indices and accumulate world bounds.
    struct Raw {
        verts: Vec<[f32; 5]>,
        idx: Vec<u32>,
        tex: i32,
    }
    let mut raws: Vec<Raw> = Vec::with_capacity(mesh_count as usize);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut any = false;
    for m in 0..mesh_count {
        let vcount = c.u32()?;
        if vcount > MAX_ELEMS {
            return Err(format!("mesh {m}: implausible vertex count {vcount}"));
        }
        let mut verts = Vec::with_capacity(vcount as usize);
        for _ in 0..vcount {
            let v = [c.f32()?, c.f32()?, c.f32()?, c.f32()?, c.f32()?];
            for k in 0..3 {
                if !v[k].is_finite() {
                    return Err(format!("mesh {m}: non-finite position"));
                }
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
            any = true;
            verts.push(v);
        }
        let icount = c.u32()?;
        if icount > MAX_ELEMS {
            return Err(format!("mesh {m}: implausible index count {icount}"));
        }
        if icount % 3 != 0 {
            return Err(format!("mesh {m}: {icount} indices is not whole triangles"));
        }
        let mut idx = Vec::with_capacity(icount as usize);
        for _ in 0..icount {
            let i = c.u32()?;
            if i >= vcount {
                return Err(format!("mesh {m}: index {i} out of range ({vcount} verts)"));
            }
            idx.push(i);
        }
        let tex = c.i32()?;
        if tex >= tex_count as i32 {
            return Err(format!("mesh {m}: texture index {tex} out of range ({tex_count})"));
        }
        raws.push(Raw { verts, idx, tex });
    }

    let bounds = any.then_some((lo, hi));
    // Recentre the region on its bounding-box centre so it sits around the view
    // origin. Applied via each instance's offset; vertex data stays world-space.
    let center = bounds.map(|(lo, hi)| [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5]).unwrap_or([0.0; 3]);
    let offset = [-center[0], -center[1], -center[2]];

    // Second pass: build flat-shaded MeshData (one face normal per triangle, UVs
    // kept) and wrap as instances.
    let mut instances = Vec::with_capacity(raws.len());
    let mut textured = 0usize;
    for (m, raw) in raws.into_iter().enumerate() {
        let mut data = MeshData::default();
        data.positions.reserve(raw.idx.len());
        data.normals.reserve(raw.idx.len());
        data.uvs.reserve(raw.idx.len());
        for tri in raw.idx.chunks_exact(3) {
            let a = raw.verts[tri[0] as usize];
            let b = raw.verts[tri[1] as usize];
            let cc = raw.verts[tri[2] as usize];
            let pa = vodka_view3d::Vec3::from([a[0], a[1], a[2]]);
            let pb = vodka_view3d::Vec3::from([b[0], b[1], b[2]]);
            let pc = vodka_view3d::Vec3::from([cc[0], cc[1], cc[2]]);
            let n = (pb - pa).cross(pc - pa).normalized().to_array();
            let base = data.positions.len() as u32;
            data.positions.push([a[0], a[1], a[2]]);
            data.positions.push([b[0], b[1], b[2]]);
            data.positions.push([cc[0], cc[1], cc[2]]);
            data.normals.push(n);
            data.normals.push(n);
            data.normals.push(n);
            data.uvs.push([a[3], a[4]]);
            data.uvs.push([b[3], b[4]]);
            data.uvs.push([cc[3], cc[4]]);
            data.indices.push(base);
            data.indices.push(base + 1);
            data.indices.push(base + 2);
        }
        // A mesh with no triangles contributes nothing.
        if data.positions.is_empty() {
            continue;
        }
        let texture = if raw.tex >= 0 {
            textured += 1;
            Some(textures[raw.tex as usize].clone())
        } else {
            None
        };
        // Drop UVs when there is no texture (keeps the "textured iff UVs" intent
        // and avoids sampling an absent texture).
        if texture.is_none() {
            data.uvs.clear();
        }
        data.validate().map_err(|e| format!("mesh {m}: built mesh invalid: {e}"))?;
        instances.push(MeshInstance {
            id: m as u64,
            version: 1,
            data: Arc::new(data),
            offset,
            heading: 0.0,
            color: egui::Color32::WHITE,
            texture,
        });
    }

    Ok(WorldScene { instances, bounds, textured, textures: textures.len() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal `.mmscene`: `ntex` 1x1 textures and the given meshes.
    /// Each mesh is `(verts[x,y,z,u,v], indices, tex_index)`.
    fn build(textures: &[[u8; 4]], meshes: &[(Vec<[f32; 5]>, Vec<u32>, i32)]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"MMSCENE1");
        b.extend_from_slice(&(textures.len() as u32).to_le_bytes());
        for px in textures {
            let mut mmtx = Vec::new();
            mmtx.extend_from_slice(b"MMTX");
            mmtx.push(1);
            mmtx.extend_from_slice(&1u32.to_le_bytes());
            mmtx.extend_from_slice(&1u32.to_le_bytes());
            mmtx.extend_from_slice(px);
            b.extend_from_slice(&(mmtx.len() as u32).to_le_bytes());
            b.extend_from_slice(&mmtx);
        }
        b.extend_from_slice(&(meshes.len() as u32).to_le_bytes());
        for (verts, idx, tex) in meshes {
            b.extend_from_slice(&(verts.len() as u32).to_le_bytes());
            for v in verts {
                for f in v {
                    b.extend_from_slice(&f.to_le_bytes());
                }
            }
            b.extend_from_slice(&(idx.len() as u32).to_le_bytes());
            for i in idx {
                b.extend_from_slice(&i.to_le_bytes());
            }
            b.extend_from_slice(&tex.to_le_bytes());
        }
        b
    }

    #[test]
    fn loads_textured_and_untextured_meshes() {
        let verts = vec![
            [0.0, 0.0, 0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0, 1.0, 0.0],
            [0.0, 2.0, 0.0, 0.0, 1.0],
        ];
        let scene = build(
            &[[200, 100, 50, 255]],
            &[(verts.clone(), vec![0, 1, 2], 0), (verts.clone(), vec![0, 1, 2], -1)],
        );
        let w = load_mmscene(&scene).expect("load");
        assert_eq!(w.instances.len(), 2);
        assert_eq!(w.textured, 1);
        assert_eq!(w.textures, 1);
        // Textured instance keeps its UVs and carries the texture.
        let t = w.instances.iter().find(|i| i.texture.is_some()).unwrap();
        assert_eq!(t.data.uvs.len(), t.data.positions.len());
        assert_eq!(t.data.normals.len(), t.data.positions.len());
        assert!(t.data.validate().is_ok());
        // Untextured instance drops UVs.
        let u = w.instances.iter().find(|i| i.texture.is_none()).unwrap();
        assert!(u.data.uvs.is_empty());
        // Flat normal points up for a CCW triangle in the z=0 plane.
        assert_eq!(t.data.normals[0], [0.0, 0.0, 1.0]);
        // Bounds span the triangle.
        let (lo, hi) = w.bounds.unwrap();
        assert_eq!(lo, [0.0, 0.0, 0.0]);
        assert_eq!(hi, [2.0, 2.0, 0.0]);
        // Recentred: offset is minus the bbox centre.
        assert_eq!(t.offset, [-1.0, -1.0, 0.0]);
    }

    #[test]
    fn a_region_is_shown_where_it_is_in_the_world() {
        let verts = vec![[-1500.0, 800.0, 3.0, 0.0, 0.0], [-1498.0, 800.0, 3.0, 0.0, 0.0], [-1500.0, 802.0, 3.0, 0.0, 0.0]];
        let w = load_mmscene(&build(&[], &[(verts, vec![0, 1, 2], -1)])).unwrap();
        assert_eq!(w.middle(), Some([-1499.0, 801.0, 3.0]));
        // Seen from a place 10 m south of it whose ground is at z 2 (position 1 m above).
        let p = w.placed([-1500.0, 790.0, 3.0]);
        let at = |i: usize| [0, 1, 2].map(|k| p[0].data.positions[i][k] + p[0].offset[k]);
        assert_eq!(at(0), [0.0, 10.0, 1.0]);
        assert_eq!(at(2), [0.0, 12.0, 1.0]);
    }

    #[test]
    fn rejects_corruption() {
        assert!(load_mmscene(b"XXXXXXXX").is_err(), "bad magic");
        // Index out of range.
        let bad = build(&[], &[(vec![[0.0; 5], [1.0, 0.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0, 0.0]], vec![0, 1, 9], -1)]);
        assert!(load_mmscene(&bad).is_err());
        // Texture index out of range.
        let bad2 = build(&[], &[(vec![[0.0; 5], [1.0, 0.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0, 0.0]], vec![0, 1, 2], 0)]);
        assert!(load_mmscene(&bad2).is_err());
        // Truncated.
        let mut t = build(&[], &[(vec![[0.0; 5], [1.0, 0.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0, 0.0]], vec![0, 1, 2], -1)]);
        t.truncate(t.len() - 3);
        assert!(load_mmscene(&t).is_err());
    }

    #[test]
    fn empty_scene_is_ok() {
        let w = load_mmscene(&build(&[], &[])).expect("empty loads");
        assert!(w.instances.is_empty());
        assert!(w.bounds.is_none());
    }
}

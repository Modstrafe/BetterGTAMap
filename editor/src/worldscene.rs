//! Load a neutral `.mmscene` (authentic world geometry + diffuse textures,
//! written by the archive reader) into the renderer's own scene types, so the
//! same interactive glow viewport that draws the map tiles also draws an
//! authentic world region. This is the bridge from the offscreen-verified
//! `.mmscene` to the live MapMaster Studio viewport (not the software
//! rasteriser, which only verifies).
//!
//! `.mmscene` format (little-endian), as written by the archive reader (`gamefiles-world region-scene`)
//! and consumed by [`crate::sceneraster`]:
//!
//! ```text
//! magic   : "MMSCENE1" (8 bytes)
//! u32 texture_count
//!   per texture: u32 byte_len, then an .mmtx blob
//!                ("MMTX", 1, u32 w, u32 h, w*h*4 RGBA8)
//!                or, in a file that lies among others of one world: "MMTXREF1"
//!                and the u64 number of a texture kept once for all of them
//! u32 mesh_count
//!   per mesh: u32 vcount, vcount * (f32 x, y, z, u, v),
//!             u32 icount, icount * u32 index,
//!             i32 texture_index (-1 = untextured)
//! ```
//!
//! Version 2 has every model once and says where it stands, so a street of the
//! same lamp costs one lamp; its textures may be blocks the GPU reads as they are:
//!
//! ```text
//! magic   : "MMSCENE2"
//! textures: as above; the .mmtx blobs may be version 2
//! u32 model_count
//!   per model: u64 name, u32 part_count
//!     per part: u32 vcount, vcount * (f32 x, y, z, nx, ny, nz, u, v),
//!               u32 icount, icount * u32 index, i32 texture_index,
//!               u32 surface (low byte: 0 solid, 1 cut out, 2 decal, 3 glass; the
//!               two bytes above: 0, or 1 + the number of the vehicle's part it is;
//!               highest byte, a sum: 1 for ground of four textures, 2 for a
//!               material, 4 for a colour at each vertex), RGBA8 colour;
//!               ground only: 3 * i32 further texture_index, then
//!               vcount * u8[4]: shares of the first three textures in 255ths, 0;
//!               the rest is the fourth
//!               with vertex colours: vcount * u8[4]: RGB, 0
//!               with a material: f32 roughness (below 0: it does not shine),
//!               metal, lacquer; 3 * i32 texture_index (-1: none): normal map,
//!               occlusion/roughness/metal, glow; f32 glow[3], linear
//! u32 placement_count
//!   per placement: u32 model, 3 rows of 4 f32: model to world
//! then, when the reader knows interiors:
//! magic   : "MMINSIDE"
//! u32 interior_count
//!   per interior: u32 name, 3 rows of 4 f32: interior to world,
//!     u32 room_count, each: u32 name, f32 lo[3], hi[3] in the interior's frame
//!     u32 portal_count, each: u32 from, u32 to, u32 flags, u32 corner_count,
//!                             corners f32[3] in the interior's frame
//!     u32 count, count * u32: the placements that belong to it
//! then, when it knows collision: "MMSOLIDS", see [`crate::collision`]
//! ```
//!
//! In version 1 positions are world metres. Meshes carry no normals (the source drawable's
//! are not re-exported here), so flat per-face normals are generated while the
//! per-vertex UVs are preserved — correct for flat-shaded textured geometry.
//! The whole region is recentred on its bounding-box centre via each instance's
//! offset, so it sits around the view origin without copying vertex data.

use eframe::egui;
use std::sync::Arc;
use vodka_view3d::scene::{Glow, TextureData};
use vodka_view3d::{Material, MeshData, MeshInstance, Shine, Surface};

/// A parsed `.mmscene`, ready to hand to the viewport.
pub struct WorldScene {
    /// One instance per source placement and part of the model with a texture of
    /// its own, in renderer scene types, around `center`.
    pub instances: Vec<MeshInstance>,
    /// Where in the world the instances' origin is.
    pub center: [f32; 3],
    /// World-space bounds of all geometry, or `None` if empty.
    pub bounds: Option<([f32; 3], [f32; 3])>,
    /// How many instances carry a decoded diffuse texture.
    pub textured: usize,
    /// Distinct textures decoded.
    pub textures: usize,
    pub interiors: Vec<Interior>,
    pub solids: Vec<crate::collision::Solid>,
    /// Of vehicles: the instances that say which part they are, and its number.
    /// The same part has the same number in all vehicles.
    pub pieces: Vec<(usize, u8)>,
}

/// An interior of the game where its map puts it. World coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Interior {
    /// Hash of its name.
    pub name: u32,
    /// The first one is the outside.
    pub rooms: Vec<Room>,
    pub portals: Vec<Portal>,
    /// What stands in it: indices into [`WorldScene::instances`].
    pub holds: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub name: u32,
    pub lo: [f32; 3],
    pub hi: [f32; 3],
}

/// An opening between two rooms: a doorway, a window, a hatch.
#[derive(Clone, Debug, PartialEq)]
pub struct Portal {
    /// Numbers of the rooms on its two sides.
    pub rooms: [u32; 2],
    pub flags: u32,
    pub corners: Vec<[f32; 3]>,
}

impl Portal {
    /// One side of it is the outside.
    pub fn leads_out(&self) -> bool {
        (self.rooms[0] == 0) != (self.rooms[1] == 0)
    }

    /// Middle, and width and height, of an upright opening.
    pub fn opening(&self) -> Option<([f32; 3], [f32; 2])> {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for c in &self.corners {
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
        let size = [(hi[0] - lo[0]).hypot(hi[1] - lo[1]), hi[2] - lo[2]];
        (self.corners.len() >= 3 && size[1] > 0.3).then(|| ([0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5), size))
    }

    /// Which way it faces, degrees; the other way is as good.
    pub fn heading(&self) -> Option<f32> {
        let p = |i: usize| self.corners.get(i).copied().map(vodka_view3d::Vec3::from);
        let n = (p(1)? - p(0)?).cross(p(2)? - p(0)?);
        (n.x.hypot(n.y) > 1e-4).then(|| vodka_view3d::camera::wrap_degrees((-n.x).atan2(n.y).to_degrees()))
    }
}

impl WorldScene {
    /// The instances where they are in the world, for the view of a place at
    /// `place` (`scene = world - place + [0, 0, 1]`, see `scene3d`).
    pub fn placed(&self, place: [f64; 3]) -> Vec<MeshInstance> {
        self.instances
            .iter()
            .map(|i| {
                let world = [0, 1, 2].map(|k| i.offset[k] as f64 + self.center[k] as f64);
                MeshInstance { offset: crate::scene3d::world_to_scene(place, world), ..i.clone() }
            })
            .collect()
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

/// What a part of version 2 has besides, in the highest byte of its surface.
const LAYERED: u32 = 1;
const WITH_MATERIAL: u32 = 2;
const WITH_COLORS: u32 = 4;

/// One part of a model to be written.
#[derive(Clone, Debug, Default)]
pub struct PartOut {
    /// Its layers are not written.
    pub data: MeshData,
    pub texture: Option<u32>,
    pub surface: Surface,
    pub piece: Option<u8>,
    pub color: [u8; 4],
    pub shine: Option<Shine>,
    /// Normal map, occlusion/roughness/metal, glow: numbers of textures.
    pub maps: [Option<u32>; 3],
    pub glow: [f32; 3],
}

/// Where a model stands: the rows of model to world.
pub type Rows = [[f32; 4]; 3];

/// In place of a texture: its number, where several files share them.
pub const SHARED: &[u8; 8] = b"MMTXREF1";

/// A scene to be written as version 2, each model once.
#[derive(Clone, Debug, Default)]
pub struct SceneOut {
    pub textures: Vec<Arc<TextureData>>,
    pub models: Vec<Vec<PartOut>>,
    pub placements: Vec<(u32, Rows)>,
    pub solids: Vec<crate::collision::Solid>,
}

impl SceneOut {
    pub fn to_bytes(&self) -> Vec<u8> {
        self.written(|t| t.to_mmtx())
    }

    /// As [`SceneOut::to_bytes`], with what `texture` says in place of each texture.
    pub fn written(&self, texture: impl Fn(&Arc<TextureData>) -> Vec<u8>) -> Vec<u8> {
        let mut b = b"MMSCENE2".to_vec();
        let num = |b: &mut Vec<u8>, v: usize| b.extend((v as u32).to_le_bytes());
        let map = |b: &mut Vec<u8>, t: Option<u32>| b.extend(t.map_or(-1, |t| t as i32).to_le_bytes());
        num(&mut b, self.textures.len());
        for t in &self.textures {
            let t = texture(t);
            num(&mut b, t.len());
            b.extend(t);
        }
        num(&mut b, self.models.len());
        for (k, parts) in self.models.iter().enumerate() {
            b.extend((k as u64).to_le_bytes());
            num(&mut b, parts.len());
            for p in parts {
                let d = &p.data;
                num(&mut b, d.positions.len());
                for (i, (at, n)) in d.positions.iter().zip(&d.normals).enumerate() {
                    let uv = d.uvs.get(i).copied().unwrap_or_default();
                    b.extend(at.iter().chain(n).chain(&uv).flat_map(|v| v.to_le_bytes()));
                }
                num(&mut b, d.indices.len());
                b.extend(d.indices.iter().flat_map(|i| i.to_le_bytes()));
                map(&mut b, p.texture);
                let with_material = p.shine.is_some() || p.maps.iter().any(Option::is_some) || p.glow != [0.0; 3];
                let with_colors = !d.colors.is_empty();
                let has = if with_material { WITH_MATERIAL } else { 0 } | if with_colors { WITH_COLORS } else { 0 };
                let surface = Surface::ALL.iter().position(|s| *s == p.surface).unwrap_or(0) as u32;
                b.extend((has << 24 | p.piece.map_or(0, |p| u32::from(p) + 1) << 8 | surface).to_le_bytes());
                b.extend(p.color);
                for c in &d.colors {
                    b.extend(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
                    b.push(0);
                }
                if with_material {
                    let s = p.shine.map_or([-1.0, 0.0, 0.0], |s| [s.rough.max(0.0), s.metal, s.coat]);
                    b.extend(s.iter().flat_map(|v| v.to_le_bytes()));
                    p.maps.iter().for_each(|t| map(&mut b, *t));
                    b.extend(p.glow.iter().flat_map(|v| v.to_le_bytes()));
                }
            }
        }
        num(&mut b, self.placements.len());
        for (m, rows) in &self.placements {
            b.extend(m.to_le_bytes());
            b.extend(rows.iter().flatten().flat_map(|v| v.to_le_bytes()));
        }
        if !self.solids.is_empty() {
            b.extend(b"MMINSIDE");
            num(&mut b, 0);
            b.extend(crate::collision::to_bytes(&self.solids));
        }
        b
    }
}

/// Parse a `.mmscene` buffer into renderer scene instances. Validates every
/// field and every built mesh; returns an error string on any malformed input
/// rather than panicking.
pub fn load_mmscene(bytes: &[u8]) -> Result<WorldScene, String> {
    load_with(bytes, &|_| Err("it lies in another file".into()))
}

/// The same for a file that shares textures with others; `shared` finds one by
/// its number.
pub fn load_with(bytes: &[u8], shared: &dyn Fn(u64) -> Result<Arc<TextureData>, String>) -> Result<WorldScene, String> {
    let mut c = Cursor::new(bytes);
    let version = match c.take(8)? {
        b"MMSCENE1" => 1,
        b"MMSCENE2" => 2,
        _ => return Err("not an MMSCENE file (bad magic)".into()),
    };

    // Texture table.
    let tex_count = c.u32()?;
    if tex_count > 100_000 {
        return Err(format!("implausible texture count {tex_count}"));
    }
    let mut textures: Vec<Arc<TextureData>> = Vec::with_capacity(tex_count as usize);
    for i in 0..tex_count {
        let len = c.u32()? as usize;
        let blob = c.take(len)?;
        let number = blob.strip_prefix(SHARED).and_then(|n| n.try_into().ok()).map(u64::from_le_bytes);
        let t = number.map_or_else(|| TextureData::from_mmtx(blob).map(Arc::new), shared);
        textures.push(t.map_err(|e| format!("texture {i}: {e}"))?);
    }
    if version == 2 {
        return load_placed(c, textures);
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
            material: Default::default(),
            id: m as u64,
            version: 1,
            data: Arc::new(data),
            offset,
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: egui::Color32::WHITE,
            texture,
        });
    }

    Ok(WorldScene { instances, center, bounds, textured, textures: textures.len(), interiors: Vec::new(), solids: Vec::new(), pieces: Vec::new() })
}

/// What follows the textures in version 2.
fn load_placed(mut c: Cursor, textures: Vec<Arc<TextureData>>) -> Result<WorldScene, String> {
    let model_count = c.u32()?;
    if model_count > 1_000_000 {
        return Err(format!("implausible model count {model_count}"));
    }
    struct Part {
        id: u64,
        data: Arc<MeshData>,
        texture: Option<Arc<TextureData>>,
        surface: Surface,
        piece: Option<u8>,
        color: egui::Color32,
        material: Material,
        corners: ([f32; 3], [f32; 3]),
    }
    let mut models: Vec<Vec<Part>> = Vec::new();
    let mut next_id = 0u64;
    for m in 0..model_count {
        c.take(8)?;
        let parts = c.u32()?;
        if parts > 100_000 {
            return Err(format!("model {m}: implausible part count {parts}"));
        }
        let mut model = Vec::new();
        for _ in 0..parts {
            let vcount = c.u32()?;
            if vcount > MAX_ELEMS {
                return Err(format!("model {m}: implausible vertex count {vcount}"));
            }
            let mut data = MeshData::default();
            for v in c.take(vcount as usize * 32)?.chunks_exact(32) {
                let f = |k: usize| f32::from_le_bytes([v[k * 4], v[k * 4 + 1], v[k * 4 + 2], v[k * 4 + 3]]);
                data.positions.push([f(0), f(1), f(2)]);
                data.normals.push([f(3), f(4), f(5)]);
                data.uvs.push([f(6), f(7)]);
            }
            let icount = c.u32()?;
            if icount > MAX_ELEMS || icount % 3 != 0 {
                return Err(format!("model {m}: bad index count {icount}"));
            }
            data.indices = c.take(icount as usize * 4)?.chunks_exact(4).map(|i| u32::from_le_bytes([i[0], i[1], i[2], i[3]])).collect();
            let texture = match c.i32()? {
                t if t < 0 => None,
                t => Some(textures.get(t as usize).ok_or_else(|| format!("model {m}: texture index {t} out of range ({})", textures.len()))?.clone()),
            };
            let surface = c.u32()?;
            let has = |what: u32| surface >> 24 & what != 0;
            let (layered, with_material, with_colors) = (has(LAYERED), has(WITH_MATERIAL), has(WITH_COLORS));
            if surface >> 24 > LAYERED | WITH_MATERIAL | WITH_COLORS {
                return Err(format!("model {m}: unknown surface {surface}"));
            }
            let piece = (surface >> 8 & 0xffff).checked_sub(1).map(u8::try_from).transpose().map_err(|_| format!("model {m}: unknown part in {surface}"))?;
            let surface = *Surface::ALL.get(surface as usize & 0xff).ok_or_else(|| format!("model {m}: unknown surface {surface}"))?;
            let k = c.take(4)?;
            let color = egui::Color32::from_rgba_unmultiplied(k[0], k[1], k[2], k[3]);
            if layered {
                let mut more = || -> Result<_, String> {
                    let t = c.i32()?;
                    Ok(textures.get(t as usize).ok_or_else(|| format!("model {m}: texture index {t} out of range ({})", textures.len()))?.clone())
                };
                let further = [more()?, more()?, more()?];
                let weights = c.take(vcount as usize * 4)?.chunks_exact(4).map(|w| [w[0], w[1], w[2]]).collect();
                data.layers = Some(vodka_view3d::scene::Layers { textures: further, weights });
            }
            if with_colors {
                data.colors = c.take(vcount as usize * 4)?.chunks_exact(4).map(|k| [k[0], k[1], k[2]].map(|v| f32::from(v) / 255.0)).collect();
            }
            let mut material = Material::default();
            if with_material {
                let [rough, metal, coat] = [c.f32()?, c.f32()?, c.f32()?];
                material.shine = (rough >= 0.0).then_some(Shine { rough, metal, coat, turn: None });
                let mut map = || -> Result<_, String> {
                    match c.i32()? {
                        t if t < 0 => Ok(None),
                        t => {
                            Ok(Some(textures.get(t as usize).ok_or_else(|| format!("model {m}: texture index {t} out of range ({})", textures.len()))?.clone()))
                        }
                    }
                };
                (material.bumps, material.worn) = (map()?, map()?);
                let (texture, color) = (map()?, [c.f32()?, c.f32()?, c.f32()?]);
                material.glow = (color.iter().all(|v| v.is_finite()) && color.iter().any(|v| *v > 0.0)).then_some(Glow { color, texture });
            }
            let mapped = material.bumps.is_some() || material.worn.is_some() || material.glow.as_ref().is_some_and(|g| g.texture.is_some());
            if texture.is_none() && !mapped {
                data.uvs.clear();
            }
            data.validate().map_err(|e| format!("model {m}: {e}"))?;
            next_id += 1;
            if let (Some(corners), false) = (data.bounds(), data.indices.is_empty()) {
                model.push(Part { id: next_id - 1, data: Arc::new(data), texture, surface, piece, color, material, corners });
            }
        }
        models.push(model);
    }

    let count = c.u32()?;
    if count > 10_000_000 {
        return Err(format!("implausible placement count {count}"));
    }
    let mut instances = Vec::new();
    let mut pieces = Vec::new();
    // First instance of every placement, and the end of the last.
    let mut first = vec![0usize];
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in 0..count {
        let m = c.u32()? as usize;
        let mut r = [[0f32; 4]; 3];
        for v in r.iter_mut().flatten() {
            *v = c.f32()?;
        }
        if !r.iter().flatten().all(|v| v.is_finite()) {
            return Err(format!("placement {p}: non-finite transform"));
        }
        let model = models.get(m).ok_or_else(|| format!("placement {p}: model {m} out of range ({model_count})"))?;
        for part in model {
            let (a, b) = part.corners;
            for k in 0..3 {
                // the box around the turned box
                let (mut l, mut h) = (r[k][3], r[k][3]);
                for j in 0..3 {
                    let (x, y) = (r[k][j] * a[j], r[k][j] * b[j]);
                    l += x.min(y);
                    h += x.max(y);
                }
                lo[k] = lo[k].min(l);
                hi[k] = hi[k].max(h);
            }
            pieces.extend(part.piece.map(|p| (instances.len(), p)));
            instances.push(MeshInstance {
                id: part.id,
                version: 1,
                data: part.data.clone(),
                offset: [r[0][3], r[1][3], r[2][3]],
                heading: 0.0,
                basis: Some([0, 1, 2].map(|j| [r[0][j], r[1][j], r[2][j]])),
                surface: part.surface,
                color: part.color,
                texture: part.texture.clone(),
                material: part.material.clone(),
            });
        }
        first.push(instances.len());
    }
    let interiors = load_interiors(&mut c, &first)?;
    let solids = match c.b.get(c.p..).unwrap_or_default() {
        [] => Vec::new(),
        rest => rest.strip_prefix(b"MMSOLIDS").and_then(crate::collision::parse).ok_or("bad collision after the interiors")?,
    };
    let bounds = (!instances.is_empty()).then_some((lo, hi));
    let center = bounds.map_or([0.0; 3], |(lo, hi)| [0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5));
    for i in &mut instances {
        i.offset = [0, 1, 2].map(|k| i.offset[k] - center[k]);
    }
    let textured = instances.iter().filter(|i| i.texture.is_some()).count();
    Ok(WorldScene { instances, center, bounds, textured, textures: textures.len(), interiors, solids, pieces })
}

/// The interiors, when the file goes on after the placements.
fn load_interiors(c: &mut Cursor, first: &[usize]) -> Result<Vec<Interior>, String> {
    if c.p == c.b.len() {
        return Ok(Vec::new());
    }
    if c.take(8)? != b"MMINSIDE" {
        return Err("unknown data after the placements".into());
    }
    let few = |c: &mut Cursor, what: &str| match c.u32()? {
        n if n > 1_000_000 => Err(format!("implausible {what} count {n}")),
        n => Ok(n),
    };
    let mut out = Vec::new();
    for i in 0..few(c, "interior")? {
        let name = c.u32()?;
        let mut rows = [[0f32; 4]; 3];
        for v in rows.iter_mut().flatten() {
            *v = c.f32()?;
        }
        let point = |c: &mut Cursor| -> Result<[f32; 3], String> { Ok([c.f32()?, c.f32()?, c.f32()?]) };
        let world = |p: [f32; 3]| rows.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
        let mut rooms = Vec::new();
        for _ in 0..few(c, "room")? {
            let name = c.u32()?;
            let (a, b) = (point(c)?, point(c)?);
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for n in 0..8 {
                let w = world([0, 1, 2].map(|k| if n >> k & 1 == 0 { a[k] } else { b[k] }));
                for k in 0..3 {
                    lo[k] = lo[k].min(w[k]);
                    hi[k] = hi[k].max(w[k]);
                }
            }
            rooms.push(Room { name, lo, hi });
        }
        let mut portals = Vec::new();
        for _ in 0..few(c, "portal")? {
            let sides = [c.u32()?, c.u32()?];
            let flags = c.u32()?;
            let corners = (0..few(c, "corner")?).map(|_| Ok(world(point(c)?))).collect::<Result<Vec<_>, String>>()?;
            portals.push(Portal { rooms: sides, flags, corners });
        }
        let mut holds = Vec::new();
        for _ in 0..few(c, "content")? {
            let p = c.u32()? as usize;
            let (Some(a), Some(b)) = (first.get(p), first.get(p + 1)) else { return Err(format!("interior {i}: placement {p} out of range")) };
            holds.extend(*a..*b);
        }
        out.push(Interior { name, rooms, portals, holds });
    }
    Ok(out)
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
        let verts = vec![[0.0, 0.0, 0.0, 0.0, 0.0], [2.0, 0.0, 0.0, 1.0, 0.0], [0.0, 2.0, 0.0, 0.0, 1.0]];
        let scene = build(&[[200, 100, 50, 255]], &[(verts.clone(), vec![0, 1, 2], 0), (verts.clone(), vec![0, 1, 2], -1)]);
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

    /// A version 2 scene: one block-compressed texture, a model of two parts (the
    /// second untextured) and where it stands.
    fn build2(placements: &[(u32, [[f32; 4]; 3])]) -> Vec<u8> {
        let mut b = b"MMSCENE2".to_vec();
        let t = TextureData { width: 8, height: 4, format: vodka_view3d::scene::TextureFormat::Bc1, levels: 2, data: vec![7; 24] }.to_mmtx();
        b.extend(1u32.to_le_bytes());
        b.extend((t.len() as u32).to_le_bytes());
        b.extend(t);
        b.extend(1u32.to_le_bytes());
        b.extend(99u64.to_le_bytes());
        b.extend(2u32.to_le_bytes());
        for tex in [0i32, -1] {
            b.extend(3u32.to_le_bytes());
            for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]] {
                for v in [p[0], p[1], p[2], 0.0, 0.0, 1.0, p[0], p[1]] {
                    b.extend(v.to_le_bytes());
                }
            }
            b.extend(3u32.to_le_bytes());
            for i in 0..3u32 {
                b.extend(i.to_le_bytes());
            }
            b.extend(tex.to_le_bytes());
            b.extend(1u32.to_le_bytes());
            b.extend([255, 255, 255, 255]);
        }
        b.extend((placements.len() as u32).to_le_bytes());
        for (m, r) in placements {
            b.extend(m.to_le_bytes());
            for v in r.iter().flatten() {
                b.extend(v.to_le_bytes());
            }
        }
        b
    }

    #[test]
    fn placed_models_share_their_meshes() {
        // As it is at (100, 200, 5), and a quarter turn left, twice as large, at (110, 200, 5).
        let a = [[1.0, 0.0, 0.0, 100.0], [0.0, 1.0, 0.0, 200.0], [0.0, 0.0, 1.0, 5.0]];
        let b = [[0.0, -2.0, 0.0, 110.0], [2.0, 0.0, 0.0, 200.0], [0.0, 0.0, 2.0, 5.0]];
        let w = load_mmscene(&build2(&[(0, a), (0, b)])).unwrap();
        assert_eq!((w.instances.len(), w.textured, w.textures), (4, 2, 1));
        assert!(Arc::ptr_eq(&w.instances[0].data, &w.instances[2].data) && w.instances[0].id == w.instances[2].id);
        assert_ne!(w.instances[0].id, w.instances[1].id);
        assert!(w.instances[1].data.uvs.is_empty());
        assert_eq!(w.instances[0].surface, Surface::Cutout);
        assert_eq!(w.bounds, Some(([100.0, 200.0, 5.0], [110.0, 202.0, 5.0])));
        // Seen from a place: the turned one's third corner is 4 m west of its origin.
        let p = w.placed([100.0, 200.0, 5.0]);
        let c = p[2].scene_positions()[2].to_array();
        for (v, want) in c.iter().zip([6.0, 0.0, 1.0]) {
            assert!((v - want).abs() < 1e-4, "{c:?}");
        }
        // A model that is not there, and a cut-off file.
        assert!(load_mmscene(&build2(&[(1, a)])).is_err());
        let whole = build2(&[(0, a)]);
        for n in 0..whole.len() {
            assert!(load_mmscene(&whole[..n]).is_err(), "{n}");
        }
    }

    #[test]
    fn ground_brings_its_four_textures_and_their_shares() {
        let here = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let mut b = build2(&[(0, here)]);
        // The first part: after the texture table and the model's head.
        let blob = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        let surface = 16 + blob + 4 + 12 + 4 + 3 * 32 + 4 + 12 + 4;
        assert_eq!(b[surface..surface + 8], [1, 0, 0, 0, 255, 255, 255, 255]);
        b[surface] = 0;
        b[surface + 3] = 1;
        let more: Vec<u8> = [0i32; 3].iter().flat_map(|t| t.to_le_bytes()).chain([255, 0, 0, 0, 0, 255, 0, 0, 10, 20, 30, 0]).collect();
        b.splice(surface + 8..surface + 8, more);
        let w = load_mmscene(&b).unwrap();
        assert_eq!(w.instances.len(), 2);
        let l = w.instances[0].data.layers.as_ref().unwrap();
        assert_eq!(l.weights, [[255, 0, 0], [0, 255, 0], [10, 20, 30]]);
        assert!(Arc::ptr_eq(&l.textures[2], w.instances[0].texture.as_ref().unwrap()));
        assert!(w.instances[1].data.layers.is_none() && w.pieces.is_empty());
        for n in 0..b.len() {
            assert!(load_mmscene(&b[..n]).is_err(), "{n}");
        }
        b[surface + 8] = 9;
        assert!(load_mmscene(&b).is_err(), "a texture that is not there");
    }

    #[test]
    fn interiors_come_with_their_rooms_openings_and_things() {
        let here = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let mut b = build2(&[(0, here), (0, here)]);
        let plain = b.len();
        let mut add = |v: &[f32]| v.iter().for_each(|v| b.extend(v.to_le_bytes()));
        let n = |v: u32| f32::from_bits(v);
        // "MMINSIDE", one interior: a quarter turn left, 10 m east.
        add(&[f32::from_le_bytes(*b"MMIN"), f32::from_le_bytes(*b"SIDE"), n(1), n(77)]);
        add(&[0.0, -1.0, 0.0, 10.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        add(&[n(2), n(0), -9.0, -9.0, -9.0, 9.0, 9.0, 9.0, n(5), 0.0, 0.0, 0.0, 4.0, 3.0, 2.5]);
        add(&[n(1), n(1), n(0), n(64), n(4), 1.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0, 2.1, 1.0, 0.0, 2.1]);
        add(&[n(1), n(1)]);
        let w = load_mmscene(&b).unwrap();
        let i = &w.interiors[0];
        assert_eq!((i.name, i.rooms.len(), i.holds.clone()), (77, 2, vec![2, 3]), "the second placement's two parts");
        assert_eq!((i.rooms[1].lo, i.rooms[1].hi), ([7.0, 0.0, 0.0], [10.0, 4.0, 2.5]));
        let p = &i.portals[0];
        assert!(p.leads_out());
        let (at, size) = p.opening().unwrap();
        assert_eq!(at, [10.0, 1.5, 1.05]);
        assert!((size[0] - 1.0).abs() < 1e-5 && (size[1] - 2.1).abs() < 1e-5);
        // In the interior it faces north or south; turned, east or west.
        assert!((p.heading().unwrap().rem_euclid(180.0) - 90.0).abs() < 1e-3);
        // Files without interiors still load, half an interior does not.
        assert!(load_mmscene(&b[..plain]).unwrap().interiors.is_empty());
        for n in plain + 1..b.len() {
            assert!(load_mmscene(&b[..n]).is_err(), "{n}");
        }
        let end = b.len();
        b[end - 4..].copy_from_slice(&9u32.to_le_bytes());
        assert!(load_mmscene(&b).is_err(), "a placement that is not there");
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

//! What the host wants drawn this frame.
//!
//! All positions are metres relative to the place's origin: x east, y north,
//! z up. Headings are degrees counter-clockwise from north (0 = north,
//! 90 = west), as in the game and in the editor's 2D plan.

use egui::Color32;
use std::sync::Arc;

/// The host's id for a box; reported back in [`crate::Events`].
pub type BoxId = u64;
/// The host's id for a mesh; the GPU copy is cached under it.
pub type MeshId = u64;

/// Everything to draw in one frame. Build it fresh every frame; it is cheap.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// Scene-space plane. Mesh fragments on the positive side are hidden.
    pub mesh_clip: Option<[f32; 4]>,
    /// How the meshes are looked at: see-through, as wires, without walls.
    pub mesh_view: MeshView,
    /// Lines the host wants drawn: measurements, outlines, overlays.
    pub lines: Vec<Line>,
    pub boxes: Vec<BoxItem>,
    pub markers: Vec<Marker>,
    pub meshes: Vec<MeshInstance>,
    /// Hide the ground grid (shown by default).
    pub hide_grid: bool,
    /// The height of the ground under a scene point, when the host knows it.
    /// With it a dragged box follows the ground (see [`crate::pick::DragState`]).
    pub ground: Option<Ground>,
}

/// A straight line in the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub color: Color32,
    /// Drawn over everything instead of hidden behind solids.
    pub on_top: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wires {
    #[default]
    Off,
    /// Triangle edges over the surfaces.
    Over,
    /// Triangle edges instead of the surfaces.
    Only,
}

/// How meshes are drawn. For looking only: it changes nothing in the meshes,
/// and nothing of it is ever exported.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshView {
    /// 1: solid. Less: see-through (X-ray), boxes and lines behind show.
    pub opacity: f32,
    pub wires: Wires,
    /// Leave out what stands upright (within 45 degrees).
    pub hide_walls: bool,
    /// Leave out what faces up: floors, ground, and roofs seen from outside.
    pub hide_floors: bool,
    /// Leave out what faces down: ceilings.
    pub hide_ceilings: bool,
    /// Hide everything outside this box (lowest and highest corner): one
    /// storey, one building.
    pub only_box: Option<([f32; 3], [f32; 3])>,
    /// Colour what a person can walk on: up to this slope, degrees.
    pub walkable: Option<f32>,
}

impl Default for MeshView {
    fn default() -> Self {
        MeshView {
            opacity: 1.0,
            wires: Wires::Off,
            hide_walls: false,
            hide_floors: false,
            hide_ceilings: false,
            only_box: None,
            walkable: None,
        }
    }
}

/// The ground's height (scene z) under a scene point `(x, y)`, or `None`
/// where it is not known.
#[derive(Clone)]
pub struct Ground(pub Arc<dyn Fn(f32, f32) -> Option<f32> + Send + Sync>);

impl Ground {
    pub fn new(f: impl Fn(f32, f32) -> Option<f32> + Send + Sync + 'static) -> Ground {
        Ground(Arc::new(f))
    }

    pub fn height(&self, x: f32, y: f32) -> Option<f32> {
        (self.0)(x, y)
    }
}

impl std::fmt::Debug for Ground {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ground(..)")
    }
}

/// How far a prop's model has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxState {
    #[default]
    Normal,
    /// Drawn see-through with an amber outline.
    Loading,
    /// Drawn reddish with a red outline and a cross on top.
    Failed,
}

/// A prop drawn as an oriented box.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxItem {
    pub id: BoxId,
    /// The middle of the box (not its bottom).
    pub center: [f32; 3],
    /// `[width, depth, height]`: width along the prop's own x (right), depth
    /// along its own y (front), as the plan's footprint `[w, d]`.
    pub size: [f32; 3],
    /// Degrees counter-clockwise from north; the box's front (+y) faces it.
    pub heading: f32,
    pub color: Color32,
    /// Shown above the box by egui; empty for none.
    pub label: String,
    pub selected: bool,
    pub state: BoxState,
}

impl BoxItem {
    /// A box standing on height `bottom`: `center` is filled in from it.
    pub fn standing(id: BoxId, footprint_center: [f32; 2], bottom: f32, size: [f32; 3], heading: f32) -> BoxItem {
        BoxItem {
            id,
            center: [footprint_center[0], footprint_center[1], bottom + size[2] * 0.5],
            size,
            heading,
            color: Color32::from_rgb(150, 160, 175),
            label: String::new(),
            selected: false,
            state: BoxState::Normal,
        }
    }
}

/// What a marker stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// The place's position: a cross on the ground and a short pole.
    Origin,
    /// The player from the game: a body line and an arrow for the heading.
    Player,
    /// A door: a tall thin frame.
    Door,
}

/// A point of interest. `position` is the point it stands on (its feet).
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub kind: MarkerKind,
    pub position: [f32; 3],
    /// Used by [`MarkerKind::Player`].
    pub heading: f32,
    pub label: String,
    pub color: Color32,
}

impl Marker {
    pub fn origin() -> Marker {
        Marker {
            kind: MarkerKind::Origin,
            position: [0.0; 3],
            heading: 0.0,
            label: "position".to_owned(),
            color: Color32::from_rgb(86, 186, 172),
        }
    }

    pub fn player(position: [f32; 3], heading: f32) -> Marker {
        Marker {
            kind: MarkerKind::Player,
            position,
            heading,
            label: "player".to_owned(),
            color: Color32::from_rgb(110, 200, 100),
        }
    }

    pub fn door(position: [f32; 3], label: &str) -> Marker {
        Marker {
            kind: MarkerKind::Door,
            position,
            heading: 0.0,
            label: label.to_owned(),
            color: Color32::from_rgb(226, 140, 70),
        }
    }
}

/// Triangles in the mesh's own frame (metres), with one normal per vertex.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Three per triangle.
    pub indices: Vec<u32>,
    /// Empty, or one colour per vertex (sRGB, 0 to 1) that multiplies the
    /// instance's colour.
    pub colors: Vec<[f32; 3]>,
    /// Empty, or one texture coordinate per vertex (u, v). Present when the mesh
    /// carries a diffuse texture (e.g. an authentic drawable exported with UVs).
    pub uvs: Vec<[f32; 2]>,
}

impl MeshData {
    /// Flat-shaded mesh from indexed triangles that have no normals: every
    /// triangle gets its own three vertices and its face normal (from the
    /// counter-clockwise winding).
    pub fn flat_from_triangles(positions: &[[f32; 3]], indices: &[u32]) -> MeshData {
        let mut m = MeshData::default();
        for tri in indices.chunks_exact(3) {
            let get = |i: u32| positions.get(i as usize).copied();
            let (Some(a), Some(b), Some(c)) = (get(tri[0]), get(tri[1]), get(tri[2])) else {
                continue;
            };
            let (a, b, c) = (crate::math::Vec3::from(a), crate::math::Vec3::from(b), crate::math::Vec3::from(c));
            let n = (b - a).cross(c - a).normalized().to_array();
            let base = m.positions.len() as u32;
            m.positions.extend([a.to_array(), b.to_array(), c.to_array()]);
            m.normals.extend([n, n, n]);
            m.indices.extend([base, base + 1, base + 2]);
        }
        m
    }

    /// Checks that normals match positions and that every index is in range.
    pub fn validate(&self) -> Result<(), String> {
        if self.normals.len() != self.positions.len() {
            return Err(format!("{} positions but {} normals", self.positions.len(), self.normals.len()));
        }
        if !self.colors.is_empty() && self.colors.len() != self.positions.len() {
            return Err(format!("{} positions but {} colours", self.positions.len(), self.colors.len()));
        }
        if !self.uvs.is_empty() && self.uvs.len() != self.positions.len() {
            return Err(format!("{} positions but {} texture coords", self.positions.len(), self.uvs.len()));
        }
        if self.indices.len() % 3 != 0 {
            return Err(format!("{} indices is not a whole number of triangles", self.indices.len()));
        }
        if let Some(bad) = self.indices.iter().find(|&&i| i as usize >= self.positions.len()) {
            return Err(format!("index {bad} out of range ({} vertices)", self.positions.len()));
        }
        Ok(())
    }

    /// The colour of vertex `i`: its own, or white when the mesh has none.
    pub fn vertex_color(&self, i: usize) -> [f32; 3] {
        self.colors.get(i).copied().unwrap_or([1.0, 1.0, 1.0])
    }

    /// The smallest and largest corner, or `None` for an empty mesh.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.positions.first()?;
        let (mut lo, mut hi) = (first, first);
        for p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some((lo, hi))
    }

    /// Parse a Wavefront OBJ (`v`, `vn`, `vt`, `f`) into a mesh. Faces may be
    /// triangles or larger polygons (fan-triangulated) and may carry texture and
    /// normal indices (`a//n`, `a/t`, `a/t/n`); negative (relative) indices are
    /// supported. When the file has no usable normals, flat face normals are
    /// generated. Texture coordinates, when present, are kept per vertex (OBJ's
    /// v axis is flipped to the top-left origin textures use). Ignores materials
    /// and groups; `map_Kd` is resolved separately by the caller from the `.mtl`.
    pub fn from_obj(text: &str) -> Result<MeshData, String> {
        let mut pos_in: Vec<[f32; 3]> = Vec::new();
        let mut nrm_in: Vec<[f32; 3]> = Vec::new();
        let mut uv_in: Vec<[f32; 2]> = Vec::new();
        // Deduplicate (position, normal, uv) triples into mesh vertices.
        let mut combo: std::collections::HashMap<(i64, i64, i64), u32> = std::collections::HashMap::new();
        let mut m = MeshData::default();
        let mut any_normal = false;
        let mut any_uv = false;

        let parse3 = |it: &mut std::str::SplitWhitespace| -> Result<[f32; 3], String> {
            let mut v = [0.0f32; 3];
            for k in 0..3 {
                v[k] = it
                    .next()
                    .ok_or("short vector")?
                    .parse::<f32>()
                    .map_err(|_| "bad float".to_string())?;
            }
            Ok(v)
        };
        let parse2 = |it: &mut std::str::SplitWhitespace| -> Result<[f32; 2], String> {
            let mut v = [0.0f32; 2];
            for k in 0..2 {
                v[k] = it.next().ok_or("short uv")?.parse::<f32>().map_err(|_| "bad float".to_string())?;
            }
            Ok(v)
        };
        // Resolve a 1-based or negative OBJ index against a list length.
        let resolve = |raw: i64, len: usize| -> Option<usize> {
            if raw > 0 {
                let i = (raw - 1) as usize;
                (i < len).then_some(i)
            } else if raw < 0 {
                let i = len as i64 + raw;
                (i >= 0 && (i as usize) < len).then_some(i as usize)
            } else {
                None
            }
        };

        for line in text.lines() {
            let line = line.trim();
            let mut it = line.split_whitespace();
            match it.next() {
                Some("v") => pos_in.push(parse3(&mut it)?),
                Some("vn") => nrm_in.push(parse3(&mut it)?),
                Some("vt") => uv_in.push(parse2(&mut it)?),
                Some("f") => {
                    // Collect the face's (position, uv, normal) vertex indices.
                    let mut verts: Vec<(usize, Option<usize>, Option<usize>)> = Vec::new();
                    for tok in it {
                        let mut parts = tok.split('/');
                        let vi_raw: i64 = parts.next().and_then(|s| s.parse().ok()).ok_or("bad face index")?;
                        let ti_raw: Option<i64> = parts.next().and_then(|s| s.parse().ok());
                        let ni_raw: Option<i64> = parts.next().and_then(|s| s.parse().ok());
                        let vi = resolve(vi_raw, pos_in.len()).ok_or("face position index out of range")?;
                        let ti = ti_raw.and_then(|r| resolve(r, uv_in.len()));
                        let ni = ni_raw.and_then(|r| resolve(r, nrm_in.len()));
                        verts.push((vi, ti, ni));
                    }
                    if verts.len() < 3 {
                        continue;
                    }
                    // Fan-triangulate, deduplicating vertices by (pos, uv, normal).
                    let mut mesh_idx = Vec::with_capacity(verts.len());
                    for &(vi, ti, ni) in &verts {
                        let key = (vi as i64, ti.map(|x| x as i64).unwrap_or(-1), ni.map(|x| x as i64).unwrap_or(-1));
                        let idx = *combo.entry(key).or_insert_with(|| {
                            let out = m.positions.len() as u32;
                            m.positions.push(pos_in[vi]);
                            match ni {
                                Some(n) => {
                                    m.normals.push(nrm_in[n]);
                                    any_normal = true;
                                }
                                None => m.normals.push([0.0, 0.0, 0.0]),
                            }
                            // OBJ's v axis runs bottom-up; flip to the top-left
                            // origin our textures use.
                            match ti {
                                Some(t) => {
                                    m.uvs.push([uv_in[t][0], 1.0 - uv_in[t][1]]);
                                    any_uv = true;
                                }
                                None => m.uvs.push([0.0, 0.0]),
                            }
                            out
                        });
                        mesh_idx.push(idx);
                    }
                    for k in 1..mesh_idx.len() - 1 {
                        m.indices.extend([mesh_idx[0], mesh_idx[k], mesh_idx[k + 1]]);
                    }
                }
                _ => {}
            }
        }

        if m.positions.is_empty() {
            return Err("no vertices".to_string());
        }
        // A mesh with no texture coordinates carries none (keeps the "empty or
        // one per vertex" invariant and leaves it untextured).
        if !any_uv {
            m.uvs.clear();
        }
        // Without real normals, regenerate flat face normals. This rebuilds the
        // vertex list, so per-vertex texture coordinates cannot be carried
        // through; drop them (authentic drawables ship real normals and keep
        // their UVs via the path above).
        if !any_normal {
            let positions = std::mem::take(&mut m.positions);
            let indices = std::mem::take(&mut m.indices);
            m = MeshData::flat_from_triangles(&positions, &indices);
        }
        m.validate()?;
        Ok(m)
    }
}

/// A decoded diffuse texture in top-left-origin RGBA8, ready to upload to the
/// GPU. First-party and dependency-free: the authentic-export pipeline decodes
/// the game texture to RGBA8 elsewhere; this only carries and checks the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureData {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, row-major, R,G,B,A per pixel.
    pub rgba: Vec<u8>,
}

impl TextureData {
    /// Checks the pixel buffer matches the dimensions and is non-empty.
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0 || self.height == 0 {
            return Err(format!("texture has a zero dimension ({}x{})", self.width, self.height));
        }
        let want = self.width as usize * self.height as usize * 4;
        if self.rgba.len() != want {
            return Err(format!("texture {}x{} needs {} bytes but has {}", self.width, self.height, want, self.rgba.len()));
        }
        Ok(())
    }

    /// Encode as the first-party `.mmtx` container: magic `MMTX`, version 1,
    /// little-endian u32 width and height, then row-major top-left-origin RGBA8.
    /// Dependency-free so the authentic-export pipeline and the viewport agree on
    /// a format without pulling in an image codec.
    pub fn to_mmtx(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(13 + self.rgba.len());
        b.extend_from_slice(b"MMTX");
        b.push(1);
        b.extend_from_slice(&self.width.to_le_bytes());
        b.extend_from_slice(&self.height.to_le_bytes());
        b.extend_from_slice(&self.rgba);
        b
    }

    /// Decode a `.mmtx` container (see [`to_mmtx`]). Validates magic, version and
    /// that the pixel bytes match the declared dimensions.
    pub fn from_mmtx(bytes: &[u8]) -> Result<TextureData, String> {
        if bytes.len() < 13 || &bytes[0..4] != b"MMTX" {
            return Err("not a .mmtx file (bad magic)".to_string());
        }
        if bytes[4] != 1 {
            return Err(format!("unsupported .mmtx version {}", bytes[4]));
        }
        let width = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]);
        let height = u32::from_le_bytes([bytes[9], bytes[10], bytes[11], bytes[12]]);
        let rgba = bytes[13..].to_vec();
        let t = TextureData { width, height, rgba };
        t.validate()?;
        Ok(t)
    }
}

/// The diffuse map (`map_Kd`) named in a Wavefront `.mtl`, if any. Returns the
/// filename as written (last path component kept, directory prefixes dropped) so
/// the caller resolves it beside the model. Ignores other maps and parameters.
pub fn mtl_diffuse(mtl: &str) -> Option<String> {
    for line in mtl.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("map_Kd") {
            let raw = rest.trim();
            if raw.is_empty() {
                continue;
            }
            // Keep only the file name, dropping any directory and option flags.
            let name = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
            return Some(name.to_string());
        }
    }
    None
}

/// A mesh together with its diffuse texture, assembled from an exported model.
#[derive(Clone, Debug)]
pub struct TexturedModel {
    pub mesh: MeshData,
    pub texture: Option<TextureData>,
}

impl TexturedModel {
    /// Turn the loaded model into a scene instance placed at `offset`, carrying
    /// its texture so the viewport samples it. The bridge from the authentic
    /// export (OBJ+MTL+.mmtx) to something the renderer draws.
    pub fn into_instance(self, id: MeshId, version: u64, offset: [f32; 3]) -> MeshInstance {
        MeshInstance {
            id,
            version,
            data: Arc::new(self.mesh),
            offset,
            heading: 0.0,
            color: Color32::WHITE,
            texture: self.texture.map(Arc::new),
        }
    }

    /// Assemble a textured model from an OBJ, its optional `.mtl`, and a resolver
    /// that fetches a referenced texture file's bytes by name (e.g. reads the
    /// `.mmtx` beside the model). The texture is attached only when the OBJ has
    /// texture coordinates, the MTL names a `map_Kd`, and the bytes decode.
    pub fn load(
        obj: &str,
        mtl: Option<&str>,
        mut fetch: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<TexturedModel, String> {
        let mesh = MeshData::from_obj(obj)?;
        let texture = if !mesh.uvs.is_empty() {
            mtl.and_then(mtl_diffuse)
                .and_then(|name| fetch(&name))
                .and_then(|bytes| TextureData::from_mmtx(&bytes).ok())
        } else {
            None
        };
        Ok(TexturedModel { mesh, texture })
    }
}

/// One use of a mesh. The data is uploaded the first time an `id` is seen and
/// again whenever `version` changes; it is freed in the first frame where no
/// instance names the `id` any more.
#[derive(Clone, Debug)]
pub struct MeshInstance {
    pub id: MeshId,
    pub version: u64,
    pub data: Arc<MeshData>,
    /// Where the mesh's own origin sits in the scene.
    pub offset: [f32; 3],
    /// Turn about the vertical axis, degrees counter-clockwise.
    pub heading: f32,
    /// One colour for the whole mesh; alpha is ignored (meshes are opaque).
    pub color: Color32,
    /// Optional diffuse texture. When present and the mesh has UVs, the viewport
    /// samples it; otherwise the mesh renders with its colour alone. Uploaded and
    /// freed on the same schedule as the mesh (keyed by `id`/`version`).
    pub texture: Option<Arc<TextureData>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_box_center() {
        let b = BoxItem::standing(7, [1.0, 2.0], 0.5, [1.0, 2.0, 3.0], 45.0);
        assert_eq!(b.center, [1.0, 2.0, 2.0]);
    }

    #[test]
    fn obj_with_normals_round_trips() {
        let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n";
        let m = MeshData::from_obj(obj).unwrap();
        assert_eq!(m.positions.len(), 3);
        assert_eq!(m.indices, vec![0, 1, 2]);
        assert_eq!(m.normals[0], [0.0, 0.0, 1.0]);
        assert!(m.validate().is_ok());
    }

    #[test]
    fn obj_quad_fan_and_flat_normals() {
        // A quad with no normals: fan-triangulated, flat normals generated.
        let obj = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
        let m = MeshData::from_obj(obj).unwrap();
        assert_eq!(m.indices.len(), 6); // two triangles
        assert_eq!(m.normals.len(), m.positions.len());
        assert!(m.validate().is_ok());
        // Negative (relative) indices resolve too.
        let rel = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n";
        assert_eq!(MeshData::from_obj(rel).unwrap().indices.len(), 3);
        assert!(MeshData::from_obj("# empty\n").is_err());
    }

    // Loads a real extracted drawable OBJ into the editor's mesh type.
    // Ignored by default (needs a file); run with the path in VODKA_OBJ_CHECK:
    //   cargo test -p vodka-view3d real_obj_loads -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_obj_loads() {
        let path = std::env::var("VODKA_OBJ_CHECK").expect("set VODKA_OBJ_CHECK");
        let text = std::fs::read_to_string(&path).expect("read obj");
        let m = MeshData::from_obj(&text).expect("parse obj");
        m.validate().expect("valid mesh");
        eprintln!(
            "loaded {} vertices, {} triangles, bounds {:?}",
            m.positions.len(),
            m.indices.len() / 3,
            m.bounds()
        );
        assert!(m.positions.len() > 1000 && m.indices.len() > 3000);
    }

    #[test]
    fn obj_texture_coords_are_kept_and_v_flipped() {
        // Two triangles sharing a diffuse texture: UVs preserved per vertex.
        let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\n\
                   vt 0 0\nvt 1 0\nvt 0 1\n\
                   vn 0 0 1\n\
                   f 1/1/1 2/2/1 3/3/1\n";
        let m = MeshData::from_obj(obj).unwrap();
        assert_eq!(m.uvs.len(), m.positions.len());
        // OBJ v axis is flipped to top-left origin: (0,0)->(0,1), (0,1)->(0,0).
        assert_eq!(m.uvs[0], [0.0, 1.0]);
        assert_eq!(m.uvs[2], [0.0, 0.0]);
        assert!(m.validate().is_ok());
        // A mesh without vt carries no UVs (stays untextured).
        let plain = MeshData::from_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n").unwrap();
        assert!(plain.uvs.is_empty());
        // Distinct UVs on a shared position split the vertex (no over-dedup).
        let split = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 1\nvn 0 0 1\n\
                     f 1/1/1 2/1/1 3/1/1\nf 1/2/1 2/2/1 3/2/1\n";
        let ms = MeshData::from_obj(split).unwrap();
        assert!(ms.uvs.len() >= 4, "shared position with two UVs must split");
        assert!(ms.validate().is_ok());
    }

    #[test]
    fn texture_data_validation() {
        let t = TextureData { width: 2, height: 1, rgba: vec![0; 8] };
        assert!(t.validate().is_ok());
        let bad = TextureData { width: 2, height: 2, rgba: vec![0; 8] };
        assert!(bad.validate().is_err(), "16 bytes needed for 2x2 RGBA");
        let zero = TextureData { width: 0, height: 4, rgba: vec![] };
        assert!(zero.validate().is_err());
    }

    // Loads a real authentic textured model exported by gamefiles
    // (model.obj + model.mtl + tex_*.mmtx). Ignored by default (needs files);
    // point VODKA_MODEL_DIR at the export directory:
    //   cargo test -p vodka-view3d authentic_textured_model -- --ignored --nocapture
    #[test]
    #[ignore]
    fn authentic_textured_model_loads() {
        let dir = std::path::PathBuf::from(std::env::var("VODKA_MODEL_DIR").expect("set VODKA_MODEL_DIR"));
        let obj = std::fs::read_to_string(dir.join("model.obj")).expect("read obj");
        let mtl = std::fs::read_to_string(dir.join("model.mtl")).ok();
        // The .mmtx sits beside the PNG named in map_Kd, with the same stem.
        let m = TexturedModel::load(&obj, mtl.as_deref(), |png_name| {
            let mmtx = std::path::Path::new(png_name).with_extension("mmtx");
            std::fs::read(dir.join(mmtx)).ok()
        })
        .expect("load textured model");
        m.mesh.validate().expect("valid mesh");
        let t = m.texture.as_ref().expect("texture attached");
        t.validate().expect("valid texture");
        eprintln!(
            "mesh {} verts / {} tris / {} uvs; texture {}x{} ({} bytes)",
            m.mesh.positions.len(), m.mesh.indices.len() / 3, m.mesh.uvs.len(),
            t.width, t.height, t.rgba.len()
        );
        assert_eq!(m.mesh.uvs.len(), m.mesh.positions.len(), "every vertex has a UV");
        assert!(m.mesh.positions.len() > 1000);
    }

    #[test]
    fn mmtx_round_trips_and_rejects_corruption() {
        let t = TextureData { width: 2, height: 2, rgba: (0..16).collect() };
        let enc = t.to_mmtx();
        assert_eq!(&enc[0..4], b"MMTX");
        let back = TextureData::from_mmtx(&enc).unwrap();
        assert_eq!(back, t);
        assert!(TextureData::from_mmtx(b"XXXX\x01").is_err(), "bad magic");
        let mut short = enc.clone();
        short.pop(); // one byte missing -> dimensions no longer match
        assert!(TextureData::from_mmtx(&short).is_err());
    }

    #[test]
    fn mtl_diffuse_extraction() {
        assert_eq!(mtl_diffuse("newmtl m\nKd 1 1 1\nmap_Kd diffuse.mmtx\n").as_deref(), Some("diffuse.mmtx"));
        // Directory prefixes are dropped; the name is resolved beside the model.
        assert_eq!(mtl_diffuse("map_Kd textures\\body.mmtx\n").as_deref(), Some("body.mmtx"));
        assert_eq!(mtl_diffuse("map_Kd  ./a/b/tex.mmtx").as_deref(), Some("tex.mmtx"));
        assert_eq!(mtl_diffuse("newmtl m\nKd 1 1 1\n"), None);
    }

    #[test]
    fn textured_model_assembly() {
        let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nf 1/1/1 2/2/1 3/3/1\n";
        let mtl = "newmtl m\nmap_Kd tex.mmtx\n";
        let tex = TextureData { width: 1, height: 1, rgba: vec![9, 8, 7, 255] }.to_mmtx();
        let m = TexturedModel::load(obj, Some(mtl), |name| (name == "tex.mmtx").then(|| tex.clone())).unwrap();
        assert_eq!(m.mesh.uvs.len(), m.mesh.positions.len());
        assert_eq!(m.texture.as_ref().unwrap().rgba, vec![9, 8, 7, 255]);
        // No MTL / no texture file: mesh still loads, just untextured.
        let plain = TexturedModel::load(obj, None, |_| None).unwrap();
        assert!(plain.texture.is_none() && !plain.mesh.positions.is_empty());
        // UV-less mesh never attaches a texture even if one is offered.
        let nouv = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n";
        let n = TexturedModel::load(nouv, Some(mtl), |_| Some(tex.clone())).unwrap();
        assert!(n.texture.is_none());
        // And it becomes a scene instance that carries the texture.
        let inst = m.into_instance(42, 1, [5.0, 6.0, 7.0]);
        assert_eq!(inst.id, 42);
        assert_eq!(inst.offset, [5.0, 6.0, 7.0]);
        assert!(inst.texture.is_some() && !inst.data.uvs.is_empty());
    }

    #[test]
    fn mesh_validation_and_bounds() {
        let mut m = MeshData {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, -1.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            colors: vec![],
            uvs: vec![],
        };
        assert!(m.validate().is_ok());
        assert_eq!(m.bounds(), Some(([0.0, 0.0, -1.0], [1.0, 2.0, 0.0])));
        m.indices.push(0);
        assert!(m.validate().is_err());
        m.indices = vec![0, 1, 3];
        assert!(m.validate().is_err());
        m.indices = vec![0, 1, 2];
        m.normals.pop();
        assert!(m.validate().is_err());
        assert_eq!(MeshData::default().bounds(), None);
    }

    #[test]
    fn vertex_colours_are_optional_but_must_match() {
        let mut m = MeshData {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            colors: vec![],
            uvs: vec![],
        };
        assert!(m.validate().is_ok(), "no colours: the instance colour alone");
        m.colors = vec![[0.5, 0.6, 0.7]; 3];
        assert!(m.validate().is_ok());
        assert_eq!(m.vertex_color(1), [0.5, 0.6, 0.7]);
        m.colors.pop();
        assert!(m.validate().is_err());
        m.colors.clear();
        assert_eq!(m.vertex_color(1), [1.0, 1.0, 1.0]);
    }

    #[test]
    fn flat_normals_follow_winding() {
        // A counter-clockwise triangle seen from above faces up.
        let m = MeshData::flat_from_triangles(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], &[0, 1, 2, 0, 2, 1, 0, 1, 9]);
        assert!(m.validate().is_ok());
        assert_eq!(m.positions.len(), 6, "the bad triangle is skipped");
        assert_eq!(m.normals[0], [0.0, 0.0, 1.0]);
        assert_eq!(m.normals[3], [0.0, 0.0, -1.0]);
    }
}

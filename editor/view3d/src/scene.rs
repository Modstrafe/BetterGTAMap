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
    pub boxes: Vec<BoxItem>,
    pub markers: Vec<Marker>,
    pub meshes: Vec<MeshInstance>,
    /// Hide the ground grid (shown by default).
    pub hide_grid: bool,
    /// The height of the ground under a scene point, when the host knows it.
    /// With it a dragged box follows the ground (see [`crate::pick::DragState`]).
    pub ground: Option<Ground>,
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
    fn mesh_validation_and_bounds() {
        let mut m = MeshData {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, -1.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            indices: vec![0, 1, 2],
            colors: vec![],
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

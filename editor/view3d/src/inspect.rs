//! Geometry inspection and analysis on a [`MeshData`] (metres, z up).
//!
//! These are pure, allocation-light analyses the editor runs over a mesh for
//! *inspection* — independent of how the mesh was obtained. They are written to
//! serve the editor tooling the world's **collision** geometry (RAGE `phBound`,
//! resource type 6) enables once decoded — collision visualisation, spatial
//! occupancy, building cross-sections, walkable-space and doorway-clearance
//! analysis, and object-placement validation — but they are deliberately format
//! agnostic and are exercised here against clearly synthetic fixtures.
//!
//! IMPORTANT: collision geometry is **not** the visible production world
//! geometry; nothing here presents a collision mesh as an authentic visual map.
//! These functions measure occupancy, clearance and walkability of whatever mesh
//! they are handed.
//!
//! Conventions match the viewport: x east, y north, **z up**.

use crate::math::Vec3;
use crate::scene::MeshData;

/// Iterate a mesh's triangles as `[a, b, c]` corner points (world/mesh frame).
/// Indices out of range are skipped.
pub fn triangles(mesh: &MeshData) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    mesh.indices.chunks_exact(3).filter_map(move |t| {
        let g = |i: u32| mesh.positions.get(i as usize).copied().map(Vec3::from);
        Some([g(t[0])?, g(t[1])?, g(t[2])?])
    })
}

/// The face normal of a triangle (not normalised; its length is twice the area).
fn face_normal(tri: &[Vec3; 3]) -> Vec3 {
    (tri[1] - tri[0]).cross(tri[2] - tri[0])
}

// --- Building cross-sections -------------------------------------------------

/// A horizontal slice through the mesh at height `z`, as XY line segments —
/// the outline a floor plan / building cross-section would show at that level.
///
/// Each triangle that straddles the plane contributes exactly one segment
/// (`[[x0, y0], [x1, y1]]`). Triangles fully above or below, or lying in the
/// plane, contribute nothing. Segments are returned in triangle order, which is
/// deterministic for a given mesh.
pub fn cross_section_z(mesh: &MeshData, z: f32) -> Vec<[[f32; 2]; 2]> {
    let mut out = Vec::new();
    for tri in triangles(mesh) {
        // "above" uses a half-open convention so a vertex exactly on the plane
        // counts as above; a non-coplanar triangle then yields exactly 0 or 2
        // edge crossings.
        let above = [tri[0].z >= z, tri[1].z >= z, tri[2].z >= z];
        if above[0] == above[1] && above[1] == above[2] {
            continue; // wholly on one side
        }
        let mut pts: Vec<[f32; 2]> = Vec::with_capacity(2);
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if above[i] != above[j] {
                let (a, b) = (tri[i], tri[j]);
                let denom = a.z - b.z;
                let t = if denom.abs() > f32::EPSILON { (a.z - z) / denom } else { 0.0 };
                pts.push([a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t]);
            }
        }
        if pts.len() == 2 {
            out.push([pts[0], pts[1]]);
        }
    }
    out
}

// --- Walkable-space analysis -------------------------------------------------

/// Result of [`walkable_surface`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WalkableReport {
    /// Triangles whose up-facing normal is within the slope limit.
    pub triangles: usize,
    /// Their true (3-D) surface area, m².
    pub surface_area: f32,
    /// Their area projected onto the ground plane, m² — the usable floor area.
    pub floor_area: f32,
}

/// Total walkable surface: upward-facing triangles whose tilt from horizontal is
/// at most `max_slope_deg`. Reports triangle count, 3-D surface area, and the
/// ground-projected floor area (surface area times the cosine of the tilt).
///
/// Downward-facing triangles (ceilings) and over-steep faces (walls) are
/// excluded. `max_slope_deg` is clamped to `[0, 89]`.
pub fn walkable_surface(mesh: &MeshData, max_slope_deg: f32) -> WalkableReport {
    let cos_thr = max_slope_deg.clamp(0.0, 89.0).to_radians().cos();
    let mut r = WalkableReport::default();
    for tri in triangles(mesh) {
        let n = face_normal(&tri);
        let len = n.length();
        if len <= f32::EPSILON {
            continue; // degenerate
        }
        let up = n.z / len; // cosine of tilt from +Z; negative = faces down
        if up >= cos_thr {
            let area3 = 0.5 * len;
            r.triangles += 1;
            r.surface_area += area3;
            r.floor_area += area3 * up; // projection onto XY
        }
    }
    r
}

// --- Doorway clearance / vertical headroom -----------------------------------

/// Barycentric test: is `(x, y)` inside the XY projection of `tri`? Returns the
/// surface height `z` there, or `None` when outside or the triangle is vertical
/// (no single height).
fn column_hit(tri: &[Vec3; 3], x: f32, y: f32) -> Option<f32> {
    let (a, b, c) = (tri[0], tri[1], tri[2]);
    // 2-D barycentric coordinates in the XY plane.
    let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if d.abs() <= f32::EPSILON {
        return None; // degenerate in XY (edge-on)
    }
    let l1 = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
    let l2 = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
    let l3 = 1.0 - l1 - l2;
    let eps = -1e-5;
    if l1 < eps || l2 < eps || l3 < eps {
        return None; // outside
    }
    Some(a.z * l1 + b.z * l2 + c.z * l3)
}

/// The sorted (ascending) heights at which a vertical line through `(x, y)`
/// crosses the mesh's surfaces — e.g. floor then ceiling then roof. Useful for
/// headroom and doorway-clearance checks.
pub fn vertical_hits(mesh: &MeshData, x: f32, y: f32) -> Vec<f32> {
    let mut zs: Vec<f32> = triangles(mesh).filter_map(|t| column_hit(&t, x, y)).collect();
    zs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // Collapse coincident crossings: when the column passes through a shared
    // triangle edge both adjacent triangles report the same height, but that is
    // one surface. Merge heights within a 0.1 mm tolerance.
    zs.dedup_by(|a, b| (*a - *b).abs() <= 1e-4);
    zs
}

/// Vertical clearance above `floor_z` at `(x, y)`: the gap up to the next
/// surface strictly above it, or `None` when nothing is above (open sky).
///
/// `floor_z` is matched with a small tolerance so passing a known floor height
/// returns the headroom above *that* floor, not zero.
pub fn headroom_above(mesh: &MeshData, x: f32, y: f32, floor_z: f32) -> Option<f32> {
    vertical_hits(mesh, x, y)
        .into_iter()
        .find(|&z| z > floor_z + 1e-3)
        .map(|z| z - floor_z)
}

// --- Object-placement validation (box vs geometry) ---------------------------

/// Does the axis-aligned box `[min, max]` overlap any triangle of the mesh?
/// Exact triangle/AABB test (separating-axis, Akenine-Möller). Used to validate
/// that a placed object does not intersect existing geometry.
pub fn box_overlaps_geometry(mesh: &MeshData, min: [f32; 3], max: [f32; 3]) -> bool {
    let center = Vec3::from([(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5, (min[2] + max[2]) * 0.5]);
    let half = [(max[0] - min[0]) * 0.5, (max[1] - min[1]) * 0.5, (max[2] - min[2]) * 0.5];
    triangles(mesh).any(|tri| tri_aabb_overlap(&[tri[0] - center, tri[1] - center, tri[2] - center], &half))
}

/// Triangle (already translated so the box is centred at the origin) vs an
/// axis-aligned box of the given half-extents.
fn tri_aabb_overlap(v: &[Vec3; 3], h: &[f32; 3]) -> bool {
    // 3 box-face axes: the triangle's AABB must overlap the box on x, y, z.
    for k in 0..3 {
        let (mut lo, mut hi) = (comp(v[0], k), comp(v[0], k));
        for p in &v[1..] {
            lo = lo.min(comp(*p, k));
            hi = hi.max(comp(*p, k));
        }
        if lo > h[k] || hi < -h[k] {
            return false;
        }
    }
    // Triangle face-normal axis.
    let e = [v[1] - v[0], v[2] - v[1], v[0] - v[2]];
    let n = e[0].cross(e[1]);
    let d = n.dot(v[0]);
    let r = h[0] * n.x.abs() + h[1] * n.y.abs() + h[2] * n.z.abs();
    if d.abs() > r {
        return false;
    }
    // 9 edge cross-axis tests (triangle edge x each box axis).
    for edge in &e {
        for axis in 0..3 {
            let a = cross_axis(*edge, axis);
            let p0 = a.dot(v[0]);
            let p1 = a.dot(v[1]);
            let p2 = a.dot(v[2]);
            let (pmin, pmax) = (p0.min(p1).min(p2), p0.max(p1).max(p2));
            let rad = h[0] * a.x.abs() + h[1] * a.y.abs() + h[2] * a.z.abs();
            if pmin > rad || pmax < -rad {
                return false;
            }
        }
    }
    true
}

fn comp(v: Vec3, k: usize) -> f32 {
    [v.x, v.y, v.z][k]
}

/// Cross product of an edge with box axis `k` (unit x/y/z).
fn cross_axis(e: Vec3, k: usize) -> Vec3 {
    match k {
        0 => Vec3::from([0.0, -e.z, e.y]),
        1 => Vec3::from([e.z, 0.0, -e.x]),
        _ => Vec3::from([-e.y, e.x, 0.0]),
    }
}

// --- Spatial occupancy -------------------------------------------------------

/// A coarse 3-D occupancy grid over a mesh's bounds: which `cell`-metre voxels
/// contain any surface. For spatial-occupancy analysis and a quick collision
/// footprint.
#[derive(Clone, Debug)]
pub struct OccupancyGrid {
    pub origin: [f32; 3],
    pub cell: f32,
    pub dims: [usize; 3],
    occ: Vec<bool>,
}

impl OccupancyGrid {
    pub fn dim(&self) -> [usize; 3] {
        self.dims
    }
    fn index(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.dims[1] + j) * self.dims[0] + i
    }
    /// Is voxel `(i, j, k)` occupied? Out-of-range returns `false`.
    pub fn is_occupied(&self, i: usize, j: usize, k: usize) -> bool {
        if i >= self.dims[0] || j >= self.dims[1] || k >= self.dims[2] {
            return false;
        }
        self.occ[self.index(i, j, k)]
    }
    /// Number of occupied voxels.
    pub fn occupied(&self) -> usize {
        self.occ.iter().filter(|&&b| b).count()
    }
    /// Total voxel count.
    pub fn total(&self) -> usize {
        self.occ.len()
    }
    /// Fraction of voxels that hold surface, 0..1.
    pub fn fill_fraction(&self) -> f32 {
        if self.occ.is_empty() {
            0.0
        } else {
            self.occupied() as f32 / self.occ.len() as f32
        }
    }
}

/// Build an [`OccupancyGrid`] of `cell`-metre voxels over the mesh's bounds.
/// Each triangle is sampled on a barycentric lattice fine enough (relative to
/// `cell`) that no voxel it passes through is missed. `cell` is clamped to be
/// positive; an empty mesh yields a zero-dimension grid.
pub fn occupancy(mesh: &MeshData, cell: f32) -> OccupancyGrid {
    let cell = cell.max(1e-3);
    let Some((lo, hi)) = mesh.bounds() else {
        return OccupancyGrid { origin: [0.0; 3], cell, dims: [0, 0, 0], occ: Vec::new() };
    };
    let dims = [
        (((hi[0] - lo[0]) / cell).floor() as usize) + 1,
        (((hi[1] - lo[1]) / cell).floor() as usize) + 1,
        (((hi[2] - lo[2]) / cell).floor() as usize) + 1,
    ];
    let mut grid = OccupancyGrid { origin: lo, cell, dims, occ: vec![false; dims[0] * dims[1] * dims[2]] };
    let mark = |grid: &mut OccupancyGrid, p: Vec3| {
        let vox = |x: f32, o: f32, n: usize| (((x - o) / grid.cell).floor() as isize).clamp(0, n as isize - 1) as usize;
        let (i, j, k) = (vox(p.x, lo[0], dims[0]), vox(p.y, lo[1], dims[1]), vox(p.z, lo[2], dims[2]));
        let idx = grid.index(i, j, k);
        grid.occ[idx] = true;
    };
    for tri in triangles(mesh) {
        // Sample density from the longest edge so steps are <= half a cell.
        let longest = (tri[1] - tri[0]).length().max((tri[2] - tri[1]).length()).max((tri[0] - tri[2]).length());
        let steps = ((longest / (cell * 0.5)).ceil() as usize).clamp(1, 512);
        for a in 0..=steps {
            for b in 0..=(steps - a) {
                let (u, v) = (a as f32 / steps as f32, b as f32 / steps as f32);
                let w = 1.0 - u - v;
                let p = tri[0] * w + tri[1] * u + tri[2] * v;
                mark(&mut grid, p);
            }
        }
    }
    grid
}

// --- Enclosure / interior volume ---------------------------------------------

/// Möller–Trumbore ray/triangle intersection. Returns the ray parameter `t > 0`
/// at the hit, or `None`. `dir` need not be unit length.
fn ray_triangle(orig: Vec3, dir: Vec3, tri: &[Vec3; 3]) -> Option<f32> {
    let e1 = tri[1] - tri[0];
    let e2 = tri[2] - tri[0];
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() <= 1e-9 {
        return None; // ray parallel to triangle
    }
    let inv = 1.0 / det;
    let tvec = orig - tri[0];
    let u = tvec.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tvec.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t > 1e-6 {
        Some(t)
    } else {
        None
    }
}

/// Is `point` inside the (assumed closed) mesh? Casts a ray along +X and counts
/// surface crossings: an odd count means inside. Correct for a watertight mesh
/// with consistent winding; a point exactly on a surface is unreliable, as for
/// any parity test.
pub fn point_in_mesh(mesh: &MeshData, point: [f32; 3]) -> bool {
    let orig = Vec3::from(point);
    // A faintly off-axis direction so the ray does not graze a shared triangle
    // edge or an axis-aligned face (which would be double-counted and flip the
    // parity). The tiny tilt does not change which closed volume contains it.
    let dir = Vec3::from([1.0, 7.3e-4, 3.1e-4]);
    let crossings = triangles(mesh).filter(|t| ray_triangle(orig, dir, t).is_some()).count();
    crossings % 2 == 1
}

/// The volume enclosed by a closed triangle mesh, m³ (divergence theorem: the
/// summed signed tetrahedron volumes from the origin). Returns the absolute
/// value, so winding direction does not matter. Meaningless for an open mesh.
pub fn enclosed_volume(mesh: &MeshData) -> f32 {
    let mut v6 = 0.0f32;
    for t in triangles(mesh) {
        v6 += t[0].dot(t[1].cross(t[2]));
    }
    (v6 / 6.0).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clearly SYNTHETIC unit box [0,0,0]..[1,1,1], 12 triangles, flat-shaded.
    /// Not authentic game data.
    fn unit_box() -> MeshData {
        let p = [
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0],
        ];
        let idx = [
            0, 2, 1, 0, 3, 2, // bottom (z=0), normal -z
            4, 5, 6, 4, 6, 7, // top (z=1), normal +z
            0, 1, 5, 0, 5, 4, // front y=0
            1, 2, 6, 1, 6, 5, // right x=1
            2, 3, 7, 2, 7, 6, // back y=1
            3, 0, 4, 3, 4, 7, // left x=0
        ];
        MeshData::flat_from_triangles(&p, &idx)
    }

    #[test]
    fn cross_section_cuts_the_four_walls() {
        let m = unit_box();
        // A horizontal cut mid-height meets the four vertical walls: the two
        // triangles of each wall each straddle z=0.5, so 8 segments.
        let segs = cross_section_z(&m, 0.5);
        assert_eq!(segs.len(), 8, "four walls, two triangles each, straddle the plane");
        // Every segment endpoint sits on the box's XY perimeter.
        for [a, b] in &segs {
            for p in [a, b] {
                let on_edge = p[0].abs() < 1e-4 || (p[0] - 1.0).abs() < 1e-4 || p[1].abs() < 1e-4 || (p[1] - 1.0).abs() < 1e-4;
                assert!(on_edge, "endpoint {p:?} not on the box perimeter");
            }
        }
    }

    #[test]
    fn cross_section_misses_a_plane_outside_the_box() {
        let m = unit_box();
        assert!(cross_section_z(&m, 2.0).is_empty());
        assert!(cross_section_z(&m, -1.0).is_empty());
    }

    #[test]
    fn walkable_surface_finds_only_the_top_face() {
        let m = unit_box();
        let r = walkable_surface(&m, 5.0); // near-flat only
        // Only the top face (z=1, +Z normal) qualifies: area 1 m², 2 triangles.
        assert_eq!(r.triangles, 2);
        assert!((r.floor_area - 1.0).abs() < 1e-4, "floor area {}", r.floor_area);
        assert!((r.surface_area - 1.0).abs() < 1e-4, "surface area {}", r.surface_area);
    }

    #[test]
    fn walkable_surface_excludes_walls_and_ceilings() {
        // A single steep triangle (near vertical) is not walkable.
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let wall = MeshData::flat_from_triangles(&p, &[0, 1, 2]);
        assert_eq!(walkable_surface(&wall, 30.0).triangles, 0);
    }

    #[test]
    fn headroom_from_floor_to_ceiling_is_the_box_height() {
        let m = unit_box();
        // A column through the box interior crosses bottom (z=0) and top (z=1).
        let hits = vertical_hits(&m, 0.5, 0.5);
        assert_eq!(hits.len(), 2, "floor and ceiling");
        assert!((hits[0]).abs() < 1e-4 && (hits[1] - 1.0).abs() < 1e-4);
        let head = headroom_above(&m, 0.5, 0.5, 0.0).expect("ceiling above floor");
        assert!((head - 1.0).abs() < 1e-4, "headroom {head}");
    }

    #[test]
    fn headroom_is_none_outside_the_footprint() {
        let m = unit_box();
        assert!(vertical_hits(&m, 5.0, 5.0).is_empty());
        assert!(headroom_above(&m, 5.0, 5.0, 0.0).is_none());
    }

    #[test]
    fn box_overlap_detects_intrusion_and_clearance() {
        let m = unit_box();
        // A small box fully inside the unit box overlaps its walls? The interior
        // box touches no surface, but a box spanning a wall does.
        assert!(box_overlaps_geometry(&m, [-0.1, 0.4, 0.4], [0.1, 0.6, 0.6]), "straddles the x=0 wall");
        // A box well clear of the geometry does not overlap.
        assert!(!box_overlaps_geometry(&m, [5.0, 5.0, 5.0], [6.0, 6.0, 6.0]), "far away");
    }

    #[test]
    fn occupancy_grid_marks_the_shell_not_the_hollow_centre() {
        let m = unit_box();
        let g = occupancy(&m, 0.25);
        assert_eq!(g.dim(), [5, 5, 5]);
        // The shell is occupied; the very centre voxel (2,2,2) is hollow.
        assert!(g.occupied() > 0);
        assert!(!g.is_occupied(2, 2, 2), "hollow box interior should be empty");
        // Corners are on the shell.
        assert!(g.is_occupied(0, 0, 0));
        assert!(g.fill_fraction() > 0.0 && g.fill_fraction() < 1.0);
    }

    #[test]
    fn point_in_mesh_distinguishes_inside_from_outside() {
        let m = unit_box();
        assert!(point_in_mesh(&m, [0.5, 0.5, 0.5]), "centre is inside");
        assert!(!point_in_mesh(&m, [1.5, 0.5, 0.5]), "beyond +x face is outside");
        assert!(!point_in_mesh(&m, [-0.5, 0.5, 0.5]), "before -x face is outside");
        assert!(!point_in_mesh(&m, [0.5, 0.5, 2.0]), "above the box is outside");
    }

    #[test]
    fn enclosed_volume_of_the_unit_box_is_one() {
        let m = unit_box();
        assert!((enclosed_volume(&m) - 1.0).abs() < 1e-4, "volume {}", enclosed_volume(&m));
        // A 2x3x4 box encloses 24 m³.
        let p = [
            [0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 3.0, 0.0], [0.0, 3.0, 0.0],
            [0.0, 0.0, 4.0], [2.0, 0.0, 4.0], [2.0, 3.0, 4.0], [0.0, 3.0, 4.0],
        ];
        let idx = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4,
            1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
        ];
        let big = MeshData::flat_from_triangles(&p, &idx);
        assert!((enclosed_volume(&big) - 24.0).abs() < 1e-3, "volume {}", enclosed_volume(&big));
    }

    #[test]
    fn empty_mesh_is_well_defined() {
        let m = MeshData::default();
        assert!(cross_section_z(&m, 0.0).is_empty());
        assert_eq!(walkable_surface(&m, 45.0).triangles, 0);
        assert!(vertical_hits(&m, 0.0, 0.0).is_empty());
        assert_eq!(occupancy(&m, 1.0).total(), 0);
        assert!(!box_overlaps_geometry(&m, [0.0; 3], [1.0; 3]));
        assert!(!point_in_mesh(&m, [0.0; 3]));
        assert_eq!(enclosed_volume(&m), 0.0);
    }
}

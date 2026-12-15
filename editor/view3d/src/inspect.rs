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
use crate::scene::{MeshData, MeshInstance};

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
    /// The middle of a voxel.
    pub fn center(&self, i: usize, j: usize, k: usize) -> [f32; 3] {
        let at = |n: usize, k: usize| self.origin[k] + (n as f32 + 0.5) * self.cell;
        [at(i, 0), at(j, 1), at(k, 2)]
    }
    /// The middles of the occupied voxels, lowest layer first.
    pub fn occupied_centers(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        let [x, y, _] = self.dims;
        self.occ.iter().enumerate().filter(|(_, o)| **o).map(move |(n, _)| self.center(n % x, n / x % y, n / (x * y)))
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

/// No grid gets more voxels than this; the cells grow instead.
const MAX_VOXELS: usize = 2_000_000;

/// Build an [`OccupancyGrid`] of `cell`-metre voxels over the mesh's bounds.
/// An empty mesh yields a zero-dimension grid.
pub fn occupancy(mesh: &MeshData, cell: f32) -> OccupancyGrid {
    match mesh.bounds() {
        Some((lo, hi)) => occupancy_in(mesh, cell, lo, hi),
        None => OccupancyGrid { origin: [0.0; 3], cell: cell.max(1e-3), dims: [0, 0, 0], occ: Vec::new() },
    }
}

/// As [`occupancy`], over the box from `lo` to `hi` only: what reaches out of it
/// neither counts nor makes the grid bigger. A voxel is occupied when a triangle
/// really passes through it (an exact test, not samples). The cells are made
/// larger than `cell` when the box would need more than two million of them.
pub fn occupancy_in(mesh: &MeshData, cell: f32, lo: [f32; 3], hi: [f32; 3]) -> OccupancyGrid {
    let mut cell = cell.max(1e-3);
    let size = |k: usize| (hi[k] - lo[k]).max(0.0);
    let dims_for = |cell: f32| [0, 1, 2].map(|k| ((size(k) / cell) as usize).saturating_add(1));
    while dims_for(cell).iter().fold(1usize, |n, d| n.saturating_mul(*d)) > MAX_VOXELS {
        cell *= 1.25;
    }
    let dims = dims_for(cell);
    let mut grid = OccupancyGrid { origin: lo, cell, dims, occ: vec![false; dims[0] * dims[1] * dims[2]] };
    let half = [cell * 0.5; 3];
    for tri in triangles(mesh) {
        let (tlo, thi) = (tri[0].min(tri[1]).min(tri[2]), tri[0].max(tri[1]).max(tri[2]));
        if (0..3).any(|k| comp(thi, k) < lo[k] || comp(tlo, k) > hi[k]) {
            continue;
        }
        let range = |k: usize| {
            let at = |v: f32| (((v - lo[k]) / cell).floor().max(0.0) as usize).min(dims[k] - 1);
            at(comp(tlo, k))..=at(comp(thi, k))
        };
        for k in range(2) {
            for j in range(1) {
                for i in range(0) {
                    let at = grid.index(i, j, k);
                    if grid.occ[at] {
                        continue;
                    }
                    let c = Vec3::from(grid.center(i, j, k));
                    grid.occ[at] = tri_aabb_overlap(&[tri[0] - c, tri[1] - c, tri[2] - c], &half);
                }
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

// --- Space classification ----------------------------------------------------

/// How a queried location was classified. **Missing geometry is never reported
/// as empty** — the absence of data is its own distinct state, so a region the
/// world decoder has not produced is never silently treated as a hollow room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpaceClass {
    /// Enclosed, clear, and confirmed by external metadata as a known interior.
    ConfirmedInterior,
    /// Enclosed and clear, but not tagged as a known existing interior.
    EmptyEnclosed,
    /// Enclosed, but geometry intrudes into the immediate clearance volume.
    Obstructed,
    /// No geometry data covers this location — unknown, explicitly NOT empty.
    MissingGeometry,
    /// Geometry is present but the point is not inside a closed volume
    /// (open / exterior), or the evidence is ambiguous.
    Unknown,
}

/// Tuning for [`classify_space`].
#[derive(Clone, Copy, Debug)]
pub struct ClassifyParams {
    /// How far beyond the mesh's own bounds still counts as "covered by data",
    /// metres. A point outside this margin is [`SpaceClass::MissingGeometry`].
    pub coverage_margin: f32,
    /// Half-extent of the clearance box tested for obstructions, metres.
    pub clearance: f32,
    /// Whether external metadata confirms this is a known existing interior.
    /// Pure geometry cannot establish this, so it is supplied by the caller;
    /// `false` keeps an enclosed space at [`SpaceClass::EmptyEnclosed`].
    pub confirmed_interior: bool,
}

impl Default for ClassifyParams {
    fn default() -> Self {
        ClassifyParams { coverage_margin: 2.0, clearance: 0.3, confirmed_interior: false }
    }
}

/// Classify the space at `point` within `mesh`. The order of tests guarantees
/// that a location with no surrounding data is [`SpaceClass::MissingGeometry`],
/// never confused with an empty room.
pub fn classify_space(mesh: &MeshData, point: [f32; 3], params: ClassifyParams) -> SpaceClass {
    let Some((lo, hi)) = mesh.bounds() else {
        return SpaceClass::MissingGeometry; // no data at all
    };
    let m = params.coverage_margin.max(0.0);
    let covered = (0..3).all(|k| point[k] >= lo[k] - m && point[k] <= hi[k] + m);
    if !covered {
        return SpaceClass::MissingGeometry; // outside the decoded data footprint
    }
    if !point_in_mesh(mesh, point) {
        return SpaceClass::Unknown; // present but open/exterior/ambiguous
    }
    let c = params.clearance.max(0.0);
    let bmin = [point[0] - c, point[1] - c, point[2] - c];
    let bmax = [point[0] + c, point[1] + c, point[2] + c];
    if box_overlaps_geometry(mesh, bmin, bmax) {
        return SpaceClass::Obstructed;
    }
    if params.confirmed_interior {
        SpaceClass::ConfirmedInterior
    } else {
        SpaceClass::EmptyEnclosed
    }
}

// --- Scene-level analysis (bake instances, then inspect) ---------------------

/// Bake a scene's [`MeshInstance`]s into one world-space mesh: each instance's
/// vertices and normals are rotated by its heading (about +Z) and shifted by its
/// offset. The result is what the inspection analyses run on.
pub fn merge_instances(instances: &[MeshInstance]) -> MeshData {
    let mut out = MeshData::default();
    for inst in instances {
        let base = out.positions.len() as u32;
        let off = Vec3::from(inst.offset);
        for p in &inst.data.positions {
            out.positions.push((Vec3::from(*p).rotated_z(inst.heading) + off).to_array());
        }
        for n in &inst.data.normals {
            out.normals.push(Vec3::from(*n).rotated_z(inst.heading).to_array());
        }
        while out.normals.len() < out.positions.len() {
            out.normals.push([0.0, 0.0, 1.0]);
        }
        out.indices.extend(inst.data.indices.iter().map(|i| base + i));
    }
    out
}

/// Bake instances into world space but keep only triangles that reach within
/// `radius` (Chebyshev) of `center`, also when all their corners are outside it — a local neighbourhood around the probe, so
/// occupancy grids and analyses stay bounded over a large streamed world. The
/// result is de-indexed (three vertices per triangle). A `radius` that comfortably
/// exceeds the enclosing room keeps enclosure tests correct.
pub fn merge_instances_near(instances: &[MeshInstance], center: [f32; 3], radius: f32) -> MeshData {
    let c = Vec3::from(center);
    let r = radius.max(0.0);
    let mut out = MeshData::default();
    for inst in instances {
        let off = Vec3::from(inst.offset);
        let wv: Vec<Vec3> = inst.data.positions.iter().map(|p| Vec3::from(*p).rotated_z(inst.heading) + off).collect();
        for tri in inst.data.indices.chunks_exact(3) {
            let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if idx.iter().any(|&i| i >= wv.len()) {
                continue;
            }
            // By its bounds, not its corners: a big wall or floor passes through
            // the neighbourhood with all its corners outside, and a room without
            // it would look open.
            let t = idx.map(|i| wv[i] - c);
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if (0..3).any(|k| comp(hi, k) < -r || comp(lo, k) > r) {
                continue;
            }
            let base = out.positions.len() as u32;
            for &i in &idx {
                out.positions.push(wv[i].to_array());
                let n = inst.data.normals.get(i).map(|n| Vec3::from(*n).rotated_z(inst.heading).to_array());
                out.normals.push(n.unwrap_or([0.0, 0.0, 1.0]));
            }
            out.indices.extend([base, base + 1, base + 2]);
        }
    }
    out
}

/// A one-shot inspection summary of a scene at a probe point.
#[derive(Clone, Copy, Debug)]
pub struct SceneAnalysis {
    /// The classified condition at the probe point.
    pub class: SpaceClass,
    /// Triangles in the merged mesh.
    pub triangles: usize,
    /// Walkable floor area, m² (up-facing within the slope limit).
    pub walkable_floor_area: f32,
    /// Occupancy grid fill fraction, 0..1.
    pub occupancy_fill: f32,
    /// Enclosed volume of the merged mesh, m³ (meaningful only if closed).
    pub enclosed_volume: f32,
    /// Headroom above the probe point, m, or `None` if nothing is above it.
    pub headroom: Option<f32>,
}

/// Run every inspection analysis over a scene's instances at `probe`. `cell` is
/// the occupancy voxel size (m); `walk_slope_deg` the walkable slope limit.
/// `region_radius` bounds the analysis to a local neighbourhood (Chebyshev) of
/// the probe so occupancy and the merged mesh stay tractable over a large
/// streamed world; pass `<= 0.0` to analyse every instance in full. Pick a
/// radius that comfortably exceeds the enclosing room, or enclosure tests may
/// read an open edge where a far wall was cropped away.
pub fn analyze_instances(
    instances: &[MeshInstance],
    probe: [f32; 3],
    params: ClassifyParams,
    cell: f32,
    walk_slope_deg: f32,
    region_radius: f32,
) -> SceneAnalysis {
    let mesh = if region_radius > 0.0 {
        merge_instances_near(instances, probe, region_radius)
    } else {
        merge_instances(instances)
    };
    let grid = match mesh.bounds() {
        // The part of the neighbourhood that has something in it: triangles may
        // reach far out of it.
        Some((lo, hi)) if region_radius > 0.0 => {
            let cut = |k: usize, v: f32| v.clamp(probe[k] - region_radius, probe[k] + region_radius);
            occupancy_in(&mesh, cell, [0, 1, 2].map(|k| cut(k, lo[k])), [0, 1, 2].map(|k| cut(k, hi[k])))
        }
        _ => occupancy(&mesh, cell),
    };
    SceneAnalysis {
        class: classify_space(&mesh, probe, params),
        triangles: mesh.indices.len() / 3,
        walkable_floor_area: walkable_surface(&mesh, walk_slope_deg).floor_area,
        occupancy_fill: grid.fill_fraction(),
        enclosed_volume: enclosed_volume(&mesh),
        headroom: headroom_above(&mesh, probe[0], probe[1], probe[2]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::MeshInstance;
    use egui::Color32;
    use std::sync::Arc;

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
    fn a_big_triangle_is_kept_and_does_not_blow_up_the_grid() {
        // A wall 2 km long, 3 m in front of the probe; all its corners are far away.
        let wall = MeshData::flat_from_triangles(&[[-1000.0, 3.0, -900.0], [1000.0, 3.0, -900.0], [0.0, 3.0, 900.0]], &[0, 1, 2]);
        let scene = [instance(wall, [0.0; 3], 0.0)];
        let near = merge_instances_near(&scene, [0.0; 3], 5.0);
        assert_eq!(near.indices.len(), 3);
        let a = analyze_instances(&scene, [0.0; 3], ClassifyParams::default(), 0.5, 35.0, 5.0);
        assert_eq!(a.triangles, 1);
        assert!(a.occupancy_fill > 0.9, "the flat wall fills its one-voxel-thick slab ({})", a.occupancy_fill);
        // Even asked for tiny cells over a huge box, the grid stays bounded.
        let g = occupancy_in(&near, 0.01, [-1000.0; 3], [1000.0; 3]);
        assert!(g.total() <= MAX_VOXELS && g.cell > 0.01 && g.occupied() > 0);
    }

    #[test]
    fn occupied_centers_are_the_occupied_voxels() {
        let g = occupancy(&unit_box(), 0.25);
        let all: Vec<_> = g.occupied_centers().collect();
        assert_eq!(all.len(), g.occupied());
        for c in all {
            let at = [0, 1, 2].map(|k| ((c[k] - g.origin[k]) / g.cell) as usize);
            assert!(g.is_occupied(at[0], at[1], at[2]));
        }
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
    fn classify_never_calls_missing_data_empty() {
        let hollow = unit_box();
        let p = ClassifyParams::default();
        // Far outside the decoded footprint: missing, not empty.
        assert_eq!(classify_space(&hollow, [50.0, 50.0, 50.0], p), SpaceClass::MissingGeometry);
        // No mesh at all: missing, not empty.
        assert_eq!(classify_space(&MeshData::default(), [0.0; 3], p), SpaceClass::MissingGeometry);
    }

    #[test]
    fn classify_distinguishes_the_five_states() {
        let box_ = unit_box();
        let base = ClassifyParams { coverage_margin: 2.0, clearance: 0.2, confirmed_interior: false };
        // Interior centre, clear, not tagged -> empty enclosed.
        assert_eq!(classify_space(&box_, [0.5, 0.5, 0.5], base), SpaceClass::EmptyEnclosed);
        // Same, tagged as a known interior -> confirmed.
        let confirmed = ClassifyParams { confirmed_interior: true, ..base };
        assert_eq!(classify_space(&box_, [0.5, 0.5, 0.5], confirmed), SpaceClass::ConfirmedInterior);
        // Enclosed but hard against a wall -> obstructed.
        assert_eq!(classify_space(&box_, [0.1, 0.5, 0.5], base), SpaceClass::Obstructed);
        // Covered by data but outside the closed volume -> unknown (not empty).
        assert_eq!(classify_space(&box_, [1.5, 0.5, 0.5], base), SpaceClass::Unknown);
    }

    fn instance(mesh: MeshData, offset: [f32; 3], heading: f32) -> MeshInstance {
        MeshInstance {
            id: 1,
            version: 0,
            data: Arc::new(mesh),
            offset,
            heading,
            color: Color32::WHITE,
            texture: None,
        }
    }

    #[test]
    fn merge_places_each_instance_in_world_space() {
        let a = instance(unit_box(), [0.0, 0.0, 0.0], 0.0);
        let b = instance(unit_box(), [10.0, 0.0, 0.0], 0.0);
        let merged = merge_instances(&[a, b]);
        let (lo, hi) = merged.bounds().unwrap();
        assert!((lo[0]).abs() < 1e-4 && (hi[0] - 11.0).abs() < 1e-4, "spans both boxes: {lo:?}..{hi:?}");
        assert_eq!(merged.indices.len(), unit_box().indices.len() * 2);
    }

    #[test]
    fn analyze_reports_enclosure_and_floor_for_a_room() {
        let room = instance(unit_box(), [0.0, 0.0, 0.0], 0.0);
        let r = analyze_instances(&[room], [0.5, 0.5, 0.5], ClassifyParams::default(), 0.25, 5.0, 0.0);
        assert_eq!(r.class, SpaceClass::EmptyEnclosed);
        assert!((r.enclosed_volume - 1.0).abs() < 1e-3);
        assert!((r.walkable_floor_area - 1.0).abs() < 1e-3, "top face area");
        assert_eq!(r.headroom, Some(0.5)); // ceiling 0.5 m above the probe
        assert!(r.occupancy_fill > 0.0 && r.occupancy_fill < 1.0);
    }

    #[test]
    fn analyze_outside_the_data_is_missing_not_empty() {
        let room = instance(unit_box(), [0.0, 0.0, 0.0], 0.0);
        let r = analyze_instances(&[room], [50.0, 50.0, 50.0], ClassifyParams::default(), 0.25, 5.0, 0.0);
        assert_eq!(r.class, SpaceClass::MissingGeometry);
    }

    #[test]
    fn region_crop_bounds_analysis_to_the_probe_neighbourhood() {
        // A room at the origin and a far-away box 100 m east. A tight region
        // radius must exclude the far box from the merged mesh and analysis.
        let scene = [
            instance(unit_box(), [0.0, 0.0, 0.0], 0.0),
            instance(unit_box(), [100.0, 0.0, 0.0], 0.0),
        ];
        let cropped = merge_instances_near(&scene, [0.5, 0.5, 0.5], 5.0);
        assert_eq!(cropped.indices.len() / 3, 12, "only the near room survives");
        for p in &cropped.positions {
            assert!(p[0] < 10.0, "no far-box vertices leaked in");
        }
        // The region-bounded analysis still classifies the near room correctly.
        let r = analyze_instances(
            &scene,
            [0.5, 0.5, 0.5],
            ClassifyParams::default(),
            0.25,
            5.0,
            5.0,
        );
        assert_eq!(r.class, SpaceClass::EmptyEnclosed);
        assert_eq!(r.triangles, 12);
        assert!((r.enclosed_volume - 1.0).abs() < 1e-3);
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

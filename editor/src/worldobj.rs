//! Offscreen export of a placed world region as a wireframe OBJ, so world
//! placement can be checked visually in any external model viewer without
//! opening the windowed editor (WORLD-02 verification; no GL window needed).
//!
//! Each tile becomes an axis-aligned box (8 vertices + 12 edges) in scene space
//! (`scene = world - focus`), matching the editor's convention.

use crate::worldregion::WorldRegion;

/// The 12 edges of a cube whose 8 corners are indexed by
/// `i = (x?4) | (y?2) | (z?1)` — each edge joins two corners differing in one
/// axis bit.
const CUBE_EDGES: [(usize, usize); 12] = [
    (0, 1), (0, 2), (0, 4), (1, 3), (1, 5), (2, 3),
    (2, 6), (3, 7), (4, 5), (4, 6), (5, 7), (6, 7),
];

/// Emit the tiles within `radius` metres of the focus as an OBJ wireframe, in
/// scene space. Open in any viewer (Blender, MeshLab, an online OBJ viewer) to
/// see the reconstructed world region's footprint.
pub fn region_wireframe_obj(region: &WorldRegion, radius: f32) -> String {
    let mut s = String::from("# MapMaster world region wireframe (scene = world - focus)\n");
    let f = region.focus;
    let mut base = 0usize;
    let mut tiles = 0usize;
    for t in region.near(radius) {
        let c = [t.center[0] - f[0], t.center[1] - f[1], t.center[2] - f[2]];
        let h = [t.size[0] * 0.5, t.size[1] * 0.5, t.size[2] * 0.5];
        // 8 corners in index order (x) outer, (y) mid, (z) inner.
        for &sx in &[-1.0f32, 1.0] {
            for &sy in &[-1.0f32, 1.0] {
                for &sz in &[-1.0f32, 1.0] {
                    s.push_str(&format!(
                        "v {:.3} {:.3} {:.3}\n",
                        c[0] + sx * h[0], c[1] + sy * h[1], c[2] + sz * h[2]
                    ));
                }
            }
        }
        for (a, b) in CUBE_EDGES {
            s.push_str(&format!("l {} {}\n", base + a + 1, base + b + 1));
        }
        base += 8;
        tiles += 1;
    }
    s.push_str(&format!("# {tiles} tiles\n"));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_tile_is_a_box_wireframe() {
        let mut r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n0,0,0,10,20,4\n");
        r.focus_on([0.0, 0.0, 0.0]);
        let obj = region_wireframe_obj(&r, 100.0);
        let vs = obj.lines().filter(|l| l.starts_with("v ")).count();
        let ls = obj.lines().filter(|l| l.starts_with("l ")).count();
        assert_eq!(vs, 8, "a box has 8 corners");
        assert_eq!(ls, 12, "a box has 12 edges");
        // The +x,+y,+z corner (index 7) sits at half-extents.
        assert!(obj.contains("v 5.000 10.000 2.000"), "corner at half-extents:\n{obj}");
    }

    #[test]
    fn radius_filters_tiles() {
        let mut r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n0,0,0,4,4,4\n1000,0,0,4,4,4\n");
        r.focus_on([0.0, 0.0, 0.0]);
        let near = region_wireframe_obj(&r, 100.0);
        assert_eq!(near.lines().filter(|l| l.starts_with("v ")).count(), 8, "only the near tile");
    }
}

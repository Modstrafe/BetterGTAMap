//! Authentic GTA VI world placement, as world-space tiles.
//!
//! Binary RE of the game established that world entities are placed by an inline
//! fixed-stride transform array inside each `CMapData` resource (levels.rpf
//! resource type 73): the array lies within the resource's entities-extents
//! AABB, each record carries a world-space position (and an archetype name-hash
//! field). The reader's AABB-gated, stride-locked parse recovers 94,475 records
//! across 3,882 resources, cross-checked against the engine's own extents. Two
//! earlier models were tested against the bytes and refuted: a `CEntityDef`
//! pointer array (`atArray<CEntityDef*>`, 0%), and a position/quaternion
//! signature guess (46,735 candidates, of which only 142 lay inside the real
//! extents). Resource type 6 (`BvhDrawableStore`) carries only bounds/BVH, not
//! transforms. See `docs/world-format.md` for the format and the evidence.
//!
//! The gamefiles reader (kept out of the committed tree) writes a neutral CSV —
//! `cx,cy,cz,sx,sy,sz`, centre and size in metres, no asset names — of either
//! entity placements (a small uniform box per entity) or type-6 tile AABBs,
//! which this module loads into renderable boxes and indexes for streaming so
//! MapMaster Studio can show a reconstructed world region. A box here is a
//! placement, not yet the entity's original mesh: resolving each entity's
//! archetype to its drawable geometry and textures is tracked separately
//! (`docs/world-format.md`, the CMapData -> CMapTypes archetype link).

use crate::scene::{BoxId, BoxItem, BoxState};
use egui::Color32;

/// One placed world tile: a world-space axis-aligned box (metres, x east, y
/// north, z up — the editor's convention).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldTile {
    /// Centre of the tile's world AABB.
    pub center: [f32; 3],
    /// Full extent `[sx, sy, sz]` of the AABB (never negative).
    pub size: [f32; 3],
}

impl WorldTile {
    /// Render this tile as an unselected box. Degenerate extents are floored to
    /// a visible minimum so a flat tile still draws.
    pub fn into_box(self, id: BoxId) -> BoxItem {
        let floor = |v: f32| if v.is_finite() && v > 0.05 { v } else { 0.05 };
        BoxItem {
            id,
            center: self.center,
            size: [floor(self.size[0]), floor(self.size[1]), floor(self.size[2])],
            heading: 0.0,
            color: tile_color(self.size),
            label: String::new(),
            selected: false,
            state: BoxState::Normal,
        }
    }
}

/// Colour a tile by footprint so large LOD/terrain tiles read apart from small
/// detail tiles: teal for detail, cooler blue-grey for large spans.
fn tile_color(size: [f32; 3]) -> Color32 {
    let footprint = size[0].max(0.0) + size[1].max(0.0);
    if footprint > 400.0 {
        Color32::from_rgb(96, 120, 150)
    } else {
        Color32::from_rgb(110, 170, 165)
    }
}

/// Parse the reader's world-tiles CSV: a `cx,cy,cz,sx,sy,sz` header followed by
/// one tile per line. Blank lines, a leading header line, and malformed lines
/// are skipped; sizes are clamped non-negative. Order is preserved.
pub fn parse_world_tiles(csv: &str) -> Vec<WorldTile> {
    let mut out = Vec::new();
    for line in csv.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split(',');
        let mut v = [0f32; 6];
        let mut ok = true;
        for slot in v.iter_mut() {
            match it.next().map(|s| s.trim().parse::<f32>()) {
                Some(Ok(f)) if f.is_finite() => *slot = f,
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        // Reject a row with extra columns, and the `cx,..` header (non-numeric).
        if !ok || it.next().is_some() {
            continue;
        }
        out.push(WorldTile {
            center: [v[0], v[1], v[2]],
            size: [v[3].max(0.0), v[4].max(0.0), v[5].max(0.0)],
        });
    }
    out
}

/// Overall world AABB `(min, max)` covered by the tiles, or `None` if empty.
pub fn bounds(tiles: &[WorldTile]) -> Option<([f32; 3], [f32; 3])> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for t in tiles {
        for k in 0..3 {
            let half = t.size[k] * 0.5;
            min[k] = min[k].min(t.center[k] - half);
            max[k] = max[k].max(t.center[k] + half);
        }
    }
    (min[0] <= max[0]).then_some((min, max))
}

/// Load tiles straight into boxes with sequential ids starting at `first_id`.
pub fn tiles_to_boxes(tiles: &[WorldTile], first_id: BoxId) -> Vec<BoxItem> {
    tiles
        .iter()
        .enumerate()
        .map(|(i, t)| t.into_box(first_id + i as BoxId))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "cx,cy,cz,sx,sy,sz\n\
        -6351.780,-914.040,0.500,34.300,37.600,0.900\n\
        372.300,1228.400,1.500,2695.500,2458.400,3.000\n\
        \n\
        -456.500,-0.200,0.500,915.000,2.300,1.000\n";

    #[test]
    fn parses_tiles_and_skips_header_and_blanks() {
        let t = parse_world_tiles(SAMPLE);
        assert_eq!(t.len(), 3, "header and blank line dropped");
        assert_eq!(t[0].center, [-6351.78, -914.04, 0.5]);
        assert_eq!(t[0].size, [34.3, 37.6, 0.9]);
        assert_eq!(t[1].size, [2695.5, 2458.4, 3.0]);
    }

    #[test]
    fn rejects_malformed_and_extra_columns() {
        assert!(parse_world_tiles("1,2,3\n").is_empty(), "too few columns");
        assert!(parse_world_tiles("1,2,3,4,5,6,7\n").is_empty(), "too many columns");
        assert!(parse_world_tiles("a,b,c,d,e,f\n").is_empty(), "non-numeric");
        assert!(parse_world_tiles("1,2,3,nan,5,6\n").is_empty(), "nan rejected");
    }

    #[test]
    fn negative_sizes_are_clamped() {
        let t = parse_world_tiles("0,0,0,-5,10,-1\n");
        assert_eq!(t[0].size, [0.0, 10.0, 0.0]);
    }

    #[test]
    fn bounds_span_the_tiles() {
        let t = parse_world_tiles(SAMPLE);
        let (min, max) = bounds(&t).unwrap();
        // Tile 1 (centre -6351.78, half 17.15) sets the min X.
        assert!((min[0] - (-6351.78 - 17.15)).abs() < 0.1, "min x {}", min[0]);
        // Tile 2 (centre 372.3, half 1347.75) sets the max X.
        assert!((max[0] - (372.3 + 1347.75)).abs() < 0.1, "max x {}", max[0]);
    }

    #[test]
    fn into_box_floors_flat_extents_and_sets_identity() {
        let b = WorldTile { center: [1.0, 2.0, 3.0], size: [10.0, 20.0, 0.0] }.into_box(7);
        assert_eq!(b.id, 7);
        assert_eq!(b.center, [1.0, 2.0, 3.0]);
        assert_eq!(b.size[2], 0.05, "flat height floored to a visible minimum");
        assert_eq!(b.heading, 0.0);
        assert!(!b.selected);
    }

    #[test]
    fn tiles_to_boxes_numbers_sequentially() {
        let t = parse_world_tiles(SAMPLE);
        let boxes = tiles_to_boxes(&t, 100);
        assert_eq!(boxes.len(), 3);
        assert_eq!(boxes[0].id, 100);
        assert_eq!(boxes[2].id, 102);
    }
}

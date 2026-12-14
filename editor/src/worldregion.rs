//! Loads an authentic world region (the game's placed BVH-drawable tiles) into
//! a 3D scene for MapMaster Studio.
//!
//! The archive reader extracts each placed tile's world-space bounding box and
//! writes a neutral CSV — `cx,cy,cz,sx,sy,sz`, centre and size in metres, no
//! asset names — which `vodka_view3d::world` parses into [`WorldTile`]s. This
//! module turns a slice of that world (every tile near a focus point) into a
//! `view3d::Scene`, with scene space `scene = world - focus`, matching the
//! editor's metres-from-origin convention. See `docs/world-format.md`.

use std::collections::HashMap;
use std::path::Path;
use vodka_view3d::world::{self, WorldTile};
use vodka_view3d::{BoxItem, Scene};

/// A world region ready to inspect: the loaded tiles and the world point the
/// scene is centred on.
#[derive(Clone, Debug, Default)]
pub struct WorldRegion {
    /// Every tile read from the CSV, in world metres.
    pub tiles: Vec<WorldTile>,
    /// The world point mapped to scene origin.
    pub focus: [f32; 3],
}

impl WorldRegion {
    /// Load every tile from a reader CSV file. The focus defaults to the
    /// centre of the tiles' overall bounds (so the whole region sits around
    /// the scene origin); call [`WorldRegion::focus_on`] to move it.
    pub fn load(path: &Path) -> std::io::Result<WorldRegion> {
        let csv = std::fs::read_to_string(path)?;
        Ok(WorldRegion::from_csv(&csv))
    }

    /// Build a region from CSV text already in memory.
    pub fn from_csv(csv: &str) -> WorldRegion {
        let tiles = world::parse_world_tiles(csv);
        let focus = world::bounds(&tiles)
            .map(|(min, max)| {
                [
                    (min[0] + max[0]) * 0.5,
                    (min[1] + max[1]) * 0.5,
                    (min[2] + max[2]) * 0.5,
                ]
            })
            .unwrap_or([0.0; 3]);
        WorldRegion { tiles, focus }
    }

    /// Centre the scene on a world point (e.g. a place the player is standing).
    pub fn focus_on(&mut self, world_point: [f32; 3]) {
        self.focus = world_point;
    }

    /// The tiles within `radius` metres of the focus, by horizontal distance
    /// (the streaming slice a camera at the focus would show).
    pub fn near(&self, radius: f32) -> Vec<&WorldTile> {
        let r2 = radius * radius;
        self.tiles
            .iter()
            .filter(|t| {
                let dx = t.center[0] - self.focus[0];
                let dy = t.center[1] - self.focus[1];
                dx * dx + dy * dy <= r2
            })
            .collect()
    }

    /// A scene of the tiles within `radius` of the focus, in scene space
    /// (`scene = world - focus`). Boxes are numbered from `0`.
    pub fn scene(&self, radius: f32) -> Scene {
        let mut scene = Scene::default();
        scene.boxes = self
            .near(radius)
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let shifted = WorldTile {
                    center: [
                        t.center[0] - self.focus[0],
                        t.center[1] - self.focus[1],
                        t.center[2] - self.focus[2],
                    ],
                    size: t.size,
                };
                shifted.into_box(i as u64)
            })
            .collect::<Vec<BoxItem>>();
        scene
    }

    /// How many tiles were loaded.
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Build a uniform spatial grid over the tiles for O(view) nearby queries
    /// instead of scanning all ~40k tiles per frame. `cell` is the cell size in
    /// metres (clamped to a sane minimum). The basis for streaming and spatial
    /// indexing (WORLD-03).
    pub fn grid(&self, cell: f32) -> TileGrid {
        let cell = if cell.is_finite() && cell >= 8.0 { cell } else { 128.0 };
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, t) in self.tiles.iter().enumerate() {
            cells.entry(TileGrid::key(cell, t.center[0], t.center[1])).or_default().push(i as u32);
        }
        TileGrid { cell, cells }
    }

    /// A level-of-detail scene built through the grid: every tile within `full`
    /// metres of the focus at full detail, plus tiles out to `coarse` metres
    /// only if their footprint is at least `min_coarse_footprint` m (big
    /// landmarks and terrain stay visible far out), nothing beyond `coarse`.
    /// Cost scales with the view, not the whole world. Scene space is
    /// `scene = world - focus`.
    pub fn scene_lod(&self, grid: &TileGrid, full: f32, coarse: f32, min_coarse_footprint: f32) -> Scene {
        let mut scene = Scene::default();
        let mut id = 0u64;
        for i in grid.near(&self.tiles, self.focus, coarse) {
            let t = &self.tiles[i];
            let dx = t.center[0] - self.focus[0];
            let dy = t.center[1] - self.focus[1];
            let far = dx * dx + dy * dy > full * full;
            if far && (t.size[0] + t.size[1]) < min_coarse_footprint {
                continue;
            }
            let shifted = WorldTile {
                center: [dx, dy, t.center[2] - self.focus[2]],
                size: t.size,
            };
            scene.boxes.push(shifted.into_box(id));
            id += 1;
        }
        scene
    }
}

/// A uniform grid bucketing tile indices by their centre, for nearby queries
/// whose cost scales with the query radius rather than the tile count.
#[derive(Clone, Debug)]
pub struct TileGrid {
    cell: f32,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

impl TileGrid {
    fn key(cell: f32, x: f32, y: f32) -> (i32, i32) {
        ((x / cell).floor() as i32, (y / cell).floor() as i32)
    }

    /// How many non-empty cells the grid holds.
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Tile indices whose centre is within `radius` metres of `focus` (x, y),
    /// visiting only the cells the radius can reach. Order is not significant.
    pub fn near(&self, tiles: &[WorldTile], focus: [f32; 3], radius: f32) -> Vec<usize> {
        let r2 = radius * radius;
        let reach = (radius / self.cell).ceil() as i32 + 1;
        let (cx, cy) = Self::key(self.cell, focus[0], focus[1]);
        let mut out = Vec::new();
        for gx in (cx - reach)..=(cx + reach) {
            for gy in (cy - reach)..=(cy + reach) {
                let Some(idxs) = self.cells.get(&(gx, gy)) else { continue };
                for &i in idxs {
                    let t = &tiles[i as usize];
                    let dx = t.center[0] - focus[0];
                    let dy = t.center[1] - focus[1];
                    if dx * dx + dy * dy <= r2 {
                        out.push(i as usize);
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "cx,cy,cz,sx,sy,sz\n\
        0,0,0,10,10,5\n\
        100,0,0,10,10,5\n\
        1000,0,0,10,10,5\n";

    #[test]
    fn loads_and_centres_on_bounds() {
        let r = WorldRegion::from_csv(CSV);
        assert_eq!(r.len(), 3);
        // Bounds span x -5..1005, centre x = 500.
        assert!((r.focus[0] - 500.0).abs() < 0.01, "focus x {}", r.focus[0]);
    }

    #[test]
    fn near_selects_by_horizontal_radius() {
        let mut r = WorldRegion::from_csv(CSV);
        r.focus_on([0.0, 0.0, 0.0]);
        // Radius 150 keeps the tiles at x=0 and x=100, drops x=1000.
        assert_eq!(r.near(150.0).len(), 2);
        assert_eq!(r.near(2000.0).len(), 3);
    }

    #[test]
    fn scene_shifts_tiles_into_scene_space() {
        let mut r = WorldRegion::from_csv(CSV);
        r.focus_on([100.0, 0.0, 0.0]);
        let s = r.scene(150.0);
        // The focus tile (world x=100) lands at scene x=0; the x=0 tile at -100.
        let xs: Vec<f32> = s.boxes.iter().map(|b| b.center[0]).collect();
        assert!(xs.iter().any(|x| x.abs() < 0.01), "a tile at scene origin: {xs:?}");
        assert!(xs.iter().any(|x| (*x + 100.0).abs() < 0.01), "a tile at -100: {xs:?}");
        assert_eq!(s.boxes.len(), 2, "x=1000 tile is outside the radius");
    }

    #[test]
    fn empty_csv_is_safe() {
        let r = WorldRegion::from_csv("cx,cy,cz,sx,sy,sz\n");
        assert!(r.is_empty());
        assert_eq!(r.focus, [0.0; 3]);
        assert!(r.scene(100.0).boxes.is_empty());
        // The grid and LOD paths must be safe on an empty region too.
        let g = r.grid(128.0);
        assert_eq!(g.cell_count(), 0);
        assert!(r.scene_lod(&g, 50.0, 500.0, 100.0).boxes.is_empty());
    }

    // A denser field for the grid/LOD tests: a cluster near the origin and a
    // far-away pair, one big and one small.
    const FIELD: &str = "cx,cy,cz,sx,sy,sz\n\
        0,0,0,10,10,5\n\
        40,10,0,10,10,5\n\
        -30,25,0,10,10,5\n\
        3000,0,0,900,900,50\n\
        3000,200,0,8,8,5\n";

    #[test]
    fn grid_near_matches_brute_force() {
        let mut r = WorldRegion::from_csv(FIELD);
        r.focus_on([0.0, 0.0, 0.0]);
        let g = r.grid(64.0);
        assert!(g.cell_count() >= 2, "tiles span several cells");
        for radius in [20.0f32, 60.0, 200.0, 4000.0] {
            let mut a = g.near(&r.tiles, r.focus, radius);
            let mut b = r.near(radius).iter()
                .map(|t| r.tiles.iter().position(|x| x == *t).unwrap())
                .collect::<Vec<_>>();
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a, b, "grid.near must equal brute-force near at r={radius}");
        }
    }

    #[test]
    fn scene_lod_keeps_near_all_and_far_big_only() {
        let mut r = WorldRegion::from_csv(FIELD);
        r.focus_on([0.0, 0.0, 0.0]);
        let g = r.grid(64.0);
        // full=100 keeps the 3 near tiles; coarse=4000 reaches the far pair but
        // min footprint 200 keeps only the big far tile (900+900), drops the
        // small far tile (8+8).
        let s = r.scene_lod(&g, 100.0, 4000.0, 200.0);
        assert_eq!(s.boxes.len(), 4, "3 near + 1 far-big, far-small dropped");
    }
}

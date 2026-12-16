//! Builds the 3D view's scene for one place, and the arithmetic between the
//! file's offsets and the view's box centres. No GL here.
//!
//! Scene space (see `view3d/README.md`): metres relative to the place,
//! `scene = world - place.position + [0, 0, 1]`, so the ground under the
//! place is at z = 0. A prop's offset z of -1.0 stands on the ground: its
//! bottom is at `offset.z + 1` (= `Prop::height_above_ground`).

use crate::library::Library;
use crate::live::Live;
use crate::model::{Premises, GROUND_BELOW_POSITION};
use crate::preview::{PropReport, PropState};
use crate::propmodels::{PropModels, Shape};
use eframe::egui;
use std::collections::HashMap;
use vodka_view3d::{BoxItem, BoxState, Ground, Marker, Ray, Scene};

/// The box of a model the library does not know: `[width, depth, height]`.
/// The footprint is the plan's default.
pub const UNKNOWN_SIZE: [f32; 3] = [0.6, 0.6, 0.8];

/// The id of the see-through box shown while a library model is dragged
/// over the view; never a prop index.
pub const GHOST_ID: u64 = u64::MAX;

/// How high above the player's position (the middle of a standing
/// character) the eye is for "Look from the player".
pub const EYE_ABOVE_POSITION: f64 = 0.65;

/// How far away a drop on the ground may be.
pub const MAX_DROP_DISTANCE: f32 = 500.0;

const KNOWN: egui::Color32 = egui::Color32::from_rgb(140, 170, 205);
const NOT_TRIED: egui::Color32 = egui::Color32::from_rgb(214, 170, 96);

/// An approximate height for a library category, metres.
pub fn height_for_category(cat: &str) -> f32 {
    match cat {
        "bed" => 0.6,
        "kitchen" => 0.9,
        "seating" => 0.85,
        "furniture" => 0.8,
        "lighting" => 1.5,
        "workshop" => 1.0,
        "outdoor" => 1.0,
        _ => 0.8,
    }
}

/// The size of a model and where it stands from its origin: measured on the
/// game's own model when that is known, else the library's footprint with a
/// height from its category, or [`UNKNOWN_SIZE`].
pub fn prop_shape(lib: &Library, models: &PropModels, model: &str) -> Shape {
    models.shape(model).unwrap_or_else(|| {
        Shape::standing(match lib.find(model) {
            Some(p) => [p.size[0] as f32, p.size[1] as f32, p.high.map_or(height_for_category(&p.category), |h| h as f32)],
            None => UNKNOWN_SIZE,
        })
    })
}

/// The point of the scene a prop offset stands for: the origin of its model.
pub fn prop_origin(offset: [f64; 3]) -> [f32; 3] {
    [offset[0] as f32, offset[1] as f32, (offset[2] + GROUND_BELOW_POSITION) as f32]
}

/// The box centre in the scene for a prop offset; `shift` is [`Shape::shift`].
pub fn prop_center(offset: [f64; 3], shift: [f32; 3]) -> [f32; 3] {
    let o = prop_origin(offset);
    [0, 1, 2].map(|k| o[k] + shift[k])
}

/// The prop offset for a box centre in the scene (the inverse of [`prop_center`]).
pub fn offset_from_center(center: [f32; 3], shift: [f32; 3]) -> [f64; 3] {
    let o = [0, 1, 2].map(|k| (center[k] - shift[k]) as f64);
    [o[0], o[1], o[2] - GROUND_BELOW_POSITION]
}

/// The offset after a drag moved the box to `center`. An axis the drag did
/// not move keeps its old value exactly; a moved one is rounded to 1 cm.
pub fn drag_to_offset(old: [f64; 3], shift: [f32; 3], center: [f32; 3]) -> [f64; 3] {
    let was = prop_center(old, shift);
    let exact = offset_from_center(center, shift);
    let mut out = old;
    for k in 0..3 {
        if (center[k] - was[k]).abs() > 1e-4 {
            out[k] = crate::geom::snap(exact[k], 0.01);
        }
    }
    out
}

/// A world point (a position: the middle of a standing character) as the
/// point on the ground below it, in the scene.
pub fn feet_in_scene(place: [f64; 3], world: [f64; 3]) -> [f32; 3] {
    [(world[0] - place[0]) as f32, (world[1] - place[1]) as f32, (world[2] - place[2]) as f32]
}

/// The camera position for "Look from the player".
pub fn player_eye(place: [f64; 3], player: [f64; 3]) -> [f32; 3] {
    [(player[0] - place[0]) as f32, (player[1] - place[1]) as f32, (player[2] - place[2] + GROUND_BELOW_POSITION + EYE_ABOVE_POSITION) as f32]
}

/// How far the view sees, metres (the far clip plane).
pub const VIEW_DISTANCE: f32 = 20000.0;
/// Solids fade into the horizon between these distances.
pub const FOG: (f32, f32) = (2500.0, 16000.0);
/// How far away the ground may be picked with the mouse.
pub const MAX_PICK_DISTANCE: f32 = 20000.0;
/// How high "Top view" looks down from, above the ground.
pub const TOP_VIEW_HEIGHT: f32 = 700.0;

/// The flying speed multiplier for a camera `height` metres above the
/// ground: 1 up to 15 m, then growing with the height (20 at 300 m), at most 60.
pub fn speed_scale(height: f32) -> f32 {
    if height.is_finite() {
        (height / 15.0).clamp(1.0, 60.0)
    } else {
        1.0
    }
}

/// The camera's height above the ground (or above the place's ground where
/// the ground under it is not known).
pub fn height_above_ground(camera: [f32; 3], ground: Option<&Ground>) -> f32 {
    let g = ground.and_then(|g| g.height(camera[0], camera[1])).unwrap_or(0.0);
    camera[2] - g
}

/// Where a ray from the camera meets the ground, in the scene: the map's
/// ground when it is known along the ray, else the flat ground under the
/// place (scene z = 0) within [`MAX_DROP_DISTANCE`]. `None` above the horizon.
pub fn ground_hit(ray: &Ray, ground: Option<&Ground>) -> Option<[f32; 3]> {
    if let Some(g) = ground {
        if let Some(p) = vodka_view3d::pick::ray_ground(ray, &*g.0, MAX_PICK_DISTANCE) {
            return Some(p.to_array());
        }
    }
    let p = vodka_view3d::pick::ray_plane_z(ray, 0.0, MAX_DROP_DISTANCE)?;
    Some([p.x, p.y, 0.0])
}

/// The offset of a prop dropped on the ground at the scene point `hit`:
/// x and y rounded to 1 cm, z so that it stands on that ground. In the
/// files' terms z = ground - place z, so -1.0 is the ground at the place.
pub fn drop_offset(hit: [f32; 3]) -> [f64; 3] {
    let r = |v: f64| crate::geom::snap(v, 0.01);
    [r(hit[0] as f64), r(hit[1] as f64), r(hit[2] as f64 - GROUND_BELOW_POSITION)]
}

/// A scene point as a world point.
pub fn scene_to_world(place: [f64; 3], p: [f32; 3]) -> [f64; 3] {
    [place[0] + p[0] as f64, place[1] + p[1] as f64, place[2] + p[2] as f64 - GROUND_BELOW_POSITION]
}

/// The place's new position for "Move place here" on a ground point (world):
/// 1 m above the ground, as the files keep positions, rounded to 1 cm.
pub fn place_on_ground(ground: [f64; 3]) -> [f64; 3] {
    let r = |v: f64| (v * 100.0).round() / 100.0;
    [r(ground[0]), r(ground[1]), r(ground[2] + GROUND_BELOW_POSITION)]
}

/// The camera position that keeps the same world view after the place moved
/// from `old` to `new` (scene coordinates are relative to the place).
pub fn camera_after_move(camera: [f32; 3], old: [f64; 3], new: [f64; 3]) -> [f32; 3] {
    [(camera[0] as f64 + old[0] - new[0]) as f32, (camera[1] as f64 + old[1] - new[1]) as f32, (camera[2] as f64 + old[2] - new[2]) as f32]
}

/// "Top view": straight above `target` (a scene point on the ground),
/// [`TOP_VIEW_HEIGHT`] up, or higher if the camera already is.
pub fn top_view_position(target: [f32; 3], camera_z: f32) -> [f32; 3] {
    [target[0], target[1], (target[2] + TOP_VIEW_HEIGHT).max(camera_z)]
}

/// A position in the world as a scene point: the inverse of [`scene_to_world`].
pub fn world_to_scene(place: [f64; 3], world: [f64; 3]) -> [f32; 3] {
    [(world[0] - place[0]) as f32, (world[1] - place[1]) as f32, (world[2] - place[2] + GROUND_BELOW_POSITION) as f32]
}

/// Reads "x y" or "x y z" as a person types or pastes it: the numbers may be
/// divided by spaces, commas or semicolons and may carry "x:", "y=" and the
/// like in front, as in the game's own position texts. `None` for anything
/// that is not two or three finite numbers within the game's world.
pub fn parse_coordinates(text: &str) -> Option<([f64; 2], Option<f64>)> {
    let mut numbers = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '[' | ']')) {
        // "x:" or "y=" in front of a number, or alone before it.
        let word = match word.rfind([':', '=']) {
            Some(at) if word[..at].chars().all(|c| c.is_ascii_alphabetic()) => &word[at + 1..],
            Some(_) => return None,
            None => word,
        };
        if word.is_empty() {
            continue;
        }
        let n: f64 = word.parse().ok()?;
        if !n.is_finite() || n.abs() > 100_000.0 {
            return None;
        }
        numbers.push(n);
    }
    match numbers.as_slice() {
        [x, y] => Some(([*x, *y], None)),
        [x, y, z] => Some(([*x, *y], Some(*z))),
        _ => None,
    }
}

/// Where the camera goes when a point on the ground is picked from the top
/// view: 30 m south of it and 20 m up, looking north and down at it.
pub fn arrive_at(point: [f32; 3]) -> ([f32; 3], f32, f32) {
    ([point[0], point[1] - 30.0, point[2] + 20.0], 0.0, -33.7)
}

/// Adds a library model being dragged over the view, its origin at the scene
/// point `at`: the model itself in an outline, or a see-through box.
pub fn add_ghost(scene: &mut Scene, lib: &Library, models: &PropModels, model: &str, at: [f32; 3]) {
    let shape = prop_shape(lib, models, model);
    let mut b = BoxItem::standing(GHOST_ID, [0.0; 2], 0.0, shape.size, 0.0);
    b.center = [0, 1, 2].map(|k| at[k] + shape.shift(0.0)[k]);
    b.state = BoxState::Loading;
    if let Some(m) = models.get(model) {
        b.hollow = true;
        scene.meshes.extend(m.placed(at, 0.0));
    }
    scene.boxes.push(b);
}

/// What to draw for the selected place.
pub struct SceneInput<'a> {
    pub place: &'a Premises,
    pub lib: &'a Library,
    pub models: &'a PropModels,
    pub selected_props: &'a [usize],
    /// Keys of props that are not drawn.
    pub hidden: &'a std::collections::HashSet<u64>,
    pub selected_door: Option<usize>,
    /// The live preview's report per prop key (empty when not current).
    pub marks: &'a HashMap<u64, PropReport>,
    /// The player from a fresh live.json.
    pub player: Option<&'a Live>,
}

/// The scene: one box per prop (id = the prop's index), only an outline where
/// the game's own model is there to be drawn; markers for the place's position,
/// the doors and the player.
pub fn build_scene(input: &SceneInput) -> Scene {
    let place = input.place;
    let mut scene = Scene::default();
    for (i, pr) in place.props.iter().enumerate().filter(|(_, p)| !input.hidden.contains(&p.key)) {
        let shape = prop_shape(input.lib, input.models, &pr.model);
        let heading = pr.heading as f32;
        let mut b = BoxItem::standing(i as u64, [0.0, 0.0], 0.0, shape.size, heading);
        b.center = prop_center(pr.offset, shape.shift(heading));
        if let Some(m) = input.models.get(&pr.model) {
            b.hollow = true;
            scene.meshes.extend(m.placed(prop_origin(pr.offset), heading));
        }
        b.label = if pr.label.is_empty() { pr.model.clone() } else { pr.label.clone() };
        b.selected = input.selected_props.contains(&i);
        // Many names over each other say nothing.
        if b.selected && input.selected_props.len() > 8 && input.selected_props[0] != i {
            b.label.clear();
        }
        b.color = match input.lib.find(&pr.model) {
            Some(l) if l.tried => KNOWN,
            _ => NOT_TRIED,
        };
        b.state = match input.marks.get(&pr.key).map(|r| &r.state) {
            Some(PropState::Loading) => BoxState::Loading,
            Some(PropState::Failed) => BoxState::Failed,
            _ => BoxState::Normal,
        };
        scene.boxes.push(b);
    }
    scene.markers.push(Marker::origin());
    for (i, d) in place.doors.iter().enumerate() {
        // A door's offset is a position like the place's: its feet are 1 m lower.
        let feet = [d.offset[0] as f32, d.offset[1] as f32, d.offset[2] as f32];
        let mut m = Marker::door(feet, &d.label);
        if input.selected_door == Some(i) {
            m.color = egui::Color32::WHITE;
        }
        scene.markers.push(m);
    }
    if let Some(pl) = input.player {
        scene.markers.push(Marker::player(feet_in_scene(place.position, pl.position), pl.heading as f32));
    }
    scene
}

/// The scene "Go to place" frames: without the player (who may be far away),
/// the drag ghost and the map around the place.
pub fn framing_scene(scene: &Scene) -> Scene {
    let mut s = scene.clone();
    s.boxes.retain(|b| b.id != GHOST_ID);
    // Where an entrance leads may be kilometres away.
    use vodka_view3d::MarkerKind::{Player, Spot};
    s.markers.retain(|m| !matches!(m.kind, Player | Spot));
    s.meshes.clear();
    s
}

/// How the world's meshes are looked at in the 3D view. Only for looking:
/// nothing of it is saved with a place or exported.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub xray: bool,
    /// What is left of the surfaces in X-ray, 0 to 1.
    pub opacity: f32,
    pub wires: vodka_view3d::Wires,
    pub hide_walls: bool,
    pub hide_floors: bool,
    pub hide_ceilings: bool,
    pub walkable: bool,
    /// Show one storey only: from `floor` to `floor + storey_height`.
    pub one_storey: bool,
    pub floor: f32,
    pub storey_height: f32,
    /// The game's collision, over what one sees or instead of it.
    pub collision: crate::collision::Show,
    pub stops: crate::collision::Stops,
    /// Collision of the map only, without what stands on it.
    pub map_only: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            xray: false,
            opacity: 0.25,
            wires: vodka_view3d::Wires::Off,
            hide_walls: false,
            hide_floors: false,
            hide_ceilings: false,
            walkable: false,
            one_storey: false,
            floor: 0.0,
            storey_height: 3.0,
            collision: Default::default(),
            stops: Default::default(),
            map_only: false,
        }
    }
}

impl Look {
    pub fn view(&self, slope_deg: f32) -> vodka_view3d::MeshView {
        const FAR: f32 = 1e6;
        vodka_view3d::MeshView {
            opacity: if self.xray { self.opacity } else { 1.0 },
            wires: self.wires,
            hide_walls: self.hide_walls,
            hide_floors: self.hide_floors,
            hide_ceilings: self.hide_ceilings,
            only_box: self.one_storey.then(|| {
                // A little below the floor, so that the floor itself shows.
                ([-FAR, -FAR, self.floor - 0.1], [FAR, FAR, self.floor + self.storey_height.max(0.5) - 0.1])
            }),
            walkable: self.walkable.then_some(slope_deg),
        }
    }

    pub fn is_plain(&self) -> bool {
        self.view(45.0) == vodka_view3d::MeshView::default() && self.collision == crate::collision::Show::Off
    }
}

pub struct Inspection {
    pub labels: bool,
    pub solo: bool,
    pub cut: bool,
    pub axis: usize,
    pub offset: f32,
    pub flip: bool,
}

impl Default for Inspection {
    fn default() -> Self {
        Self { labels: true, solo: false, cut: false, axis: 2, offset: 2.0, flip: false }
    }
}

impl Inspection {
    pub fn apply(&self, scene: &mut Scene) {
        scene.mesh_clip = self.cut.then(|| {
            let sign = if self.flip { -1.0 } else { 1.0 };
            let mut plane = [0.0, 0.0, 0.0, -sign * self.offset];
            plane[self.axis] = sign;
            plane
        });
        if self.solo && scene.boxes.iter().any(|b| b.selected) {
            scene.boxes.retain(|b| b.selected);
            scene.meshes.clear();
            scene.hide_grid = false;
        }
        if !self.labels {
            for b in &mut scene.boxes {
                b.label.clear();
            }
        }
    }
}

/// Geometry-inspection state: runs the `view3d::inspect` analyses over the live
/// scene meshes at a probe point. Distinct from [`Inspection`] (the visual
/// cut/solo/label controls) — this produces *measured* results and a space
/// classification for the editor's inspection readout.
#[derive(Clone)]
pub struct GeomInspect {
    /// Whether the inspection section is expanded.
    pub show: bool,
    /// The probe point, scene metres.
    pub probe: [f32; 3],
    /// External metadata says this is a known existing interior (geometry alone
    /// cannot establish it). Off keeps an enclosed space at "empty enclosed".
    pub confirmed: bool,
    /// Half-extent of the clearance box tested for obstructions, metres.
    pub clearance: f32,
    /// Occupancy voxel size, metres.
    pub cell: f32,
    /// Walkable slope limit, degrees.
    pub slope_deg: f32,
    /// Half-extent of the neighbourhood analysed around the probe, metres. Keeps
    /// occupancy and the merged mesh bounded over a large streamed world; should
    /// comfortably exceed the room being inspected.
    pub region_radius: f32,
    /// The most recent analysis, shown in the readout.
    pub result: Option<vodka_view3d::SceneAnalysis>,
    /// Set by the UI to request a run once the scene meshes are built.
    pub run: bool,
    /// Draw a marker at the probe point.
    pub marker: bool,
    /// Draw the cut through the walls at the probe's height.
    pub section: bool,
    /// Draw which cells at the probe's height have something in them.
    pub occupied: bool,
    /// What the two above look like for `result`.
    pub section_lines: Vec<vodka_view3d::Line>,
    pub occupied_lines: Vec<vodka_view3d::Line>,
    /// The place the result is for: its coordinates are relative to it.
    pub place: [f64; 3],
}

impl Default for GeomInspect {
    fn default() -> Self {
        Self {
            show: false,
            probe: [0.0, 0.0, 1.5],
            confirmed: false,
            clearance: 0.5,
            cell: 2.0,
            slope_deg: 35.0,
            region_radius: 40.0,
            result: None,
            run: false,
            marker: true,
            section: true,
            occupied: false,
            section_lines: Vec::new(),
            occupied_lines: Vec::new(),
            place: [0.0; 3],
        }
    }
}

impl GeomInspect {
    /// Run all analyses over the merged scene meshes at the probe point.
    pub fn analyze(&mut self, meshes: &[vodka_view3d::MeshInstance]) {
        let params = vodka_view3d::ClassifyParams { coverage_margin: 2.0, clearance: self.clearance.max(0.0), confirmed_interior: self.confirmed };
        self.result = Some(vodka_view3d::analyze_instances(meshes, self.probe, params, self.cell.max(0.25), self.slope_deg, self.region_radius.max(0.0)));
        let z = self.probe[2];
        let r = self.region_radius.max(1.0);
        let near = vodka_view3d::merge_instances_near(meshes, self.probe, r);
        let line = |from, to, color| vodka_view3d::Line { from, to, color, on_top: true };
        let cut = egui::Color32::from_rgb(255, 120, 90);
        self.section_lines = vodka_view3d::cross_section_z(&near, z).into_iter().map(|[a, b]| line([a[0], a[1], z], [b[0], b[1], z], cut)).collect();
        // One layer of cells, crossed out where something is in them.
        let full = egui::Color32::from_rgb(240, 200, 90);
        let cell = self.cell.max(0.25);
        let (lo, hi) = ([self.probe[0] - r, self.probe[1] - r, z - cell * 0.5], [self.probe[0] + r, self.probe[1] + r, z]);
        let grid = vodka_view3d::occupancy_in(&near, cell, lo, hi);
        let h = grid.cell * 0.45;
        self.occupied_lines = grid
            .occupied_centers()
            .take(20_000)
            .flat_map(|[x, y, _]| [line([x - h, y - h, z], [x + h, y + h, z], full), line([x - h, y + h, z], [x + h, y - h, z], full)])
            .collect();
    }

    /// The lines to draw, when there is a result for this place.
    pub fn lines(&self) -> impl Iterator<Item = vodka_view3d::Line> + '_ {
        let shown = self.result.is_some();
        let section = self.section_lines.iter().filter(move |_| shown && self.section);
        section.chain(self.occupied_lines.iter().filter(move |_| shown && self.occupied)).copied()
    }
}

/// A label and colour for a classified space, for the inspection readout. The
/// five states are kept visually distinct; "missing geometry" is never shown as
/// an empty room.
pub fn space_label(class: vodka_view3d::SpaceClass) -> (&'static str, eframe::egui::Color32) {
    use eframe::egui::Color32;
    use vodka_view3d::SpaceClass::*;
    match class {
        ConfirmedInterior => ("Confirmed interior", Color32::from_rgb(110, 200, 100)),
        EmptyEnclosed => ("Empty enclosed space", Color32::from_rgb(120, 180, 230)),
        Obstructed => ("Obstructed space", Color32::from_rgb(226, 140, 70)),
        MissingGeometry => ("Missing geometry — no data (not empty)", Color32::from_rgb(190, 120, 215)),
        Unknown => ("Unknown / open space", Color32::from_rgb(170, 170, 170)),
    }
}

/// A marker at the probe point, reusing the origin glyph in a distinct colour.
pub fn probe_marker(p: [f32; 3]) -> Marker {
    let mut m = Marker::origin();
    m.position = p;
    m.label = "probe".to_owned();
    m.color = eframe::egui::Color32::from_rgb(240, 210, 80);
    m
}

/// Adds the map tiles to the scene; with any shown, the flat grid at the
/// place's ground height is hidden (the ground itself is there).
pub fn add_map(scene: &mut Scene, tiles: Vec<vodka_view3d::MeshInstance>) {
    scene.hide_grid = !tiles.is_empty();
    scene.meshes.extend(tiles);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Door, Prop};

    #[test]
    fn coordinates_as_people_write_them() {
        assert_eq!(parse_coordinates("-461 1223.5"), Some(([-461.0, 1223.5], None)));
        assert_eq!(parse_coordinates("  -461, 1223.5 , 3.1 "), Some(([-461.0, 1223.5], Some(3.1))));
        assert_eq!(parse_coordinates("x: -461; y: 1223.5; z: 3.1"), Some(([-461.0, 1223.5], Some(3.1))));
        assert_eq!(parse_coordinates("[10, 20, 30]"), Some(([10.0, 20.0], Some(30.0))));
        assert_eq!(parse_coordinates("x=1 y=2"), Some(([1.0, 2.0], None)));
        for bad in ["", "12", "1 2 3 4", "a b", "1 two", "nan 1", "1e9 0", "inf 0 0", "1,,x"] {
            assert_eq!(parse_coordinates(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn world_and_scene_points_are_inverse() {
        let place = [-461.0, 1223.5, 3.1];
        let world = [-400.25, 1300.0, 12.5];
        let back = scene_to_world(place, world_to_scene(place, world));
        for k in 0..3 {
            assert!((back[k] - world[k]).abs() < 1e-3, "{back:?}");
        }
        // The place's own position is one metre above the scene's ground.
        assert_eq!(world_to_scene(place, place), [0.0, 0.0, GROUND_BELOW_POSITION as f32]);
    }
    use vodka_view3d::{MarkerKind, Vec3};

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn looking_changes_the_view_only() {
        let mut l = Look::default();
        assert!(l.is_plain());
        l.xray = true;
        l.one_storey = true;
        l.floor = 3.0;
        l.walkable = true;
        let v = l.view(35.0);
        assert_eq!((v.opacity, v.walkable), (0.25, Some(35.0)));
        let (lo, hi) = v.only_box.unwrap();
        assert!(lo[2] < 3.0 && hi[2] > 5.5 && hi[2] < 6.0 && lo[0] < -1e5);
        assert!(!l.is_plain());
    }

    #[test]
    fn geometry_inspection_draws_the_cut_and_the_occupied_cells() {
        let house = vodka_view3d::synthetic::House::default().instances();
        let mut g = GeomInspect { probe: [0.0, 3.0, 1.2], region_radius: 10.0, cell: 0.5, ..Default::default() };
        assert_eq!(g.lines().count(), 0);
        g.analyze(&house);
        assert!(!g.section_lines.is_empty() && !g.occupied_lines.is_empty());
        assert!(g.lines().all(|l| l.from[2] == 1.2 && l.on_top));
        let with_cut = g.lines().count();
        g.occupied = true;
        assert!(g.lines().count() > with_cut);
        g.section = false;
        g.occupied = false;
        assert_eq!(g.lines().count(), 0);
    }

    #[test]
    fn inspection_retains_pick_ids_and_flips_the_plane() {
        let mut scene = Scene::default();
        for id in [3, 5] {
            let mut b = BoxItem::standing(id, [0.0; 2], 0.0, [1.0; 3], 0.0);
            b.selected = id == 5;
            b.label = "test".into();
            scene.boxes.push(b);
        }
        let mut i = Inspection { solo: true, labels: false, cut: true, ..Default::default() };
        i.apply(&mut scene);
        assert_eq!(scene.mesh_clip, Some([0.0, 0.0, 1.0, -2.0]));
        assert_eq!(scene.boxes.len(), 1);
        assert_eq!(scene.boxes[0].id, 5);
        assert!(scene.boxes[0].label.is_empty());
        i.flip = true;
        i.axis = 0;
        i.apply(&mut scene);
        assert_eq!(scene.mesh_clip, Some([-1.0, 0.0, 0.0, 2.0]));
    }

    fn place() -> Premises {
        let mut p = Premises { position: [100.0, 200.0, 30.0], ..Default::default() };
        p.props.push(Prop::new("prop_am_sofa_01a_3s", "Sofa", [1.0, 2.0, -1.0]));
        let mut q = Prop::new("prop_unknown_thing", "", [-3.0, 0.5, -0.5]);
        q.heading = 90.0;
        p.props.push(q);
        p.doors.push(Door::new("Front", [0.0, -4.0, 0.0]));
        p
    }

    #[test]
    fn scene_has_a_box_per_prop_with_library_size_and_state() {
        let (lib, _) = Library::load(None);
        let p = place();
        let mut marks = HashMap::new();
        marks.insert(p.props[1].key, PropReport { key: p.props[1].key.to_string(), state: PropState::Failed, error: "x".into() });
        let s = build_scene(&SceneInput {
            place: &p,
            lib: &lib,
            models: &Default::default(),
            selected_props: &[1],
            hidden: &Default::default(),
            selected_door: None,
            marks: &marks,
            player: None,
        });
        assert_eq!(s.boxes.len(), 2);
        let sofa = &s.boxes[0];
        let lsize = lib.find("prop_am_sofa_01a_3s").unwrap().size;
        assert_eq!(sofa.id, 0);
        assert_eq!([sofa.size[0], sofa.size[1]], [lsize[0] as f32, lsize[1] as f32]);
        // Offset z -1.0: standing on the ground, bottom at scene z 0.
        assert!((sofa.center[2] - sofa.size[2] * 0.5).abs() < 1e-6);
        assert_eq!([sofa.center[0], sofa.center[1]], [1.0, 2.0]);
        assert_eq!(sofa.label, "Sofa");
        assert!(!sofa.selected);
        assert_eq!(sofa.state, BoxState::Normal);
        let other = &s.boxes[1];
        assert_eq!(other.size, UNKNOWN_SIZE);
        assert_eq!(other.label, "prop_unknown_thing", "no label: the model name");
        assert_eq!(other.heading, 90.0);
        assert!(other.selected);
        assert_eq!(other.state, BoxState::Failed);
        // Half a metre above the ground.
        assert!((other.center[2] - (0.5 + UNKNOWN_SIZE[2] * 0.5)).abs() < 1e-6);
        // Loading too.
        marks.get_mut(&p.props[1].key).unwrap().state = PropState::Loading;
        let s = build_scene(&SceneInput {
            place: &p,
            lib: &lib,
            models: &Default::default(),
            selected_props: &[],
            hidden: &Default::default(),
            selected_door: None,
            marks: &marks,
            player: None,
        });
        assert_eq!(s.boxes[1].state, BoxState::Loading);
        assert!(s.boxes.iter().all(|b| !b.selected));
    }

    #[test]
    fn markers_for_origin_doors_and_a_fresh_player() {
        let (lib, _) = Library::load(None);
        let p = place();
        let marks = HashMap::new();
        let s = build_scene(&SceneInput {
            place: &p,
            lib: &lib,
            models: &Default::default(),
            selected_props: &[],
            hidden: &Default::default(),
            selected_door: Some(0),
            marks: &marks,
            player: None,
        });
        assert_eq!(s.markers.len(), 2);
        assert_eq!(s.markers[0].kind, MarkerKind::Origin);
        assert_eq!(s.markers[0].position, [0.0, 0.0, 0.0]);
        assert_eq!(s.markers[1].kind, MarkerKind::Door);
        assert_eq!(s.markers[1].position, [0.0, -4.0, 0.0]);
        assert_eq!(s.markers[1].label, "Front");
        let pl = Live { time: String::new(), in_world: true, position: [103.0, 196.0, 31.5], heading: 45.0 };
        let s = build_scene(&SceneInput {
            place: &p,
            lib: &lib,
            models: &Default::default(),
            selected_props: &[],
            hidden: &Default::default(),
            selected_door: None,
            marks: &marks,
            player: Some(&pl),
        });
        let m = s.markers.iter().find(|m| m.kind == MarkerKind::Player).unwrap();
        // Relative to the place; the player's feet 1.5 m above the place's ground.
        assert_eq!(m.position, [3.0, -4.0, 1.5]);
        assert_eq!(m.heading, 45.0);
        // Framing leaves the player out.
        assert!(framing_scene(&s).markers.iter().all(|m| m.kind != MarkerKind::Player));
        // And the map: the place is framed, not kilometres of ground.
        let mut with_map = s.clone();
        assert!(!with_map.hide_grid);
        add_map(&mut with_map, vec![]);
        assert!(!with_map.hide_grid, "no tiles: the grid stays");
        let t = crate::terrain::Tile::from_fn((0, 0), 3, |_, _| 29.0);
        let mesh = std::sync::Arc::new(crate::terrain::tile_mesh(&t));
        add_map(&mut with_map, vec![crate::terrain::instance((0, 0), 0.0, 0.0, 1, mesh, p.position)]);
        assert!(with_map.hide_grid && with_map.meshes.len() == 1);
        assert!(framing_scene(&with_map).meshes.is_empty());
        // The eye: 1 m to the position, 0.65 m above it.
        let e = player_eye(p.position, pl.position);
        assert!((e[2] - (1.5 + 1.0 + 0.65)).abs() < 1e-5);
        assert_eq!([e[0], e[1]], [3.0, -4.0]);
    }

    #[test]
    fn offset_and_centre_both_ways() {
        let h = Shape::standing([1.0, 1.0, 0.8]).shift(0.0);
        // On the ground.
        assert_eq!(prop_center([1.5, -2.0, -1.0], h), [1.5, -2.0, 0.4]);
        let o = offset_from_center([1.5, -2.0, 0.4], h);
        assert!(close(o[0], 1.5) && close(o[1], -2.0) && close(o[2], -1.0));
        // 0.25 m above the ground.
        let c = prop_center([0.0, 0.0, -0.75], h);
        assert!((c[2] - 0.65).abs() < 1e-6);
        let o = offset_from_center(c, h);
        assert!(close(o[2], -0.75));
    }

    #[test]
    fn drags_move_only_the_axes_that_moved() {
        // Off its origin, as many of the game's models are.
        let h = Shape { size: [2.0, 1.0, 0.9], middle: [0.1, -0.35, 0.45] }.shift(30.0);
        // An odd height that is not on the 1 cm grid stays exactly as it was
        // when the drag is horizontal.
        let old = [1.0, 2.0, -0.8765];
        let c = prop_center(old, h);
        let moved = drag_to_offset(old, h, [c[0] + 1.234, c[1] - 0.5, c[2]]);
        assert_eq!(moved[2], old[2]);
        assert!(close(moved[0], 2.23) && close(moved[1], 1.5));
        // Shift drag: only the height, rounded to 1 cm; x and y untouched.
        let up = drag_to_offset(old, h, [c[0], c[1], c[2] + 0.5]);
        assert_eq!([up[0], up[1]], [old[0], old[1]]);
        assert!(close(up[2], -0.38));
        // Dragging back to where it started changes nothing.
        assert_eq!(drag_to_offset(old, h, c), old);
    }

    #[test]
    fn drops_land_where_the_ray_meets_the_ground() {
        // Without map ground: the flat ground under the place.
        let ray = Ray { origin: Vec3::new(0.0, -10.0, 10.0), dir: Vec3::new(0.0, 1.0, -1.0).normalized() };
        let g = ground_hit(&ray, None).unwrap();
        assert!(g[0].abs() < 1e-4 && g[1].abs() < 1e-4 && g[2] == 0.0);
        let sky = Ray { origin: Vec3::new(0.0, 0.0, 2.0), dir: Vec3::new(0.0, 1.0, 0.2).normalized() };
        assert!(ground_hit(&sky, None).is_none());
        let (lib, _) = Library::load(None);
        let ghost = |at| {
            let mut s = Scene::default();
            add_ghost(&mut s, &lib, &Default::default(), "nothing_known", at);
            s.boxes.remove(0)
        };
        let b = ghost([2.0, 3.0, 0.0]);
        assert_eq!(b.id, GHOST_ID);
        assert_eq!(b.center, [2.0, 3.0, UNKNOWN_SIZE[2] * 0.5]);
        // With map ground: a place at z 3.1 (ground 2.1); the ground 6 m east
        // is a roof 7.4 m higher, at world z 9.5. In the scene that is 7.4.
        let ground = Ground::new(|x, _| Some(if x >= 6.0 { 7.4 } else { 0.0 }));
        let down = Ray { origin: Vec3::new(8.0, 0.0, 30.0), dir: Vec3::new(0.0, 0.0, -1.0) };
        let hit = ground_hit(&down, Some(&ground)).unwrap();
        assert!((hit[2] - 7.4).abs() < 1e-5);
        let o = drop_offset(hit);
        // offset z = ground - place z = 9.5 - 3.1 = 6.4
        assert!(close(o[2], 6.4) && close(o[0], 8.0) && close(o[1], 0.0), "{o:?}");
        let place = [-461.0, 1223.5, 3.1];
        let world = scene_to_world(place, hit);
        assert!(close(world[2], 9.5) && close(world[0], -453.0));
        assert!(close(o[2], world[2] - place[2]), "the files' convention");
        // On the ground at the place: -1.0.
        assert_eq!(drop_offset([0.004, -0.004, 0.0]), [0.0, 0.0, -1.0]);
        let b = ghost(hit);
        assert!((b.center[2] - (7.4 + UNKNOWN_SIZE[2] * 0.5)).abs() < 1e-5);
        // Over a hole in the map the flat ground is used.
        let holes = Ground::new(|_, _| None);
        assert!(ground_hit(&ray, Some(&holes)).is_some());
    }

    #[test]
    fn moving_the_place_onto_a_ground_point() {
        // The ground picked at world (-300.123, 1500.456, 12.346): the
        // position is 1 m above it, rounded to 1 cm.
        assert_eq!(place_on_ground([-300.123, 1500.456, 12.346]), [-300.12, 1500.46, 13.35]);
        // A scene hit, through the world, and back: the place moved there
        // has the hit's ground at its own scene z 0.
        let old = [-461.0, 1223.5, 3.1];
        let hit = [250.0f32, -40.0, 5.5];
        let w = scene_to_world(old, hit);
        let new = place_on_ground(w);
        assert!(close(new[0], -211.0) && close(new[1], 1183.5) && close(new[2], 8.6), "{new:?}");
        let again = feet_in_scene(new, [w[0], w[1], w[2] + 1.0]);
        assert!(again.iter().all(|v| v.abs() < 1e-4), "{again:?}");
        // The camera keeps looking at the same world point.
        let cam = camera_after_move([250.0, -70.0, 25.5], old, new);
        assert!((cam[0] - 0.0).abs() < 1e-3 && (cam[1] + 30.0).abs() < 1e-3 && (cam[2] - 20.0).abs() < 1e-3, "{cam:?}");
    }

    #[test]
    fn speed_and_top_view() {
        assert_eq!(speed_scale(2.0), 1.0);
        assert_eq!(speed_scale(300.0), 20.0);
        assert_eq!(speed_scale(1e6), 60.0);
        assert_eq!(speed_scale(f32::NAN), 1.0);
        assert_eq!(speed_scale(-5.0), 1.0);
        // The wheel's top speed times the height factor: several hundred m/s and more.
        const { assert!(vodka_view3d::camera::MAX_SPEED >= 500.0) };
        let g = Ground::new(|_, _| Some(10.0));
        assert_eq!(height_above_ground([0.0, 0.0, 40.0], Some(&g)), 30.0);
        assert_eq!(height_above_ground([0.0, 0.0, 40.0], None), 40.0);
        assert_eq!(top_view_position([5.0, 6.0, 10.0], 50.0), [5.0, 6.0, 10.0 + TOP_VIEW_HEIGHT]);
        assert_eq!(top_view_position([5.0, 6.0, 10.0], 5000.0)[2], 5000.0);
        let (pos, heading, pitch) = arrive_at([100.0, 200.0, 3.0]);
        assert_eq!((pos, heading), ([100.0, 170.0, 23.0], 0.0));
        // Looking from there, the point is in the middle of the view.
        let cam = vodka_view3d::Camera { position: pos.into(), heading, pitch, ..Default::default() };
        let to = (Vec3::new(100.0, 200.0, 3.0) - cam.position).normalized();
        assert!(to.dot(cam.forward()) > 0.9999);
    }

    /// A clearly SYNTHETIC closed box, scene metres, for exercising the
    /// geometry-inspection wiring. Not authentic game data.
    fn box_instance(min: [f32; 3], max: [f32; 3]) -> vodka_view3d::MeshInstance {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let p = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
        let idx = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
        vodka_view3d::MeshInstance {
            id: 1,
            version: 0,
            data: std::sync::Arc::new(vodka_view3d::MeshData::flat_from_triangles(&p, &idx)),
            offset: [0.0, 0.0, 0.0],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: eframe::egui::Color32::WHITE,
            texture: None,
            material: Default::default(),
        }
    }

    #[test]
    fn geom_inspect_classifies_and_labels_an_enclosed_room() {
        let room = box_instance([0.0, 0.0, 0.0], [4.0, 3.0, 2.5]);
        let mut g = GeomInspect::default();
        g.probe = [2.0, 1.5, 1.2];
        g.analyze(std::slice::from_ref(&room));
        let r = g.result.expect("analysis ran");
        assert_eq!(r.class, vodka_view3d::SpaceClass::EmptyEnclosed);
        assert!((r.enclosed_volume - 30.0).abs() < 1e-2, "4*3*2.5 = 30 m^3");
        assert!(r.headroom.is_some());
        let (label, _) = space_label(r.class);
        assert_eq!(label, "Empty enclosed space");
        // The "known interior" flag promotes the same enclosed space.
        g.confirmed = true;
        g.analyze(std::slice::from_ref(&room));
        assert_eq!(g.result.unwrap().class, vodka_view3d::SpaceClass::ConfirmedInterior);
    }

    #[test]
    fn geom_inspect_calls_missing_data_missing_not_empty() {
        let room = box_instance([0.0, 0.0, 0.0], [4.0, 3.0, 2.5]);
        let mut g = GeomInspect::default();
        // A probe far outside any geometry: must read as missing, never empty.
        g.probe = [500.0, 500.0, 500.0];
        g.analyze(std::slice::from_ref(&room));
        assert_eq!(g.result.unwrap().class, vodka_view3d::SpaceClass::MissingGeometry);
        // An empty scene is also missing data, not an empty interior.
        g.analyze(&[]);
        assert_eq!(g.result.unwrap().class, vodka_view3d::SpaceClass::MissingGeometry);
    }

    #[test]
    fn probe_marker_sits_at_the_probe_point() {
        let m = probe_marker([1.0, 2.0, 3.0]);
        assert_eq!(m.position, [1.0, 2.0, 3.0]);
        assert_eq!(m.label, "probe");
    }
}

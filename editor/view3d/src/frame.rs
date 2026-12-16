//! Turns a [`Scene`] into a plain list of draws for the GL callback. Pure
//! data, so it is tested without GL.

use crate::camera::Camera;
use crate::math::{Mat4, Vec3};
use crate::mesh::{self, rgba, with_alpha, LineVertex};
use crate::scene::{BoxId, BoxState, MeshData, MeshId, Scene, Wires};
use crate::style::{Lamp, Shadows, Style, MAX_LAMPS};
use std::ops::Range;
use std::sync::Arc;

/// Half size of the grid in metres; it follows the camera in 10 m steps.
pub const GRID_HALF: i32 = 200;
pub const GRID_MAJOR: i32 = 10;
/// Distances (start, end) over which grid lines fade out.
pub const MINOR_FADE: (f32, f32) = (10.0, 45.0);
pub const MAJOR_FADE: (f32, f32) = (40.0, 190.0);

#[derive(Clone, Debug)]
pub struct BoxDraw {
    pub model: Mat4,
    /// Turns normals: the rotation part only.
    pub normal_mat: Mat4,
    pub color: [f32; 4],
    /// Squared distance from the camera (for sorting see-through boxes).
    pub dist2: f32,
}

#[derive(Clone, Debug)]
pub struct MeshDraw {
    pub id: MeshId,
    pub version: u64,
    pub data: Arc<MeshData>,
    pub model: Mat4,
    pub normal_mat: Mat4,
    pub color: [f32; 4],
    pub surface: crate::scene::Surface,
    /// Optional diffuse texture, carried through from the instance.
    pub texture: Option<Arc<crate::scene::TextureData>>,
    pub material: crate::scene::Material,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineDepth {
    /// Hidden behind solids.
    Tested,
    /// Drawn over everything.
    Overlay,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineDraw {
    pub range: Range<usize>,
    pub depth: LineDepth,
    pub fade: Option<(f32, f32)>,
}

/// Everything the GL callback needs for one frame.
#[derive(Clone, Debug)]
pub struct FrameData {
    pub mesh_clip: [f32; 4],
    /// x, y and radius of the hole in meshes that stand in for others; radius 0: none.
    pub stand_in_hole: [f32; 3],
    /// Lowest and highest corner of what is shown of the meshes.
    pub mesh_box: [[f32; 3]; 2],
    /// 1 for what is left out: walls, what faces up, what faces down.
    pub mesh_hide: [f32; 3],
    /// Surfaces whose normal's z is above this are coloured as walkable; above 1: none.
    pub walkable_cos: f32,
    pub wires: Wires,
    pub view_proj: Mat4,
    pub camera_pos: Vec3,
    /// View direction, and right / up scaled to the edges of the view.
    pub sky_basis: [Vec3; 3],
    pub sky: [f32; 3],
    pub horizon: [f32; 3],
    pub ground: [f32; 3],
    pub light_dir: Vec3,
    pub ambient: f32,
    pub light_color: [f32; 3],
    /// Those that shine.
    pub lamps: Vec<Lamp>,
    pub shadows: Shadows,
    /// What makes metres from the camera of a depth: two numbers of its lens.
    pub depth_scale: [f32; 2],
    /// Fog start and end distance; `[0, 0]`: none. Solids fade to `horizon`.
    pub fog: [f32; 2],
    pub opaque: Vec<BoxDraw>,
    /// Back to front.
    pub translucent: Vec<BoxDraw>,
    pub meshes: Vec<MeshDraw>,
    /// Of the whole view; 1: as they are.
    pub mesh_opacity: f32,
    pub lines: Vec<LineVertex>,
    pub line_draws: Vec<LineDraw>,
    /// Where to put the grid (x, y), or `None` when hidden.
    pub grid_offset: Option<[f32; 2]>,
    pub grid_color: egui::Color32,
}

fn rgb(c: egui::Color32) -> [f32; 3] {
    let a = rgba(c);
    [a[0], a[1], a[2]]
}

fn lamps(all: &[Lamp], camera: Vec3) -> Vec<Lamp> {
    let mut near: Vec<(f32, &Lamp)> = all.iter().filter(|l| l.reach > 0.0).map(|l| ((l.at - camera).length(), l)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MAX_LAMPS);
    // By place and not by distance: what was drawn for them can stay while the camera moves.
    let place = |l: &Lamp| l.at.to_array();
    near.sort_by(|a, b| place(a.1).partial_cmp(&place(b.1)).unwrap_or(std::cmp::Ordering::Equal));
    near.iter().map(|(_, l)| **l).collect()
}

/// Builds the draws. `drag` overrides the centre of the box being dragged so
/// it follows the mouse without waiting for the host.
pub fn build(scene: &Scene, camera: &Camera, aspect: f32, style: &Style, hovered: Option<BoxId>, drag: Option<(BoxId, Vec3)>) -> FrameData {
    let tan_y = (camera.fov_y.to_radians() * 0.5).tan();
    let mut f = FrameData {
        mesh_clip: scene.mesh_clip.unwrap_or([0.0; 4]),
        stand_in_hole: scene.stand_in_hole.unwrap_or([0.0; 3]),
        mesh_box: scene.mesh_view.only_box.map_or([[-1e9; 3], [1e9; 3]], |(lo, hi)| [lo, hi]),
        mesh_hide: [scene.mesh_view.hide_walls, scene.mesh_view.hide_floors, scene.mesh_view.hide_ceilings].map(|h| h as u8 as f32),
        walkable_cos: scene.mesh_view.walkable.map_or(2.0, |deg| deg.clamp(0.0, 89.0).to_radians().cos()),
        wires: scene.mesh_view.wires,
        view_proj: camera.view_proj(aspect),
        camera_pos: camera.position,
        sky_basis: [camera.forward(), camera.right() * (tan_y * aspect), camera.up() * tan_y],
        sky: rgb(style.sky),
        horizon: rgb(style.horizon),
        ground: rgb(style.ground),
        light_dir: style.light.from.normalized(),
        ambient: style.light.shade.clamp(0.0, 1.0),
        light_color: style.light.color,
        lamps: lamps(&style.lamps, camera.position),
        shadows: style.shadows,
        depth_scale: {
            let lens = camera.projection_matrix(aspect);
            [lens.at(2, 2), lens.at(2, 3)]
        },
        fog: match style.fog {
            Some((a, b)) if a.is_finite() && b.is_finite() && b > a.max(0.0) => [a.max(0.0), b],
            _ => [0.0, 0.0],
        },
        opaque: Vec::new(),
        translucent: Vec::new(),
        meshes: Vec::new(),
        mesh_opacity: scene.mesh_view.opacity.clamp(0.02, 1.0),
        lines: Vec::new(),
        line_draws: Vec::new(),
        grid_offset: None,
        grid_color: style.grid,
    };

    if !scene.hide_grid {
        let step = GRID_MAJOR as f32;
        f.grid_offset = Some([(camera.position.x / step).round() * step, (camera.position.y / step).round() * step]);
        // The two axes through the place's origin, a little above the grid.
        let ext = GRID_HALF as f32 + camera.position.x.abs().max(camera.position.y.abs());
        let start = f.lines.len();
        let lift = 0.01;
        let x_col = [0.85, 0.35, 0.32, 0.9];
        let y_col = [0.40, 0.80, 0.40, 0.9];
        f.lines.push(LineVertex::new(Vec3::new(-ext, 0.0, lift), x_col));
        f.lines.push(LineVertex::new(Vec3::new(ext, 0.0, lift), x_col));
        f.lines.push(LineVertex::new(Vec3::new(0.0, -ext, lift), y_col));
        f.lines.push(LineVertex::new(Vec3::new(0.0, ext, lift), y_col));
        f.line_draws.push(LineDraw { range: start..f.lines.len(), depth: LineDepth::Tested, fade: Some(MAJOR_FADE) });
    }

    for m in &scene.meshes {
        f.meshes.push(MeshDraw {
            id: m.id,
            version: m.version,
            data: m.data.clone(),
            model: m.model(),
            normal_mat: m.normal_model(),
            // A mesh's own alpha counts only where it is mixed; the view makes the
            // others see-through.
            color: {
                let c = rgba(m.color);
                let own = if m.surface.blends() { c[3] } else { 1.0 };
                [c[0], c[1], c[2], own * scene.mesh_view.opacity.clamp(0.02, 1.0)]
            },
            surface: m.surface,
            texture: m.texture.clone(),
            material: m.material.clone(),
        });
    }

    let selected_c = rgba(style.selected);
    let hovered_c = rgba(style.hovered);
    let failed_c = [0.86, 0.24, 0.20, 1.0];
    let loading_c = [0.95, 0.70, 0.25, 1.0];
    let mut overlay = Vec::new();
    let tested_start = f.lines.len();
    for b in &scene.boxes {
        let center = match drag {
            Some((id, c)) if id == b.id => c,
            _ => Vec3::from(b.center),
        };
        let size = Vec3::from(b.size).max(Vec3::new(0.01, 0.01, 0.01));
        let is_hovered = hovered == Some(b.id);
        let mut color = rgba(b.color);
        color[3] = 1.0;
        match b.state {
            BoxState::Normal => {}
            BoxState::Loading => color[3] = 0.45,
            BoxState::Failed => color = mesh::mix(color, failed_c, 0.55),
        }
        if b.selected {
            color = mesh::mix(color, with_alpha(selected_c, color[3]), 0.35);
        } else if is_hovered {
            color = mesh::mix(color, [1.0, 1.0, 1.0, color[3]], 0.22);
        }
        let draw = BoxDraw {
            model: Mat4::trs(center, b.heading, size),
            normal_mat: Mat4::rotation_z(b.heading),
            color,
            dist2: {
                let d = center - camera.position;
                d.dot(d)
            },
        };
        if b.hollow {
        } else if color[3] < 0.999 {
            f.translucent.push(draw);
        } else {
            f.opaque.push(draw);
        }

        // Outlines and marks.
        let edge = if b.selected {
            Some(selected_c)
        } else if is_hovered {
            Some(with_alpha(hovered_c, 0.8))
        } else {
            match b.state {
                BoxState::Normal => None,
                BoxState::Loading => Some(loading_c),
                BoxState::Failed => Some(failed_c),
            }
        };
        if let Some(e) = edge {
            mesh::box_edges(center, size, b.heading, e, &mut f.lines);
        }
        if b.selected {
            mesh::box_edges(center, size, b.heading, with_alpha(selected_c, 0.3), &mut overlay);
        }
        if b.state == BoxState::Failed {
            mesh::top_cross(center, size, b.heading, failed_c, &mut f.lines);
        }
        if b.hollow && edge.is_none() {
            continue;
        }
        let tick = mesh::mix(rgba(b.color), [0.0, 0.0, 0.0, 1.0], 0.55);
        mesh::front_tick(center, size, b.heading, [tick[0], tick[1], tick[2], 1.0], &mut f.lines);
    }
    for m in &scene.markers {
        mesh::marker_lines(m, &mut f.lines);
    }
    for l in &scene.lines {
        let c = rgba(l.color);
        let to = if l.on_top { &mut overlay } else { &mut f.lines };
        to.push(LineVertex::new(l.from.into(), c));
        to.push(LineVertex::new(l.to.into(), c));
    }
    if f.lines.len() > tested_start {
        f.line_draws.push(LineDraw { range: tested_start..f.lines.len(), depth: LineDepth::Tested, fade: None });
    }
    if !overlay.is_empty() {
        let start = f.lines.len();
        f.lines.extend(overlay);
        f.line_draws.push(LineDraw { range: start..f.lines.len(), depth: LineDepth::Overlay, fade: None });
    }

    f.translucent.sort_by(|a, b| b.dist2.total_cmp(&a.dist2));
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{BoxItem, Marker, MeshInstance};

    fn scene() -> Scene {
        let mut a = BoxItem::standing(1, [0.0, 0.0], 0.0, [1.0, 1.0, 1.0], 0.0);
        a.selected = true;
        let mut b = BoxItem::standing(2, [3.0, 0.0], 0.0, [1.0, 2.0, 1.0], 90.0);
        b.state = BoxState::Loading;
        let mut c = BoxItem::standing(3, [6.0, 0.0], 0.0, [1.0, 1.0, 1.0], 0.0);
        c.state = BoxState::Failed;
        let mut d = BoxItem::standing(4, [-6.0, 0.0], 0.0, [1.0, 1.0, 1.0], 0.0);
        d.state = BoxState::Loading;
        Scene {
            boxes: vec![a, b, c, d],
            mesh_clip: None,
            stand_in_hole: None,
            mesh_view: Default::default(),
            lines: Vec::new(),
            markers: vec![Marker::origin()],
            meshes: vec![MeshInstance {
                id: 10,
                version: 1,
                data: Arc::new(MeshData::default()),
                offset: [1.0, 2.0, 3.0],
                heading: 0.0,
                basis: None,
                surface: Default::default(),
                color: egui::Color32::GRAY,
                texture: None,
                material: Default::default(),
            }],
            hide_grid: false,
            ground: None,
        }
    }

    #[test]
    fn boxes_are_sorted_into_opaque_and_see_through() {
        let cam = Camera::default();
        let f = build(&scene(), &cam, 1.5, &Style::default(), None, None);
        assert_eq!(f.opaque.len(), 2);
        assert_eq!(f.translucent.len(), 2);
        assert!(f.translucent[0].dist2 >= f.translucent[1].dist2, "back to front");
        assert_eq!(f.meshes.len(), 1);
        assert!(f.grid_offset.is_some());
        // Every draw range is inside the line list and pairs up.
        for d in &f.line_draws {
            assert!(d.range.end <= f.lines.len());
            assert_eq!(d.range.len() % 2, 0);
        }
        // The selected box also has an overlay outline.
        assert!(f.line_draws.iter().any(|d| d.depth == LineDepth::Overlay && d.range.len() == 24));
    }

    #[test]
    fn the_mesh_view_and_host_lines_reach_the_frame() {
        use crate::scene::{Line, MeshView};
        let cam = Camera::default();
        let f = build(&scene(), &cam, 1.0, &Style::default(), None, None);
        assert_eq!((f.mesh_hide, f.meshes[0].color[3]), ([0.0; 3], 1.0));
        assert!(f.walkable_cos > 1.0, "nothing is coloured unless asked");
        let before: usize = f.lines.len();

        let mut s = scene();
        s.mesh_view = MeshView { opacity: 0.3, hide_walls: true, walkable: Some(60.0), only_box: Some(([0.0; 3], [1.0; 3])), ..Default::default() };
        s.lines = vec![
            Line { from: [0.0; 3], to: [1.0; 3], color: egui::Color32::RED, on_top: false },
            Line { from: [0.0; 3], to: [2.0; 3], color: egui::Color32::RED, on_top: true },
        ];
        let f = build(&s, &cam, 1.0, &Style::default(), None, None);
        assert_eq!(f.mesh_hide, [1.0, 0.0, 0.0]);
        assert!((f.meshes[0].color[3] - 0.3).abs() < 1e-6 && (f.walkable_cos - 0.5).abs() < 1e-5);
        assert_eq!(f.mesh_box, [[0.0; 3], [1.0; 3]]);
        assert_eq!(f.lines.len(), before + 4);
        for d in &f.line_draws {
            assert!(d.range.end <= f.lines.len() && d.range.len() % 2 == 0);
        }
        // The line on top is in the overlay, the other one is hidden behind solids.
        let on_top = f.line_draws.iter().find(|d| d.depth == LineDepth::Overlay).unwrap();
        assert!(f.lines[on_top.range.clone()].iter().any(|v| v.pos == [2.0; 3]));
    }

    #[test]
    fn drag_overrides_the_centre_and_hidden_grid() {
        let mut s = scene();
        s.hide_grid = true;
        let cam = Camera::default();
        let f = build(&s, &cam, 1.5, &Style::default(), Some(1), Some((1, Vec3::new(5.0, 5.0, 0.5))));
        assert!(f.grid_offset.is_none());
        let first = &f.opaque[0];
        assert_eq!(first.model.transform_point(Vec3::ZERO), Vec3::new(5.0, 5.0, 0.5));
    }

    #[test]
    fn a_hollow_box_is_only_its_outline_and_only_when_there_is_a_reason() {
        let cam = Camera::default();
        let mut s = Scene { hide_grid: true, ..Default::default() };
        s.boxes.push(crate::BoxItem { hollow: true, ..crate::BoxItem::standing(7, [0.0; 2], 0.0, [1.0; 3], 0.0) });
        let lines = |s: &Scene, hovered| {
            let f = build(s, &cam, 1.0, &Style::default(), hovered, None);
            assert!(f.opaque.is_empty() && f.translucent.is_empty());
            f.lines.len()
        };
        let none = lines(&s, None);
        assert!(lines(&s, Some(7)) >= none + 24, "the twelve edges");
        s.boxes[0].selected = true;
        assert!(lines(&s, None) >= none + 24);
        s.boxes[0].selected = false;
        s.boxes[0].state = BoxState::Failed;
        assert!(lines(&s, None) > none + 24, "the cross stays");
    }

    #[test]
    fn fog_comes_from_the_style() {
        let cam = Camera::default();
        let mut style = Style::default();
        assert_eq!(build(&Scene::default(), &cam, 1.0, &style, None, None).fog, [0.0, 0.0]);
        style.fog = Some((3000.0, 16000.0));
        let f = build(&Scene::default(), &cam, 1.0, &style, None, None);
        assert_eq!(f.fog, [3000.0, 16000.0]);
        assert_eq!(f.horizon, rgb(style.horizon), "it fades to the horizon colour");
        // Nonsense is no fog.
        for bad in [(5.0, 5.0), (10.0, 2.0), (0.0, f32::NAN)] {
            style.fog = Some(bad);
            assert_eq!(build(&Scene::default(), &cam, 1.0, &style, None, None).fog, [0.0, 0.0]);
        }
    }

    #[test]
    fn grid_follows_the_camera_in_major_steps() {
        let cam = Camera { position: Vec3::new(123.0, -47.0, 5.0), ..Camera::default() };
        let f = build(&Scene::default(), &cam, 1.0, &Style::default(), None, None);
        assert_eq!(f.grid_offset, Some([120.0, -50.0]));
    }
}

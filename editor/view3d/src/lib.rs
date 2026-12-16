//! A 3D viewport widget for VodkaEdit (egui 0.38, eframe with the glow backend).
//!
//! The host builds a [`Scene`] every frame (props as boxes, markers, optional
//! triangle meshes) in metres relative to the place's origin and calls
//! [`View3d::show`], which returns [`Events`] (hover, click, drag). The 3D
//! part is drawn by an `egui::PaintCallback` on the glow context; labels and
//! the compass are drawn by egui on top.
//!
//! Conventions, the same as the editor's 2D plan: x east, y north, z up;
//! headings are degrees counter-clockwise from north (0 = north, 90 = west);
//! a box's `size` is `[width, depth, height]` with the front (+y) facing the
//! heading.
//!
//! The host must ask eframe for a depth buffer (`NativeOptions::depth_buffer
//! = 24`) and call [`View3d::destroy`] from `App::on_exit`.

pub mod bvh;
pub mod cache;
pub mod camera;
pub mod doorway;
pub mod finddoors;
mod frame;
pub mod gizmo;
mod gl;
pub mod headless;
pub mod inspect;
pub mod math;
pub mod mesh;
pub mod pick;
pub mod scene;
mod shadow;
mod style;
pub mod synthetic;
mod view;
pub mod world;

pub use bvh::{Bvh, SurfaceHit};
pub use camera::{fly_from_keys, Camera, Fly, Keys, Ray};
pub use gizmo::{Gizmo, Grip, Handle};
pub use headless::render_offscreen;
pub use inspect::{
    analyze_instances, box_overlaps_geometry, classify_space, cross_section_z, enclosed_volume, headroom_above, merge_instances, merge_instances_near,
    occupancy, occupancy_in, point_in_mesh, triangles, vertical_hits, walkable_surface, ClassifyParams, OccupancyGrid, SceneAnalysis, SpaceClass,
    WalkableReport,
};
pub use math::Vec3;
pub use scene::{BoxId, BoxItem, BoxState, Ground, Line, Marker, MarkerKind, Material, MeshData, MeshId, MeshInstance, MeshView, Scene, Shine, Surface, Wires};
pub use style::{Body, Lamp, Light, Shadows, Style, MAX_LAMPS};
pub use view::{scene_bounds, Click, Drag, DragPhase, Events, View3d};
pub use world::{bounds as world_bounds, parse_world_tiles, tiles_to_boxes, WorldTile};

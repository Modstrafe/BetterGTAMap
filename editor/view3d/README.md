# vodka-view3d

A 3D viewport widget for MapMaster Studio. It shows the props of a place as boxes,
markers for the place's origin, the player and doors, a ground grid, and
(later) triangle meshes of the game map. It is an egui 0.38 widget that draws
through an `egui::PaintCallback` on eframe's glow backend.

Dependencies: `egui 0.38`, `egui_glow 0.38`, `glow 0.17` (the versions locked
by the main editor; `Cargo.lock` here matches `editor/Cargo.lock`). The
vector and matrix math is written here.

## API in short

```rust
let mut view = View3d::new();               // keep in the app state
let ev: Events = view.show(ui, &scene);     // every frame, fills the space
view.frame_scene(&scene);                   // or frame_box(center, size, heading)
view.look_from([x, y, eye_z], heading);     // "look from where the player stands"
view.project([x, y, z]) -> Option<Pos2>;    // scene point to screen
view.destroy(gl);                           // on exit
```

- `Scene { boxes: Vec<BoxItem>, markers: Vec<Marker>, meshes: Vec<MeshInstance>, hide_grid, ground: Option<Ground> }`;
  `Ground::new(|x, y| -> Option<f32>)` gives the ground's scene z under a
  scene point (`None`: not known). With it a dragged box follows the ground.
- `pick::ray_ground(&ray, &|x, y| .., max_dist)`: where a ray first goes
  below the ground (steps of 0.1 m near the camera growing to 16 m far away,
  then halving); the point returned lies on the ground.
- `BoxItem { id, center, size: [w, d, h], heading, color, label, selected, state: Normal | Loading | Failed }`
- `Marker::origin()`, `Marker::player(pos, heading)`, `Marker::door(pos, label)`; `position` is the point the marker stands on.
- `MeshInstance { id, version, data: Arc<MeshData>, offset, heading, color }`;
  `MeshData { positions, normals, indices, colors }` (`MeshData::flat_from_triangles`
  makes normals; `colors` is empty or one sRGB colour per vertex, multiplied
  with the instance's `color`). A mesh goes to the GPU once per `(id, version)` and is
  freed in the first frame no instance names its id.
- `Events { hovered: Option<BoxId>, clicked: Option<Click::Box(id) | Click::Empty>, drag: Option<Drag { id, center, phase: Started | Moved | Finished }> }`
- `view.camera` (`Camera`: position, heading, pitch, fov, near, far, speed) and
  `view.style` (`Style`: colours, labels, compass, mouse sensitivity, `fog`) are public fields.
- For a big map: `view.speed_scale` multiplies the flying speed (the host
  raises it with the height); `camera.fit_clip(height_above_ground, far)`
  sets the far plane and moves the near plane out by 1 cm per metre of height
  (0.05 to 20 m) so the 24-bit depth buffer still separates surfaces
  kilometres away; `style.fog = Some((start, end))` fades solids into the
  horizon colour between those distances (`None` by default).

Controls: hold the right mouse button to look around; W A S D move, E or
Space up, Q down (Ctrl down too while the right button is held), Shift four
times faster, mouse wheel changes the speed (0.25 to 1000 m/s, times
`speed_scale`). Keys work only while the view
has keyboard focus (it takes it when clicked) or the right button is held, so
text fields elsewhere keep their keys. Left click picks the nearest box under
the mouse; dragging a *selected* box moves it on the horizontal plane at its
height, or along `scene.ground` when the host gives one (the box's bottom on
the ground under its centre; where no ground is known along the ray, at the
level of its bottom); Shift+drag changes only its height.

## Host setup (eframe)

- `NativeOptions { depth_buffer: 24, .. }`. Without a depth buffer the boxes
  are drawn but do not hide each other properly.
- Keep one `View3d` per view and call `view.destroy(gl)` in
  `App::on_exit(&mut self, gl: Option<&glow::Context>)` when `gl` is `Some`.
- The crate re-uses eframe's glow context through `egui_glow::CallbackFn`;
  it only works with the glow renderer, not wgpu.

```rust
// in the editor's Cargo.toml: vodka-view3d = { path = "view3d" }
fn ui_3d(&mut self, ui: &mut egui::Ui, place: [f64; 3]) {
    let rel = |p: [f64; 3]| [(p[0] - place[0]) as f32, (p[1] - place[1]) as f32, (p[2] - place[2] + 1.0) as f32];
    let mut scene = vodka_view3d::Scene::default();
    for (i, pr) in self.doc.props.iter().enumerate() {
        let [w, d] = self.lib.size_of(&pr.model);           // footprint, metres
        let h = 1.0;                                          // until heights are known
        let o = rel([place[0] + pr.offset[0], place[1] + pr.offset[1], place[2] + pr.offset[2]]);
        let mut b = vodka_view3d::BoxItem::standing(i as u64, [o[0], o[1]], o[2], [w as f32, d as f32, h], pr.heading as f32);
        b.label = pr.label.clone();
        b.selected = self.sel == Sel::Prop(i);
        scene.boxes.push(b);
    }
    scene.markers.push(vodka_view3d::Marker::origin());
    let ev = self.view3d.show(ui, &scene);
    if let Some(vodka_view3d::Click::Box(id)) = ev.clicked { self.sel = Sel::Prop(id as usize); }
    if let Some(d) = ev.drag { /* Started: undo snapshot; then offset.x/y = d.center[0..2], offset.z = d.center[2] - h/2 - 1 */ }
}
```

## Conventions

- Scene units are metres relative to the place's origin, as small `f32`
  numbers: x east, y north, z up. The grid lies at z = 0.
- Headings are degrees counter-clockwise from north (0 = north, 90 = west),
  like the game and `editor/src/geom.rs`. A box's front (+y of its own
  frame, `depth` axis) faces its heading; `size[0]` is the width along its
  own x, as the plan's footprint `[w, d]`.
- `BoxItem::center` is the middle of the box, not its bottom
  (`BoxItem::standing` fills it in from a bottom height).
- For MapMaster Studio: a position's z is the middle of a standing character, 1 m
  above the ground (`model::GROUND_BELOW_POSITION`). Mapping
  `scene = world - place.position + [0, 0, 1]` puts the ground under the
  place at grid height 0; a prop's bottom is then `offset.z + 1`, the
  player's feet are `player.z - place.z`, and an eye for `look_from` is
  about 0.65 m above the player's position.

## Drawing

Flat-shaded boxes with one directional light plus ambient, lit from the
side that faces the camera (so mesh winding does not matter); selected boxes
are tinted and outlined (the hidden part of the outline shows faintly through
other things), the hovered box gets a light outline, loading boxes are
see-through with an amber outline, failed ones reddish with a cross on top. A
short tick on the top face shows each box's front. The background is a sky
gradient above the horizon and a ground colour below. The grid has 1 m lines
and stronger 10 m lines, follows the camera and fades with distance; the x
(red) and y (green) axes run through the origin. Labels and a compass are
painted by egui over the 3D picture.

Shaders get their `#version` line the way egui_glow chooses its own
(`egui_glow::ShaderVersion`: `#version 140` on desktop GL 3.x, `#version 300 es`
on GLES 3). GL state the callback changes and egui_glow does not reset
(depth mask and function, polygon offset, vertex array, array buffer,
program) is put back at the end; drawing and depth clearing stay inside the
callback's viewport and clip rectangle.

## State

It compiles (`cargo build --release`) and its math is unit-tested
(`cargo test --release`: vectors and matrices, view and projection,
`project` and the inverse ray, clip planes for a big map, ray against
oriented boxes and against a height function, dragging on planes and along
the ground, fog settings, box and grid mesh building, mesh cache
bookkeeping, shader headers). **Nothing has
been looked at on a screen yet**: no window was opened while writing it, so
the GL drawing, the shaders on a real driver, the controls and the look are
untested until the host shows it for the first time.

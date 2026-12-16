//! The widget: input, picking, the paint callback and the egui overlay.

use crate::cache::MeshCache;
use crate::camera::{aspect_of, fly_from_keys, Camera, Fly, Keys, Ray};
use crate::frame;
use crate::gizmo::{self, Gizmo, Grip, Handle, Held};
use crate::gl::{GpuMesh, Renderer};
use crate::math::Vec3;
use crate::mesh::box_corners;
use crate::pick::{pick, DragState};
use crate::scene::{BoxId, Scene};
use crate::style::Style;
use egui::{Align2, Color32, CornerRadius, FontId, Key, PointerButton, Pos2, Rect, Sense, Stroke, Vec2};
use std::sync::{Arc, Mutex, PoisonError};

/// What a left click hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Box(BoxId),
    /// Nothing under the mouse (the host may clear its selection).
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// The first frame; `center` is still the old centre (a good moment for an undo snapshot).
    Started,
    Moved,
    /// The mouse button was released; `center` is final.
    Finished,
}

/// A selected box being moved with the left mouse button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub id: BoxId,
    /// The box's new centre, scene metres.
    pub center: [f32; 3],
    pub phase: DragPhase,
}

/// What happened in the view this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Events {
    /// The box under the mouse.
    pub hovered: Option<BoxId>,
    pub clicked: Option<Click>,
    pub drag: Option<Drag>,
    /// A handle of [`View3d::gizmo`] being moved.
    pub grip: Option<Grip>,
}

/// GPU objects, shared with the paint callback.
#[derive(Default)]
struct Gpu {
    renderer: Option<Renderer>,
    meshes: MeshCache<Option<GpuMesh>>,
    /// Meshes the last frame had no time to put on the GPU.
    waiting: usize,
    error: Option<String>,
}

/// How long a frame may put new meshes on the GPU. A city street is a few
/// hundred megabytes: at once, the window would stand still.
const UPLOAD_BUDGET: std::time::Duration = std::time::Duration::from_millis(8);

/// The 3D view. Keep one per view in the app state, call [`View3d::show`]
/// every frame and [`View3d::destroy`] on exit.
pub struct View3d {
    pub camera: Camera,
    pub style: Style,
    /// Multiplies the flying speed (the host may raise it with the height
    /// above the ground); 1 by default.
    pub speed_scale: f32,
    /// What Alt + left drag goes around and what the middle button pans
    /// with, scene metres: the host sets it to the selection. `None`: a point
    /// 10 m ahead of the camera.
    pub pivot: Option<[f32; 3]>,
    /// Alt + left drag and the middle button move the camera (on by
    /// default; the host turns it off while a click means something else).
    pub navigation: bool,
    /// Handles on the selection; the host sets them every frame and moves the
    /// things as [`Events::grip`] says.
    pub gizmo: Option<Gizmo>,
    held: Option<Held>,
    /// Alt + left or the middle button is moving the camera now.
    navigating: bool,
    rect: Rect,
    hovered: Option<BoxId>,
    drag: Option<DragState>,
    gpu: Arc<Mutex<Gpu>>,
}

impl Default for View3d {
    fn default() -> Self {
        View3d::new()
    }
}

impl View3d {
    pub fn new() -> View3d {
        View3d {
            camera: Camera::default(),
            style: Style::default(),
            speed_scale: 1.0,
            pivot: None,
            navigation: true,
            gizmo: None,
            held: None,
            navigating: false,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)),
            hovered: None,
            drag: None,
            gpu: Arc::default(),
        }
    }

    /// Fills the available space with the view, handles input and draws `scene`.
    pub fn show(&mut self, ui: &mut egui::Ui, scene: &Scene) -> Events {
        let size = ui.available_size().max(Vec2::new(64.0, 64.0));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.rect = rect;
        let mut ev = Events::default();

        let (any_pressed, secondary_down, primary_released, shift, ctrl, dt, pointer_delta, press_origin, latest) = ui.input(|i| {
            (
                i.pointer.any_pressed(),
                i.pointer.secondary_down(),
                i.pointer.primary_released(),
                i.modifiers.shift,
                i.modifiers.ctrl || i.modifiers.command,
                i.stable_dt.clamp(0.0, 0.1),
                i.pointer.delta(),
                i.pointer.press_origin(),
                i.pointer.latest_pos(),
            )
        });
        // The view takes the keys when it is pressed, and also when the pointer
        // is over it while nothing else has them (after a toolbar button, W/S
        // must work without a click: in the top view a click goes somewhere).
        let nobody_focused = ui.memory(|m| m.focused().is_none());
        if response.hovered() && (any_pressed || nobody_focused) {
            response.request_focus();
        }
        let looking = secondary_down && response.is_pointer_button_down_on();
        let (alt, primary_down, middle_down) = ui.input(|i| (i.modifiers.alt, i.pointer.primary_down(), i.pointer.middle_down()));

        // Alt + left: around the pivot. Middle button: sideways. A drag that
        // began as one of the two stays one until the button is let go, so
        // letting go of Alt first does not start moving a box.
        let on_view = response.is_pointer_button_down_on();
        let orbiting = self.navigation && !looking && on_view && primary_down && (alt || self.navigating) && self.drag.is_none() && self.held.is_none();
        let panning = self.navigation && !looking && on_view && middle_down;
        self.navigating = orbiting || panning;
        if self.navigating {
            let pivot = self.pivot.map_or(self.camera.position + self.camera.forward() * 10.0, Vec3::from);
            if orbiting {
                self.camera.orbit(pivot, pointer_delta.x, pointer_delta.y, self.style.degrees_per_point);
            } else {
                let ahead = self.camera.depth_of(pivot);
                self.camera.pan(pointer_delta.x, pointer_delta.y, if ahead > 0.5 { ahead } else { 10.0 }, rect.height());
            }
        }
        let navigating = self.navigating;

        // Mouse look.
        if looking {
            self.camera.look(pointer_delta.x, pointer_delta.y, self.style.degrees_per_point);
        }

        // Keyboard flying, only when the view has focus or the right button is held.
        if looking || response.has_focus() {
            let k = |key: Key| ui.input(|i| i.key_down(key));
            let keys = Keys { w: k(Key::W), a: k(Key::A), s: k(Key::S), d: k(Key::D), e: k(Key::E), q: k(Key::Q), space: k(Key::Space), shift, ctrl, alt };
            let fly = fly_from_keys(keys, looking);
            if fly != (Fly { fast: shift, ..Fly::default() }) {
                self.camera.fly(fly, dt * self.speed_scale.max(0.0));
                ui.ctx().request_repaint();
            }
        }

        // Mouse wheel: flying speed.
        if response.hovered() {
            let notches: f32 = ui.input(|i| {
                i.events
                    .iter()
                    .map(|e| match e {
                        egui::Event::MouseWheel { unit, delta, .. } => match unit {
                            egui::MouseWheelUnit::Point => delta.y / 50.0,
                            egui::MouseWheelUnit::Line => delta.y,
                            egui::MouseWheelUnit::Page => delta.y * 3.0,
                        },
                        _ => 0.0,
                    })
                    .sum()
            });
            if notches != 0.0 {
                self.camera.change_speed(notches);
            }
            // Keep a surrounding scroll area from scrolling as well.
            ui.ctx().input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }

        // A handle under the mouse comes before the boxes behind it.
        let free = !looking && !navigating && !(alt && self.navigation);
        let on_handle = |at: Option<Pos2>| {
            let g = self.gizmo.as_ref().filter(|_| free)?;
            gizmo::hit(g, &self.camera, rect, at?)
        };
        let pressed_on = on_handle(press_origin).filter(|_| self.drag.is_none());
        let over = on_handle(response.hover_pos()).filter(|_| self.drag.is_none());
        let clicked_on = on_handle(response.interact_pointer_pos());
        if let Some(h) = &mut self.held {
            if let Some(pos) = latest {
                h.update(&self.camera.ray(rect, pos));
            }
            let stopped = primary_released || !primary_down || self.gizmo.is_none();
            ev.grip = Some(h.grip(if stopped { DragPhase::Finished } else { DragPhase::Moved }));
            if stopped {
                self.held = None;
            }
        } else if let (true, Some(g), Some(handle), Some(origin)) = (response.drag_started_by(PointerButton::Primary), self.gizmo, pressed_on, press_origin) {
            self.held = Held::begin(handle, g.at.into(), &self.camera.ray(rect, origin));
            ev.grip = self.held.map(|h| h.grip(DragPhase::Started));
        }
        let at_handle = self.held.is_some() || ev.grip.is_some() || pressed_on.is_some();

        // Dragging a selected box.
        if at_handle {
            self.drag = None;
        } else if response.drag_started_by(PointerButton::Primary) && !navigating && !(alt && self.navigation) {
            if let Some(origin) = press_origin {
                let ray = self.camera.ray(rect, origin);
                if let Some((i, t)) = pick(&ray, &scene.boxes) {
                    let b = &scene.boxes[i];
                    if b.selected {
                        let d = DragState::begin(b.id, b.center.into(), ray.at(t), shift, self.camera.forward());
                        ev.drag = Some(Drag { id: b.id, center: b.center, phase: DragPhase::Started });
                        self.drag = Some(d);
                    }
                }
            }
        } else if let Some(d) = &mut self.drag {
            if !scene.boxes.iter().any(|b| b.id == d.id) {
                self.drag = None;
            } else if let Some(pos) = latest {
                let before = d.center;
                let ray = self.camera.ray(rect, pos);
                let half = scene.boxes.iter().find(|b| b.id == d.id).map_or(0.0, |b| b.size[2] * 0.5);
                let ground = scene.ground.as_ref().map(|g| &*g.0 as &dyn Fn(f32, f32) -> Option<f32>);
                let c = d.update_with_ground(&ray, shift, self.camera.forward(), ground, half);
                let stopped = response.drag_stopped_by(PointerButton::Primary) || primary_released || !response.dragged();
                if stopped {
                    ev.drag = Some(Drag { id: d.id, center: c.to_array(), phase: DragPhase::Finished });
                    self.drag = None;
                } else if c != before {
                    ev.drag = Some(Drag { id: d.id, center: c.to_array(), phase: DragPhase::Moved });
                }
            }
        }

        // Clicking picks.
        if response.clicked_by(PointerButton::Primary) && !(alt && self.navigation) {
            if let Some(pos) = response.interact_pointer_pos().filter(|_| clicked_on.is_none()) {
                let ray = self.camera.ray(rect, pos);
                ev.clicked = Some(match pick(&ray, &scene.boxes) {
                    Some((i, _)) => Click::Box(scene.boxes[i].id),
                    None => Click::Empty,
                });
            }
        }

        // Hover.
        self.hovered = if let Some(d) = &self.drag {
            Some(d.id)
        } else if looking || navigating || over.is_some() || self.held.is_some() {
            None
        } else {
            response.hover_pos().and_then(|p| pick(&self.camera.ray(rect, p), &scene.boxes)).map(|(i, _)| scene.boxes[i].id)
        };
        ev.hovered = self.hovered;

        // The 3D part, painted by egui_glow.
        let drag_override = self.drag.as_ref().map(|d| (d.id, d.center));
        let data = Arc::new(frame::build(scene, &self.camera, aspect_of(rect), &self.style, self.hovered, drag_override));
        let gpu = self.gpu.clone();
        let ctx = ui.ctx().clone();
        let callback = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let mut g = gpu.lock().unwrap_or_else(PoisonError::into_inner);
            if g.renderer.is_none() && g.error.is_none() {
                match Renderer::new(gl) {
                    Ok(r) => g.renderer = Some(r),
                    Err(e) => g.error = Some(e),
                }
            }
            let Gpu { renderer, meshes, waiting, .. } = &mut *g;
            if let Some(r) = renderer {
                *waiting = r.sync_meshes(gl, meshes, &data, Some(UPLOAD_BUDGET));
                if *waiting > 0 {
                    ctx.request_repaint();
                }
                r.paint(gl, &info, &data, meshes);
            }
        });
        let painter = ui.painter_at(rect);
        painter.add(egui::PaintCallback { rect, callback: Arc::new(callback) });

        self.draw_overlay(&painter, rect, scene, response.hovered() || response.has_focus());
        if let Some(g) = self.gizmo {
            let g = self.held.map_or(g, |h| h.gizmo(g));
            gizmo::draw(&g, &self.camera, rect, &painter, self.held.map(|h| h.handle).or(over));
        }
        ev
    }

    fn draw_overlay(&self, painter: &egui::Painter, rect: Rect, scene: &Scene, show_hint: bool) {
        let font = FontId::proportional(12.5);
        let label = |pos: Pos2, text: &str, color: Color32| {
            let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
            let at = pos - Vec2::new(galley.size().x / 2.0, galley.size().y);
            let bg = Rect::from_min_size(at, galley.size()).expand(2.0);
            if rect.intersects(bg) {
                painter.rect_filled(bg, CornerRadius::same(3), Color32::from_black_alpha(150));
                painter.galley(at, galley, color);
            }
        };
        if self.style.labels {
            for b in &scene.boxes {
                if b.label.is_empty() {
                    continue;
                }
                let c = match &self.drag {
                    Some(d) if d.id == b.id => d.center,
                    _ => Vec3::from(b.center),
                };
                if !b.selected && (c - self.camera.position).length() > self.style.label_distance {
                    continue;
                }
                let top = c + Vec3::new(0.0, 0.0, b.size[2] * 0.5 + 0.15);
                if let Some(p) = self.camera.project(rect, top) {
                    let col = if b.selected { self.style.selected } else { Color32::from_rgb(228, 232, 238) };
                    label(p, &b.label, col);
                }
            }
            for m in &scene.markers {
                if m.label.is_empty() {
                    continue;
                }
                let top = Vec3::from(m.position) + Vec3::new(0.0, 0.0, 2.3);
                if let Some(p) = self.camera.project(rect, top) {
                    label(p, &m.label, m.color);
                }
            }
        }

        if self.style.compass {
            let c = Pos2::new(rect.right() - 34.0, rect.top() + 34.0);
            let r = 22.0;
            painter.circle(c, r, Color32::from_black_alpha(120), Stroke::new(1.0, Color32::from_white_alpha(90)));
            let (s, co) = self.camera.heading.to_radians().sin_cos();
            let north = Vec2::new(s, -co);
            painter.line_segment([c, c + north * (r - 6.0)], Stroke::new(2.5, Color32::from_rgb(220, 70, 60)));
            painter.line_segment([c, c - north * (r - 6.0)], Stroke::new(2.5, Color32::from_gray(200)));
            painter.text(c + north * (r + 7.0), Align2::CENTER_CENTER, "N", FontId::proportional(11.0), Color32::WHITE);
        }

        if let Some(err) = self.gpu_error() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                format!("3D view unavailable: {err}"),
                FontId::proportional(13.0),
                Color32::from_rgb(240, 120, 100),
            );
        }

        if show_hint {
            let text = format!(
                "Right mouse: look   {}W A S D: move   E/Q: up/down   Shift: faster   wheel: speed {:.1} m/s",
                if self.navigation { "Alt+left: orbit   Middle: pan   " } else { "" },
                self.camera.speed * self.speed_scale
            );
            painter.text(rect.left_bottom() + Vec2::new(8.0, -6.0), Align2::LEFT_BOTTOM, text, FontId::proportional(11.0), Color32::from_white_alpha(170));
        }
    }

    /// Where a scene point appears on screen (egui points) in the last shown
    /// rectangle; `None` when it is behind the camera.
    pub fn project(&self, p: [f32; 3]) -> Option<Pos2> {
        self.camera.project(self.rect, p.into())
    }

    /// The ray from the camera through a screen point of the last shown rectangle.
    pub fn ray(&self, screen: Pos2) -> Ray {
        self.camera.ray(self.rect, screen)
    }

    /// The rectangle the view took last frame.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// The box under the mouse last frame.
    pub fn hovered(&self) -> Option<BoxId> {
        self.hovered
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some() || self.held.is_some()
    }

    /// The handle that is being moved.
    pub fn held(&self) -> Option<Handle> {
        self.held.map(|h| h.handle)
    }

    /// Alt + left or the middle button was moving the camera last frame.
    pub fn is_navigating(&self) -> bool {
        self.navigating
    }

    /// Puts the camera at `position` (scene metres, eye height included)
    /// looking along `heading` (degrees counter-clockwise from north), level.
    pub fn look_from(&mut self, position: [f32; 3], heading: f32) {
        self.camera.look_from(position.into(), heading);
    }

    /// Frames one oriented box (centre, size, heading as in [`crate::BoxItem`]).
    pub fn frame_box(&mut self, center: [f32; 3], size: [f32; 3], heading: f32) {
        let k = box_corners(center.into(), size.into(), heading);
        let (lo, hi) = bounds_of(k.iter().copied()).unwrap_or((Vec3::ZERO, Vec3::ZERO));
        self.camera.frame_bounds(lo, hi, aspect_of(self.rect));
    }

    /// Frames every box, marker and mesh of the scene (or the origin when empty).
    pub fn frame_scene(&mut self, scene: &Scene) {
        let (lo, hi) = scene_bounds(scene).unwrap_or((Vec3::new(-5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 2.0)));
        self.camera.frame_bounds(lo, hi, aspect_of(self.rect));
    }

    /// The reason the GL side could not start (shader compile errors), if any.
    pub fn gpu_error(&self) -> Option<String> {
        self.gpu.lock().unwrap_or_else(PoisonError::into_inner).error.clone()
    }

    /// How many meshes of the scene are not on the GPU yet; they follow in the
    /// next frames.
    pub fn waiting(&self) -> usize {
        self.gpu.lock().unwrap_or_else(PoisonError::into_inner).waiting
    }

    /// Why a texture is not shown, if one could not be put on the GPU.
    pub fn texture_error(&self) -> Option<String> {
        self.gpu.lock().unwrap_or_else(PoisonError::into_inner).renderer.as_ref()?.texture_error().map(str::to_owned)
    }

    /// Why there are no shadows although the style asks for them.
    pub fn shadow_error(&self) -> Option<String> {
        self.gpu.lock().unwrap_or_else(PoisonError::into_inner).renderer.as_ref()?.shadow_error().map(str::to_owned)
    }

    /// Frees every GPU object of the view. Call it with the same GL context
    /// the view painted with, e.g. from `eframe::App::on_exit`. The view may
    /// be shown again afterwards; it then creates its objects anew.
    pub fn destroy(&self, gl: &glow::Context) {
        let mut g = self.gpu.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(r) = g.renderer.take() {
            r.destroy(gl);
        }
        for m in g.meshes.drain().into_iter().flatten() {
            m.free(gl);
        }
        g.error = None;
    }
}

fn bounds_of(points: impl IntoIterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    let mut it = points.into_iter();
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// The box around everything in the scene.
pub fn scene_bounds(scene: &Scene) -> Option<(Vec3, Vec3)> {
    let mut pts: Vec<Vec3> = Vec::new();
    for b in &scene.boxes {
        pts.extend(box_corners(b.center.into(), b.size.into(), b.heading));
    }
    for m in &scene.markers {
        let p = Vec3::from(m.position);
        pts.push(p);
        pts.push(p + Vec3::new(0.0, 0.0, 2.0));
    }
    for m in &scene.meshes {
        if let Some((lo, hi)) = m.data.bounds() {
            let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
            let size = hi - lo;
            let model = m.model();
            pts.extend(box_corners((lo + hi) * 0.5, size, 0.0).map(|p| model.transform_point(p)));
        }
    }
    bounds_of(pts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{BoxItem, Marker, MeshData, MeshInstance};

    #[test]
    fn scene_bounds_cover_boxes_markers_and_meshes() {
        let mut s = Scene::default();
        assert!(scene_bounds(&s).is_none());
        s.boxes.push(BoxItem::standing(1, [0.0, 0.0], 0.0, [2.0, 2.0, 1.0], 0.0));
        s.markers.push(Marker::player([10.0, 0.0, 0.0], 0.0));
        s.meshes.push(MeshInstance {
            id: 1,
            version: 1,
            data: Arc::new(MeshData {
                positions: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
                normals: vec![[0.0, 0.0, 1.0]; 2],
                indices: vec![],
                colors: vec![],
                uvs: vec![],
                layers: None,
            }),
            offset: [0.0, -20.0, 0.0],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: Color32::WHITE,
            texture: None,
            material: Default::default(),
        });
        let (lo, hi) = scene_bounds(&s).unwrap();
        assert_eq!(lo, Vec3::new(-1.0, -20.0, 0.0));
        assert_eq!(hi, Vec3::new(10.0, 1.0, 2.0));
    }

    #[test]
    fn framing_through_the_widget() {
        let mut v = View3d::new();
        v.frame_box([0.0, 0.0, 0.5], [1.0, 1.0, 1.0], 0.0);
        let p = v.project([0.0, 0.0, 0.5]).unwrap();
        assert!((p - v.rect().center()).length() < 1.0);
        assert_eq!(v.speed_scale, 1.0);
        v.look_from([1.0, 2.0, 1.7], 90.0);
        assert_eq!(v.camera.pitch, 0.0);
        assert!(v.project([-5.0, 2.0, 1.7]).is_some());
        assert!(v.project([5.0, 2.0, 1.7]).is_none());
    }
}

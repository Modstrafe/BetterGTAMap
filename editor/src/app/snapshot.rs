//! The picture of a property, taken of what the 3D view shows.

use super::*;
use crate::photo;
use vodka_view3d::{Scene, Shadows, Style};

/// Pictures in the game's phone are this wide and high.
pub(super) const SIDE: u32 = 512;

/// Under this name a property's file says which picture the editor took. It
/// shows the game's own models, so it does not leave with a package.
pub const TAKEN: &str = "picture_taken";

/// What of the view is photographed: the largest part of its middle that is
/// `aspect` times as wide as high.
pub(super) fn frame(view: Rect, aspect: f32) -> Rect {
    let high = view.height().min(view.width() / aspect);
    Rect::from_center_size(view.center(), Vec2::new(high * aspect, high))
}

/// The scene as a camera sees it: without labels, outlines, grid and whatever
/// was set to look through walls, unless `cut` keeps that.
pub(super) fn plain(scene: &Scene, cut: bool) -> Scene {
    let mesh_view = if cut { scene.mesh_view } else { Default::default() };
    Scene { meshes: scene.meshes.clone(), stand_in_hole: scene.stand_in_hole, hide_grid: true, mesh_view, ..Default::default() }
}

/// The opening of a camera that sees [`frame`] of a view `view` seen with `fov_y` degrees.
fn opening(fov_y: f32, view: Rect, aspect: f32) -> f32 {
    let part = frame(view, aspect).height() / view.height().max(1.0);
    ((fov_y.to_radians() * 0.5).tan() * part).atan().to_degrees() * 2.0
}

impl EditorApp {
    /// The view's camera, with the opening that sees just the frame.
    pub(super) fn camera_of_frame(&self, aspect: f32) -> vodka_view3d::Camera {
        let mut camera = self.view3d.camera;
        camera.fov_y = opening(camera.fov_y, self.view3d.rect(), aspect);
        camera
    }

    /// The light and the air of the view, without what is only for editing.
    pub(super) fn style_of_picture(&self) -> Style {
        let mut style = Style { fog: self.view3d.style.fog, ..Default::default() };
        self.studio.dress(&mut style);
        style.lamps = self.view3d.style.lamps.clone();
        if style.shadows != Shadows::Off {
            style.shadows = Shadows::Fine;
        }
        style
    }

    /// Photographs the open property as the 3D view shows `scene`.
    pub(super) fn photograph_property(&mut self, scene: &Scene) {
        let Some((i, dir)) = self.cur.zip(self.store.as_ref().map(|s| s.premises_dir())) else { return };
        let Some(d) = self.store.as_ref().and_then(|s| s.premises.get(i)) else { return };
        let id = d.data.id.clone();
        let absent = d.data.props.iter().filter(|p| self.models.get(&p.model).is_none()).count();
        let camera = self.camera_of_frame(1.0);
        let style = self.style_of_picture();
        let cut = self.studio.open && self.studio_cuts();
        match photo::picture(&plain(scene, cut), &camera, &style, [SIDE; 2]).and_then(|img| crate::store::save_picture(&img, &dir, &id)) {
            Ok(name) => {
                self.pictures.remove(&dir.join(&name));
                if let Some(d) = self.cur_doc() {
                    d.data.picture = name.clone();
                    d.data.extra.insert(TAKEN.into(), name.clone().into());
                }
                let s = if absent == 1 { "" } else { "s" };
                self.say(match absent {
                    0 => format!("Picture {name} taken"),
                    n => format!("Picture {name} taken, without {n} prop{s} whose model is not here"),
                });
            }
            Err(e) => self.say_error(format!("No picture: {e}")),
        }
    }
}

/// Whether the property's picture is one the editor took of the game's models.
pub fn is_taken(p: &crate::model::Premises) -> bool {
    !p.picture.is_empty() && p.extra.get(TAKEN).and_then(|v| v.as_str()).is_some_and(|t| t.eq_ignore_ascii_case(&p.picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_in_the_middle_of_the_view_is_photographed() {
        let wide = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(900.0, 600.0));
        assert_eq!(frame(wide, 1.0), Rect::from_min_size(Pos2::new(250.0, 50.0), Vec2::splat(600.0)));
        assert!((opening(60.0, wide, 1.0) - 60.0).abs() < 1e-3, "as high as the view");
        // A wider picture: as wide as the view, and so less high.
        assert_eq!(frame(wide, 2.0), Rect::from_min_size(Pos2::new(100.0, 125.0), Vec2::new(900.0, 450.0)));
        // In a narrow one less than its height, and so a narrower lens.
        let narrow = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 600.0));
        assert!(((opening(60.0, narrow, 1.0).to_radians() * 0.5).tan() - (30f32).to_radians().tan() * 0.5).abs() < 1e-5);
    }
}

//! The picture of a property, taken of what the 3D view shows.

use super::*;
use crate::photo;
use vodka_view3d::{Scene, Style};

/// Pictures in the game's phone are this wide and high.
pub(super) const SIDE: u32 = 512;

/// Under this name a property's file says which picture the editor took. It
/// shows the game's own models, so it does not leave with a package.
pub const TAKEN: &str = "picture_taken";

/// What of the view is photographed: the square in its middle.
pub(super) fn frame(view: Rect) -> Rect {
    Rect::from_center_size(view.center(), Vec2::splat(view.height().min(view.width())))
}

/// The scene as a camera sees it: without labels, outlines, grid and whatever
/// was set to look through walls.
fn plain(scene: &Scene) -> Scene {
    Scene { meshes: scene.meshes.clone(), stand_in_hole: scene.stand_in_hole, hide_grid: true, ..Default::default() }
}

/// The opening of a camera that sees [`frame`] of a view `view` seen with `fov_y` degrees.
fn opening(fov_y: f32, view: Rect) -> f32 {
    let part = frame(view).height() / view.height().max(1.0);
    ((fov_y.to_radians() * 0.5).tan() * part).atan().to_degrees() * 2.0
}

impl EditorApp {
    /// Photographs the open property as the 3D view shows `scene`.
    pub(super) fn photograph_property(&mut self, scene: &Scene) {
        let Some((i, dir)) = self.cur.zip(self.store.as_ref().map(|s| s.premises_dir())) else { return };
        let Some(d) = self.store.as_ref().and_then(|s| s.premises.get(i)) else { return };
        let id = d.data.id.clone();
        let absent = d.data.props.iter().filter(|p| self.models.get(&p.model).is_none()).count();
        let mut camera = self.view3d.camera;
        camera.fov_y = opening(camera.fov_y, self.view3d.rect());
        let style = Style { fog: self.view3d.style.fog, ..Default::default() };
        match photo::picture(&plain(scene), &camera, &style, [SIDE; 2]).and_then(|img| crate::store::save_picture(&img, &dir, &id)) {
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
        assert_eq!(frame(wide), Rect::from_min_size(Pos2::new(250.0, 50.0), Vec2::splat(600.0)));
        assert!((opening(60.0, wide) - 60.0).abs() < 1e-3, "as high as the view");
        // In a narrow one less than its height, and so a narrower lens.
        let narrow = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 600.0));
        assert!(((opening(60.0, narrow).to_radians() * 0.5).tan() - (30f32).to_radians().tan() * 0.5).abs() < 1e-5);
    }
}

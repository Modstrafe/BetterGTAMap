//! Offscreen Photography Studio: render a world scene or model through the
//! production renderer from a set of studio camera angles, with no visible
//! window, and hand back the pixels for saving. Built on the headless GL path
//! (see [`crate::headless`]); the camera/framing logic here is pure and unit
//! tested without a GPU.

use vodka_view3d::{Camera, Scene, Style, Vec3};

/// One studio camera preset: a named orbit angle around the subject.
pub struct Angle {
    pub name: &'static str,
    /// Compass heading in degrees (0 = north, counter-clockwise), as the editor.
    pub heading: f32,
    /// Look pitch in degrees; negative looks down.
    pub pitch: f32,
}

/// The default studio set: four complementary views of a subject.
pub const STUDIO: &[Angle] = &[
    Angle { name: "front", heading: 0.0, pitch: -18.0 },
    Angle { name: "three-quarter", heading: 45.0, pitch: -24.0 },
    Angle { name: "side", heading: 90.0, pitch: -18.0 },
    Angle { name: "top", heading: 0.0, pitch: -89.0 },
];

/// Build a framed camera for one angle around a subject's bounds: it faces the
/// centre of the bounds from far enough that the whole subject fits.
pub fn framed_camera(angle: &Angle, lo: Vec3, hi: Vec3, aspect: f32) -> Camera {
    let mut cam = Camera::default();
    cam.heading = angle.heading;
    cam.pitch = angle.pitch;
    cam.frame_bounds(lo, hi, aspect);
    cam
}

/// A rendered studio shot: its angle name and RGBA8 pixels (top-left origin).
pub struct Shot {
    pub name: &'static str,
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Render the whole studio set of `scene` at `size`×`size` through the headless
/// production renderer. Returns one shot per [`STUDIO`] angle. Errors when the
/// scene is empty or a GL context cannot be created.
pub fn studio_shots(scene: &Scene, style: &Style, size: u32) -> Result<Vec<Shot>, String> {
    let (lo, hi) = vodka_view3d::scene_bounds(scene).ok_or("empty scene: nothing to photograph")?;
    let aspect = 1.0; // square frames
    let mut shots = Vec::with_capacity(STUDIO.len());
    for a in STUDIO {
        let cam = framed_camera(a, lo, hi, aspect);
        let rgba = crate::headless::render_scene_to_rgba(scene, &cam, style, size, size)?;
        shots.push(Shot { name: a.name, rgba, width: size, height: size });
    }
    Ok(shots)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> (Vec3, Vec3) {
        (Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 6.0))
    }

    #[test]
    fn a_framed_camera_looks_at_the_subject_from_a_distance() {
        let (lo, hi) = bounds();
        let center = (lo + hi) * 0.5;
        for a in STUDIO {
            let cam = framed_camera(a, lo, hi, 1.0);
            let to_center = center - cam.position;
            let dist = to_center.length();
            assert!(dist > 1.0, "{}: camera sits on the subject", a.name);
            // The camera faces the subject: its forward points at the centre.
            let f = cam.forward();
            let cos = to_center.normalized().dot(f);
            assert!(cos > 0.9, "{}: not aimed at the subject (cos={cos})", a.name);
        }
    }

    #[test]
    fn the_studio_set_covers_distinct_angles() {
        let headings: Vec<f32> = STUDIO.iter().map(|a| a.heading).collect();
        // front/side/three-quarter differ; the top view is a steep pitch.
        assert!(headings.contains(&0.0) && headings.contains(&90.0) && headings.contains(&45.0));
        assert!(STUDIO.iter().any(|a| a.pitch < -80.0), "no top-down view");
        assert_eq!(STUDIO.len(), 4);
    }

    #[test]
    fn an_empty_scene_cannot_be_photographed() {
        let scene = Scene {
            mesh_clip: None,
            stand_in_hole: None,
            mesh_view: Default::default(),
            lines: Vec::new(),
            boxes: Vec::new(),
            markers: Vec::new(),
            meshes: Vec::new(),
            hide_grid: false,
            ground: None,
        };
        assert!(studio_shots(&scene, &Style::default(), 64).is_err());
    }
}

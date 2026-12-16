//! Offscreen Photography Studio: render a world scene or model through the
//! production renderer from a set of studio camera angles, with no visible
//! window, and hand back the pixels for saving. Built on the headless GL path
//! (see [`crate::headless`]); the camera/framing logic here is pure and unit
//! tested without a GPU.

use image::RgbaImage;
use vodka_view3d::{Camera, MeshInstance, Scene, Style, Vec3};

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

/// How vehicles are looked at: from the front, a little to the side and above.
/// They face north.
pub const FRONT_QUARTER: Angle = Angle { name: "front-quarter", heading: 130.0, pitch: -14.0 };
/// The lens for a picture of one thing: long, so that its near end is not blown up.
pub const LENS: f32 = 22.0;

/// A picture of `size` of each scene from `angle`, filling it, or `None` for
/// one with nothing in it. All through one windowless context.
pub fn portraits(scenes: impl Iterator<Item = Scene>, angle: &Angle, style: &Style, size: [u32; 2]) -> Result<Vec<Option<RgbaImage>>, String> {
    let [w, h] = size;
    crate::headless::with_gl(w, h, |gl| {
        scenes
            .map(|s| {
                if s.meshes.is_empty() {
                    return Ok(None);
                }
                let mut cam = Camera { heading: angle.heading, pitch: angle.pitch, fov_y: LENS, ..Camera::default() };
                cam.fit_points(corners(&s.meshes), w as f32 / h as f32, 0.9);
                smooth(gl, &s, &cam, style, size).map(Some)
            })
            .collect()
    })
}

/// Every corner of the meshes, where it is in the scene.
pub fn corners(meshes: &[MeshInstance]) -> impl Iterator<Item = Vec3> + '_ {
    meshes.iter().flat_map(|m| {
        let at = m.model();
        m.data.positions.iter().map(move |p| at.transform_point(Vec3::from(*p)))
    })
}

/// One picture of `size` as `camera` sees the scene. On a thread of its own:
/// the caller's may have a context of the window's.
pub fn picture(scene: &Scene, camera: &Camera, style: &Style, size: [u32; 2]) -> Result<RgbaImage, String> {
    let mut taken = None;
    pictures(scene, std::slice::from_ref(camera), style, size, &mut |img| {
        taken = Some(img);
        Ok(())
    })?;
    taken.ok_or_else(|| "there is no picture".into())
}

/// The same for several cameras. `each` gets every picture as soon as it is
/// taken; an error from it ends the series.
pub fn pictures(
    scene: &Scene,
    cameras: &[Camera],
    style: &Style,
    size: [u32; 2],
    each: &mut (dyn FnMut(RgbaImage) -> Result<(), String> + Send),
) -> Result<(), String> {
    let mut all = |gl: &glow::Context| cameras.iter().try_for_each(|c| each(smooth(gl, scene, c, style, size)?));
    std::thread::scope(|s| s.spawn(|| crate::headless::with_gl(size[0], size[1], |gl| all(gl))).join())
        .map_err(|_| "taking the picture stopped unexpectedly".to_string())?
}

/// Drawn at twice the size and made smaller: without jagged edges.
fn smooth(gl: &glow::Context, scene: &Scene, camera: &Camera, style: &Style, [w, h]: [u32; 2]) -> Result<RgbaImage, String> {
    let big = vodka_view3d::render_offscreen(gl, scene, camera, style, w * 2, h * 2)?;
    let big = RgbaImage::from_raw(w * 2, h * 2, big).ok_or("the picture has the wrong size")?;
    Ok(image::imageops::thumbnail(&big, w, h))
}

/// Pictures of `size` side by side, `columns` to a row; the cell of a missing
/// one stays empty.
pub fn sheet(pictures: &[Option<RgbaImage>], size: [u32; 2], columns: u32) -> RgbaImage {
    let [w, h] = size;
    let rows = (pictures.len() as u32).div_ceil(columns);
    let mut out = RgbaImage::new(columns * w, rows * h);
    for (i, p) in pictures.iter().enumerate() {
        if let Some(p) = p {
            let i = i as u32;
            image::imageops::replace(&mut out, p, (i % columns * w) as i64, (i / columns * h) as i64);
        }
    }
    out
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

    /// The largest picture of the studio, in two lights; and a series that is
    /// told to stop.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn the_largest_picture_has_the_light_that_was_asked_for() {
        use vodka_view3d::{Light, MeshData, MeshInstance};
        let floor = MeshData::from_obj("v -50 -50 0\nv 50 -50 0\nv 50 50 0\nv -50 50 0\nf 1 2 3 4\n").unwrap();
        let floor = MeshInstance {
            id: 1,
            version: 1,
            data: std::sync::Arc::new(floor),
            offset: [0.0; 3],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: eframe::egui::Color32::from_gray(160),
            texture: None,
        };
        let scene = Scene { meshes: vec![floor], hide_grid: true, ..Default::default() };
        let down = Camera { position: Vec3::new(0.0, 0.0, 10.0), pitch: -80.0, ..Camera::default() };
        let seen = |light| {
            let img = picture(&scene, &down, &Style { light, ..Default::default() }, [4096, 4096]).unwrap();
            assert_eq!(img.dimensions(), (4096, 4096));
            let at = |x, y| img.get_pixel(x, y).0;
            assert_eq!(at(2048, 2048), at(3900, 3900), "the whole picture is drawn");
            at(2048, 2048)
        };
        let up = Light { from: Vec3::Z, shade: 0.2, color: [1.0; 3] };
        let (noon, low) = (seen(up), seen(Light { from: Vec3::new(0.0, -1.0, 0.1), ..up }));
        let red = seen(Light { color: [1.0, 0.2, 0.2], ..up });
        assert!(noon[0] > low[0] + 40, "{noon:?} {low:?}");
        assert!(red[0] == noon[0] && red[1] + 40 < noon[1], "{red:?} {noon:?}");

        // A lamp lights what is near it, and by its colour; of many the nearest shine.
        let dark = Style { light: Light { from: Vec3::Z, shade: 0.0, color: [0.0; 3] }, ..Default::default() };
        let lamp = |x: f32| vodka_view3d::Lamp { at: Vec3::new(x, 0.0, 2.0), color: [1.0, 0.5, 0.2], reach: 6.0 };
        let lit = |lamps| picture(&scene, &down, &Style { lamps, ..dark.clone() }, [512, 512]).unwrap().get_pixel(256, 320).0;
        let (none, one) = (lit(Vec::new()), lit(vec![lamp(0.0)]));
        assert!(none[0] < 5 && one[0] > 90 && one[0] > one[1] + 15 && one[1] > one[2] + 15, "{none:?} {one:?}");
        let mut many = vec![lamp(40.0); 30];
        many.push(lamp(0.0));
        assert_eq!(lit(many), one);

        let mut taken = 0;
        let end = pictures(&scene, &[down; 5], &Style::default(), [64, 64], &mut |_| {
            taken += 1;
            if taken == 2 {
                Err("enough".into())
            } else {
                Ok(())
            }
        });
        assert_eq!((taken, end), (2, Err("enough".to_string())));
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

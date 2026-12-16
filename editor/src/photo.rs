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
            material: Default::default(),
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
        let lamp = |x: f32| vodka_view3d::Lamp { at: Vec3::new(x, 0.0, 2.0), color: [1.0, 0.5, 0.2], reach: 6.0, body: None };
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

    /// A box of boxes: made up, not of the game.
    fn boxes(id: u64, all: &[([f32; 3], [f32; 3])]) -> MeshInstance {
        let mut data = vodka_view3d::MeshData::default();
        for (lo, hi) in all {
            for k in 0..3 {
                for (side, at) in [(-1.0, lo[k]), (1.0, hi[k])] {
                    let first = data.positions.len() as u32;
                    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                    for (u, v) in [(lo[a], lo[b]), (hi[a], lo[b]), (hi[a], hi[b]), (lo[a], hi[b])] {
                        let mut p = [0.0; 3];
                        (p[k], p[a], p[b]) = (at, u, v);
                        let mut n = [0.0; 3];
                        n[k] = side;
                        data.positions.push(p);
                        data.normals.push(n);
                    }
                    data.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
                }
            }
        }
        MeshInstance {
            id,
            version: 1,
            data: std::sync::Arc::new(data),
            offset: [0.0; 3],
            heading: 0.0,
            basis: None,
            surface: Default::default(),
            color: eframe::egui::Color32::from_gray(170),
            texture: None,
            material: Default::default(),
        }
    }

    /// Looked at from above: the light on the floor in front of a wall, right
    /// behind it, and far behind it.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn light_stops_at_a_wall() {
        use vodka_view3d::{Body, BoxItem, Lamp, Light, MeshView, Shadows, Surface};
        let floor = boxes(1, &[([-20.0, -20.0, -0.2], [20.0, 20.0, 0.0])]);
        let wall = boxes(2, &[([-3.0, -0.1, 0.0], [3.0, 0.1, 3.0])]);
        let scene = |more: Vec<MeshInstance>| Scene { meshes: std::iter::once(floor.clone()).chain(more).collect(), hide_grid: true, ..Default::default() };
        let mut down = Camera { position: Vec3::new(0.0, 0.0, 14.0), pitch: -89.9, ..Camera::default() };
        down.heading = 0.0;
        let size = [400, 400];
        let shot = |scene: &Scene, style: &Style| {
            let img = picture(scene, &down, style, size).unwrap();
            move |x: f32, y: f32| {
                let p = down.view_proj(1.0).mul_vec4([x, y, 0.0, 1.0]);
                let at = |c: f32| ((c / p[3] * 0.5 + 0.5) * 400.0) as u32;
                img.get_pixel(at(p[0]), 399 - at(p[1])).0[0]
            }
        };
        let sun = Light { from: Vec3::new(0.0, -1.0, 1.0), shade: 0.2, color: [1.0; 3] };
        let night = Light { from: Vec3::Z, shade: 0.0, color: [0.0; 3] };
        let near = |a: u8, b: u8| a.abs_diff(b) <= 6;
        for shadows in [Shadows::Quick, Shadows::Fine] {
            let day = Style { light: sun, shadows, ..Default::default() };
            let at = shot(&scene(vec![wall.clone()]), &day);
            let (front, behind, far, beside) = (at(0.0, -2.0), at(0.0, 2.0), at(0.0, 5.0), at(4.5, 1.5));
            assert!(near(front, far) && near(front, beside) && behind + 50 < front, "{shadows:?}: {front} {behind} {far} {beside}");
            // The edge lies where the sun's height says: 3 m behind a wall of 3 m.
            assert!(near(at(0.0, 2.8), behind) && near(at(0.0, 3.4), far), "{shadows:?}: {} {}", at(0.0, 2.8), at(0.0, 3.4));
            let off = shot(&scene(vec![wall.clone()]), &Style { shadows: Shadows::Off, ..day.clone() });
            assert_eq!(off(0.0, 2.0), off(0.0, -2.0), "without shadows the sun goes through");
            // The same for a prop without a model, and not for glass or what the view hides.
            let mut s = scene(Vec::new());
            s.boxes = vec![BoxItem::standing(1, [0.0, 0.0], 0.0, [6.0, 0.2, 3.0], 0.0)];
            assert!(near(shot(&s, &day)(0.0, 2.0), behind));
            let glass = MeshInstance { surface: Surface::Glass, color: eframe::egui::Color32::from_white_alpha(20), ..wall.clone() };
            assert!(near(shot(&scene(vec![glass]), &day)(0.0, 2.0), front));
            let mut s = scene(vec![wall.clone()]);
            s.mesh_view = MeshView { hide_walls: true, hide_floors: false, hide_ceilings: false, ..Default::default() };
            s.mesh_view.only_box = Some(([-20.0, -20.0, -1.0], [20.0, 20.0, 2.9]));
            assert!(near(shot(&s, &day)(0.0, 2.0), front), "what is hidden casts nothing");

            // A lamp in front of the wall, alone and in a body of its own.
            let lamp = |body| Lamp { at: Vec3::new(0.0, -1.5, 1.2), color: [1.0; 3], reach: 9.0, body };
            let dark = |lamps| Style { light: night, shadows, lamps, ..Default::default() };
            let at = shot(&scene(vec![wall.clone()]), &dark(vec![lamp(None)]));
            let open = shot(&scene(vec![wall.clone()]), &Style { shadows: Shadows::Off, ..dark(vec![lamp(None)]) });
            assert!(at(0.0, 1.0) < 6 && open(0.0, 1.0) > 80, "{shadows:?}: through the wall {} {}", at(0.0, 1.0), open(0.0, 1.0));
            assert!(near(at(0.0, -3.5), open(0.0, -3.5)) && near(at(2.0, -2.0), open(2.0, -2.0)), "{shadows:?}: in front as ever");
            let shade = boxes(3, &[([-0.2, -1.7, 1.0], [0.2, -1.3, 1.4])]);
            let body = Body { middle: Vec3::new(0.0, -1.5, 1.2), heading: 0.0, half: [0.21; 3] };
            let shut = shot(&scene(vec![shade.clone()]), &dark(vec![lamp(None)]));
            let lets = shot(&scene(vec![shade]), &dark(vec![lamp(Some(body))]));
            assert!(shut(0.0, -3.5) < 6 && near(lets(0.0, -3.5), open(0.0, -3.5)), "{shadows:?}: its own shade {} {}", shut(0.0, -3.5), lets(0.0, -3.5));

            // Where floor and wall meet it is darker, though no light is in the way.
            let even = Style { light: Light { from: Vec3::Z, shade: 1.0, color: [0.8; 3] }, shadows, ..Default::default() };
            let at = shot(&scene(vec![boxes(4, &[([-3.0, -0.1, 0.0], [3.0, 0.1, 0.6])])]), &even);
            assert!(at(2.0, 0.25) + 5 < at(2.0, 5.0) && near(at(0.0, 5.0), at(5.0, 5.0)), "{shadows:?}: {} {}", at(2.0, 0.25), at(2.0, 5.0));
        }
    }

    /// A made-up room with a window to the south, furniture of boxes, and a house
    /// around it.
    fn made_up_room() -> Vec<MeshInstance> {
        let (w, d, h) = (3.0, 2.5, 2.7);
        let shell = boxes(
            1,
            &[
                ([-w - 0.2, d, 0.0], [w + 0.2, d + 0.2, h]),
                ([-w - 0.2, -d, 0.0], [-w, d, h]),
                ([w, -d, 0.0], [w + 0.2, d, h]),
                // The south wall around a window of 2.4 m by 1.3 m.
                ([-w - 0.2, -d - 0.2, 0.0], [-1.2, -d, h]),
                ([1.2, -d - 0.2, 0.0], [w + 0.2, -d, h]),
                ([-1.2, -d - 0.2, 0.0], [1.2, -d, 0.9]),
                ([-1.2, -d - 0.2, 2.2], [1.2, -d, h]),
                ([-w - 0.2, -d - 0.2, h], [w + 0.2, d + 0.2, h + 0.2]),
            ],
        );
        let ground = boxes(2, &[([-30.0, -30.0, -0.2], [30.0, 30.0, 0.0])]);
        let mut things = vec![([0.2, 0.4, 0.70], [1.8, 1.3, 0.75])];
        things.extend([(0.25, 0.45), (1.7, 0.45), (0.25, 1.2), (1.7, 1.2)].map(|(x, y)| ([x, y, 0.0], [x + 0.05, y + 0.05, 0.70])));
        things.extend([
            ([-2.9, 1.0, 0.0], [-2.1, 2.4, 0.45]),
            ([-2.9, 2.2, 0.0], [-2.1, 2.4, 0.95]),
            ([0.7, 1.6, 0.0], [1.2, 2.1, 0.45]),
            ([2.6, -1.5, 0.0], [3.0, 0.0, 1.9]),
        ]);
        let things = MeshInstance { color: eframe::egui::Color32::from_rgb(150, 105, 70), ..boxes(3, &things) };
        vec![
            MeshInstance { color: eframe::egui::Color32::from_rgb(214, 206, 192), ..shell },
            MeshInstance { color: eframe::egui::Color32::from_rgb(128, 120, 108), ..ground },
            things,
        ]
    }

    /// The sun through a window lies on the floor of a room and nowhere else, and
    /// at night a lamp in it does not light what is outside. With the folder
    /// MAPMASTER_SHOTS the pictures are kept there, to be looked at.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn a_room_has_the_light_of_its_window_and_its_lamp() {
        use vodka_view3d::{Lamp, Light, Shadows};
        let scene = Scene { meshes: made_up_room(), hide_grid: true, ..Default::default() };
        let inside = Camera { position: Vec3::new(-2.6, -2.2, 1.6), heading: -42.0, pitch: -14.0, fov_y: 66.0, ..Camera::default() };
        let outside = Camera { position: Vec3::new(-9.0, -10.0, 5.0), heading: -42.0, pitch: -18.0, fov_y: 45.0, ..Camera::default() };
        let keep = std::env::var_os("MAPMASTER_SHOTS").map(std::path::PathBuf::from);
        let shot = |name: &str, camera: &Camera, style: &Style| {
            let img = picture(&scene, camera, style, [960, 600]).unwrap();
            if let Some(dir) = &keep {
                img.save(dir.join(format!("{name}.png"))).unwrap();
            }
            let camera = *camera;
            move |p: [f32; 3]| {
                let q = camera.view_proj(1.6).mul_vec4([p[0], p[1], p[2], 1.0]);
                img.get_pixel(((q[0] / q[3] * 0.5 + 0.5) * 960.0) as u32, ((0.5 - q[1] / q[3] * 0.5) * 600.0) as u32).0[0]
            }
        };
        let sun = Light { from: Vec3::new(-0.15, -1.0, 0.9), shade: 0.38, color: [1.0, 0.96, 0.9] };
        let night = Light { from: Vec3::new(0.5, -0.8, 0.8), shade: 0.35, color: [0.06, 0.08, 0.16] };
        let lamp = Lamp { at: Vec3::new(1.0, 0.8, 2.2), color: [1.0, 0.75, 0.45], reach: 7.0, body: None };
        for shadows in [Shadows::Off, Shadows::Quick, Shadows::Fine] {
            let style = |light, lamps| Style { light, lamps, shadows, ..Default::default() };
            let day = shot(&format!("day-{shadows:?}"), &inside, &style(sun, Vec::new()));
            let lit = shot(&format!("night-{shadows:?}"), &inside, &style(night, vec![lamp]));
            let house = shot(&format!("house-{shadows:?}"), &outside, &style(sun, Vec::new()));
            let dark = shot(&format!("house-night-{shadows:?}"), &outside, &style(night, vec![lamp]));
            if shadows == Shadows::Off {
                continue;
            }
            // The window's light falls about 1.2 to 2.6 m into the room.
            assert!(day([0.0, -0.8, 0.0]) > day([-1.9, -0.6, 0.0]) + 25, "{} {}", day([0.0, -0.8, 0.0]), day([-1.9, -0.6, 0.0]));
            // Under the table the lamp does not reach.
            assert!(lit([-0.4, 0.8, 0.0]) > lit([0.6, 0.6, 0.0]) + 25, "{} {}", lit([-0.4, 0.8, 0.0]), lit([0.6, 0.6, 0.0]));
            assert!(house([-6.0, -4.0, 0.0]) > 100);
            // Outside, west of the house, the lamp of the room is not seen.
            assert!(dark([-3.2, 0.0, 1.5]) < 40 && dark([-5.0, 0.0, 0.0]) < 60, "{} {}", dark([-3.2, 0.0, 1.5]), dark([-5.0, 0.0, 0.0]));
        }
    }

    /// Balls of different surfaces and a wall with a normal map, all made up.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn surfaces_shine_as_they_say() {
        use vodka_view3d::scene::TextureData;
        use vodka_view3d::{Light, Material, MeshData, Shadows, Shine};
        let mut ball = MeshData::default();
        let (rows, columns) = (48u32, 96u32);
        for i in 0..=rows {
            for k in 0..=columns {
                let (a, b) = (i as f32 / rows as f32 * std::f32::consts::PI, k as f32 / columns as f32 * std::f32::consts::TAU);
                let n = [a.sin() * b.cos(), a.sin() * b.sin(), a.cos()];
                ball.positions.push(n.map(|v| v * 0.45));
                ball.normals.push(n);
                if i < rows && k < columns {
                    let at = i * (columns + 1) + k;
                    ball.indices.extend([at, at + 1, at + columns + 1, at + 1, at + columns + 2, at + columns + 1]);
                }
            }
        }
        let ball = std::sync::Arc::new(ball);
        let red = eframe::egui::Color32::from_rgb(150, 24, 20);
        let of = |x: f32, shine: Option<Shine>| MeshInstance {
            data: ball.clone(),
            offset: [x, 0.0, 0.5],
            color: red,
            material: Material { shine, ..Default::default() },
            ..boxes(1, &[])
        };
        let shine = |rough, metal, coat, turn| Some(Shine { rough, metal, coat, turn });
        let all = [
            None,
            shine(0.9, 0.0, 0.0, None),
            shine(0.4, 0.0, 1.0, None),
            shine(0.3, 0.8, 1.0, None),
            shine(0.3, 0.6, 1.0, Some([0.1, 0.2, 0.9])),
            shine(0.05, 1.0, 0.0, None),
        ];
        let mut meshes: Vec<MeshInstance> = all.iter().enumerate().map(|(k, s)| of(k as f32 - 2.5, *s)).collect();
        meshes.push(MeshInstance { id: 2, ..boxes(2, &[([-6.0, -6.0, -0.1], [6.0, 6.0, 0.0])]) });
        let scene = Scene { meshes, hide_grid: true, ..Default::default() };
        let camera = Camera { position: Vec3::new(0.0, -6.0, 1.6), pitch: -10.0, fov_y: 40.0, ..Camera::default() };
        let style = Style { light: Light { from: Vec3::new(-0.5, -0.8, 1.0), shade: 0.35, color: [1.0; 3] }, shadows: Shadows::Fine, ..Default::default() };
        let img = picture(&scene, &camera, &style, [1200, 500]).unwrap();
        let keep = std::env::var_os("MAPMASTER_SHOTS").map(std::path::PathBuf::from);
        if let Some(d) = &keep {
            img.save(d.join("surfaces.png")).unwrap();
        }
        let sum = |p: &image::Rgba<u8>| p.0[..3].iter().map(|v| u32::from(*v)).sum::<u32>();
        // The brightest point of each ball, and how it looks in its middle.
        let seen: Vec<(u32, [u8; 4])> = (0..6)
            .map(|k| {
                let q = camera.view_proj(2.4).mul_vec4([k as f32 - 2.5, 0.0, 0.5, 1.0]);
                let (x, y) = (((q[0] / q[3] * 0.5 + 0.5) * 1200.0) as u32, ((0.5 - q[1] / q[3] * 0.5) * 500.0) as u32);
                let most = (0..60).flat_map(|i| (0..60).map(move |j| (x + i - 30, y + j - 30))).map(|(x, y)| sum(img.get_pixel(x, y))).max().unwrap();
                (most, img.get_pixel(x, y + 8).0)
            })
            .collect();
        assert!(seen[2].0 > seen[0].0 + 150 && seen[3].0 > seen[1].0 + 100, "lacquer has a bright spot: {seen:?}");
        assert!(seen[1].0 < seen[2].0 && seen[5].0 > 300 && seen[4].1[2] > seen[3].1[2], "{seen:?}");

        // A normal map that leans to the left on one half and to the right on the other.
        let map = TextureData::rgba8(2, 1, vec![40, 128, 220, 255, 215, 128, 220, 255]);
        let wall = MeshData {
            positions: vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [-1.0, 0.0, 1.0]],
            normals: vec![[0.0, -1.0, 0.0]; 4],
            uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        };
        let shot = |bumps: Option<std::sync::Arc<TextureData>>, from: Vec3| {
            let wall = MeshInstance { data: std::sync::Arc::new(wall.clone()), material: Material { bumps, ..Default::default() }, ..boxes(7, &[]) };
            let scene = Scene { meshes: vec![wall], hide_grid: true, ..Default::default() };
            let camera = Camera { position: Vec3::new(0.0, -3.0, 0.5), pitch: 0.0, fov_y: 30.0, ..Camera::default() };
            let light = Light { from, shade: 0.1, color: [1.0; 3] };
            let img = picture(&scene, &camera, &Style { light, ..Default::default() }, [400, 200]).unwrap();
            [130, 270].map(|x| img.get_pixel(x, 100).0[0])
        };
        let map = std::sync::Arc::new(map);
        let (left, right) = (Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0));
        let (flat, l, r) = (shot(None, left), shot(Some(map.clone()), left), shot(Some(map), right));
        assert_eq!(flat[0], flat[1]);
        assert!(l[0] > l[1] + 40 && r[1] > r[0] + 40, "lit from the left the left half is bright: {l:?} {r:?}");
        assert!(l[0].abs_diff(r[1]) < 8);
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

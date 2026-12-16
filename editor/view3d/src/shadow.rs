//! Where light does not reach: what the sun and the lamps look at to draw
//! their shadow maps, and the part of the shader that reads those maps. The
//! drawing itself is in [`crate::gl`]; this is plain data, tested without GL.

use crate::math::{Mat4, Vec3};
use crate::style::{Lamp, Shadows, MAX_LAMPS};

/// How many maps the sun has: a small sharp one near the camera, each further
/// one larger.
pub const SUN_MAPS: usize = 4;
/// Nothing further from the camera than this, metres, has a shadow of the sun.
const SUN_FAR: f32 = 300.0;
/// What stands this far towards the sun still casts a shadow.
const SUN_BACK: f32 = 500.0;
/// Pixels around a map that are drawn but not looked up in: the edge of a
/// shadow takes the mean of several pixels.
const PAD: f32 = 4.0;
/// A lamp looks at nothing nearer than this.
pub const LAMP_NEAR: f32 = 0.03;
/// The maps of the lamps in one texture: so many side by side, so many rows.
pub const LAMP_COLUMNS: u32 = 12;
pub const LAMP_ROWS: u32 = (MAX_LAMPS as u32 * 6).div_ceil(LAMP_COLUMNS);

/// What each of the six maps of a lamp looks along, and what is right and up
/// in it. The shader picks and turns the same way.
const SIDES: [[Vec3; 3]; 6] = {
    const fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }
    [
        [v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0)],
        [v(-1.0, 0.0, 0.0), v(0.0, 1.0, 0.0), v(0.0, 0.0, 1.0)],
        [v(0.0, 1.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)],
        [v(0.0, -1.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 0.0, 1.0)],
        [v(0.0, 0.0, 1.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
        [v(0.0, 0.0, -1.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)],
    ]
};

/// How fine the maps are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Pixels along a side of one map of the sun, and of one of the six of a lamp.
    pub sun: u32,
    pub lamp: u32,
    /// How many places around a point are asked whether something is there.
    pub corners: u32,
}

impl Shadows {
    pub fn quality(self) -> Option<Quality> {
        match self {
            Shadows::Off => None,
            Shadows::Quick => Some(Quality { sun: 1536, lamp: 256, corners: 12 }),
            Shadows::Fine => Some(Quality { sun: 3072, lamp: 512, corners: 32 }),
        }
    }
}

/// One map of the sun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunMap {
    pub view_proj: Mat4,
    /// Metres of one pixel.
    pub pixel: f32,
}

/// A step of a fourth up or down: the maps stay where they are while what is
/// in view changes a little.
fn stepped(v: f32, up: bool) -> f32 {
    let n = v.max(0.1).log(1.25);
    1.25f32.powf(if up { n.ceil() } else { n.floor() })
}

/// The maps of a sun standing towards `sun` (of length 1) for a camera that
/// sees things between `near` and `far` metres. `basis`: forward, right and up,
/// the last two scaled to the edges of the view, 1 m away.
pub fn sun_maps(camera: Vec3, basis: &[Vec3; 3], near: f32, far: f32, sun: Vec3, size: u32) -> [SunMap; SUN_MAPS] {
    let far = stepped(far.clamp(2.0, SUN_FAR), true).min(SUN_FAR);
    let near = if near < 1.0 { 0.0 } else { stepped(near, false).min(far * 0.8) };
    // Between even steps and steps that grow with the distance.
    let low = near.max(1.0);
    let ends = [1, 2, 3, 4].map(|k| {
        let part = k as f32 / SUN_MAPS as f32;
        (near + (far - near) * part) * 0.15 + low * (far / low).powf(part) * 0.85
    });
    let side = if sun.z.abs() > 0.99 { Vec3::X } else { Vec3::Z.cross(sun).normalized() };
    let up = sun.cross(side);
    let wide2 = basis[1].dot(basis[1]) + basis[2].dot(basis[2]);
    let mut from = near;
    ends.map(|to| {
        // The smallest ball around this part of the view.
        let (middle, radius) = if wide2 >= (to - from) / (to + from) {
            (to, to * wide2.sqrt())
        } else {
            let sum = from + to;
            (0.5 * sum * (1.0 + wide2), 0.5 * ((to - from).powi(2) + 2.0 * (from * from + to * to) * wide2 + (sum * wide2).powi(2)).sqrt())
        };
        from = to;
        let half = radius * size as f32 / (size as f32 - 2.0 * PAD);
        let pixel = 2.0 * half / size as f32;
        // Whole pixels only: else edges crawl while the camera moves.
        let at = camera + basis[0] * middle;
        let whole = |v: f32| (v / pixel).round() * pixel;
        let at = side * whole(at.dot(side)) + up * whole(at.dot(up)) + sun * at.dot(sun);
        let depth = (radius + SUN_BACK + radius) * 0.5;
        let eye = at + sun * (radius + SUN_BACK);
        let mut look = Mat4::view(eye, side, up, -sun);
        // Even: x and y by `half`, z from the eye to `2 * depth` away.
        for c in &mut look.cols {
            c[0] /= half;
            c[1] /= half;
            c[2] /= -depth;
        }
        look.cols[3][2] -= 1.0;
        // Towards the sun is nearer.
        SunMap { view_proj: look, pixel }
    })
}

/// How far to the side a map of a lamp looks for each metre forward; a little
/// more than one, for the pixels around it.
pub fn lamp_reach(size: u32) -> f32 {
    1.0 / (1.0 - 2.0 * PAD / size as f32)
}

/// What the six maps of a lamp look at.
pub fn lamp_maps(lamp: &Lamp, size: u32) -> [Mat4; 6] {
    let open = lamp_reach(size).atan().to_degrees() * 2.0;
    let flat = Mat4::perspective(open, 1.0, LAMP_NEAR, lamp.reach.max(LAMP_NEAR * 2.0));
    SIDES.map(|[along, right, up]| flat * Mat4::view(lamp.at, right, up, along))
}

/// Where map `k` of all the lamps' maps is in their texture, in maps.
pub fn lamp_tile(k: u32) -> [u32; 2] {
    [k % LAMP_COLUMNS, k / LAMP_COLUMNS]
}

/// Put before the solid shaders to make the ones with shadows.
pub const DEFINE: &str =
    "#define SHADOWS\n#define LAMP_COLUMNS 12.0\n#define LAMP_ROWS 8.0\n#define LAMP_NEAR 0.03\n#ifdef GL_ES\nprecision highp sampler2DShadow;\n#endif\n";

/// The part of the solid shader that says how much of a light arrives.
pub const READ: &str = r#"
#ifdef SHADOWS
uniform sampler2DShadow u_sun_map;
uniform sampler2DShadow u_lamp_map;
uniform sampler2D u_depth;
uniform mat4 u_sun[4];
uniform float u_sun_pixel[4];
uniform int u_sun_maps;
uniform float u_lamp_wide;
uniform mat4 u_view_proj;
uniform vec2 u_flat;
uniform int u_corners;
uniform float u_corner_reach;

// How much of 25 places around `uv`, `by` apart, is nearer to the light than
// what is in the map.
float lit(sampler2DShadow map, vec2 uv, float depth, vec2 by) {
    float sum = 0.0;
    for (int y = -2; y <= 2; y++) {
        for (int x = -2; x <= 2; x++) {
            sum += texture(map, vec3(uv + vec2(float(x), float(y)) * by, depth));
        }
    }
    return sum / 25.0;
}

// A point is looked up a little off its surface: by as much as a pixel of the
// map and its edge cover of it.
float off_surface(float pixel, float facing) {
    return 0.004 + pixel * 2.6 * sqrt(max(0.0, 1.0 - facing * facing));
}

float sun_part(vec3 p, vec3 n, float facing) {
    vec2 one = 1.0 / vec2(textureSize(u_sun_map, 0));
    for (int i = 0; i < u_sun_maps; i++) {
        vec3 s = (u_sun[i] * vec4(p + n * off_surface(u_sun_pixel[i], facing), 1.0)).xyz;
        if (max(abs(s.x), abs(s.y)) < 1.0 - 14.0 * one.x) {
            vec2 tile = vec2(float(i % 2), float(i / 2));
            // About as soft in every map, in metres, as far as its pixels allow.
            float soft = clamp(0.018 / u_sun_pixel[i], 0.55, 1.0);
            return lit(u_sun_map, (s.xy * 0.5 + 0.5 + tile) * 0.5, s.z * 0.5 + 0.5, one * soft);
        }
    }
    return 1.0;
}

float lamp_part(int lamp, vec3 p, vec3 n, vec4 at, float facing) {
    vec2 size = vec2(textureSize(u_lamp_map, 0));
    float tile_size = size.x / LAMP_COLUMNS;
    vec3 v = p - at.xyz;
    vec3 a = abs(v);
    float along = max(a.x, max(a.y, a.z));
    v += n * off_surface(2.0 * along * u_lamp_wide / tile_size, facing);
    a = abs(v);
    int side;
    vec2 uv;
    if (a.x >= a.y && a.x >= a.z) { side = v.x > 0.0 ? 0 : 1; uv = v.yz; along = a.x; }
    else if (a.y >= a.z) { side = v.y > 0.0 ? 2 : 3; uv = v.xz; along = a.y; }
    else { side = v.z > 0.0 ? 4 : 5; uv = v.xy; along = a.z; }
    if (along <= LAMP_NEAR) return 1.0;
    float reach = max(at.w, LAMP_NEAR * 2.0);
    float depth = (reach + LAMP_NEAR - 2.0 * reach * LAMP_NEAR / along) / (reach - LAMP_NEAR);
    int k = lamp * 6 + side;
    vec2 tile = vec2(float(k % int(LAMP_COLUMNS)), float(k / int(LAMP_COLUMNS)));
    uv = (tile + uv / (along * u_lamp_wide) * 0.5 + 0.5) / vec2(LAMP_COLUMNS, LAMP_ROWS);
    return lit(u_lamp_map, uv, depth * 0.5 + 0.5, 0.9 / size);
}

// How open it is around a point: 1 on a plane, less in corners and where
// things stand. Asks the picture's own depth at places around the point.
float open_part(vec3 p, vec3 n, vec2 pixel) {
    if (u_corners == 0) return 1.0;
    float away = length(p - u_camera);
    float fade = 1.0 - smoothstep(40.0, 80.0, away);
    if (fade <= 0.0) return 1.0;
    vec3 side = normalize(abs(n.z) < 0.9 ? cross(n, vec3(0.0, 0.0, 1.0)) : cross(n, vec3(1.0, 0.0, 0.0)));
    vec3 up = cross(side, n);
    // Another turn for each pixel, so that no pattern shows: for a picture, of
    // which four pixels become one, the same four everywhere.
    float turn = u_corners > 16 ? (mod(floor(pixel.x), 2.0) + 2.0 * mod(floor(pixel.y), 2.0)) * 1.5707963 * 0.25 + 0.3 : fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715)))) * 6.2831853;
    float closed = 0.0;
    vec3 from = p + n * (0.006 + away * 0.0015);
    for (int i = 0; i < u_corners; i++) {
        float part = (float(i) + 0.5) / float(u_corners);
        float round = float(i) * 2.3999632 + turn;
        float flat_part = sqrt(part);
        vec3 to = (side * cos(round) + up * sin(round)) * flat_part + n * sqrt(1.0 - part);
        // Nearer places are asked more often than far ones.
        float far = fract(float(i) * 0.618034 + turn * 0.159155);
        far = u_corner_reach * (0.05 + 0.95 * far * far);
        vec4 q = u_view_proj * vec4(from + to * far, 1.0);
        if (q.w <= 0.0) continue;
        vec2 uv = q.xy / q.w * 0.5 + 0.5;
        if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) continue;
        float seen = u_flat.y / (textureLod(u_depth, uv, 0.0).r * 2.0 - 1.0 + u_flat.x);
        float before = q.w - seen;
        // What is far in front is something else, not a corner.
        if (before > 0.004 + away * 0.001) closed += 1.0 - smoothstep(u_corner_reach * 0.6, u_corner_reach * 1.6, before);
    }
    return 1.0 - 0.85 * fade * closed / float(u_corners);
}
#endif
"#;

/// Draws how far from a light things are. What the view cuts or hides casts no
/// shadow, and neither does what is inside the lamp's own body.
pub const CAST_VS: &str = r#"
IN vec3 a_pos;
IN vec3 a_normal;
IN vec2 a_uv;
uniform mat4 u_mvp;
uniform mat4 u_model;
uniform mat4 u_normal_mat;
OUT vec3 v_world;
OUT vec3 v_normal;
OUT vec2 v_uv;
void main() {
    v_world = (u_model * vec4(a_pos, 1.0)).xyz;
    v_normal = (u_normal_mat * vec4(a_normal, 0.0)).xyz;
    v_uv = a_uv;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

pub const CAST_FS: &str = r#"
IN vec3 v_world;
IN vec3 v_normal;
IN vec2 v_uv;
uniform vec4 u_clip;
uniform vec3 u_hole;
uniform vec3 u_box_lo;
uniform vec3 u_box_hi;
uniform vec3 u_hide;
uniform sampler2D u_tex;
uniform float u_cut;
uniform vec3 u_body;
uniform vec2 u_body_turn;
uniform vec3 u_body_half;
void main() {
    if (dot(u_clip, vec4(v_world, 1.0)) > 0.0) discard;
    if (distance(v_world.xy, u_hole.xy) < u_hole.z) discard;
    if (any(lessThan(v_world, u_box_lo)) || any(greaterThan(v_world, u_box_hi))) discard;
    vec3 b = v_world - u_body;
    b = abs(vec3(b.x * u_body_turn.x + b.y * u_body_turn.y, b.y * u_body_turn.x - b.x * u_body_turn.y, b.z));
    if (all(lessThan(b, u_body_half))) discard;
    if (dot(v_normal, v_normal) > 1e-8) {
        float up = normalize(v_normal).z;
        if (up > 0.7071) { if (u_hide.y > 0.5) discard; }
        else if (up < -0.7071) { if (u_hide.z > 0.5) discard; }
        else if (u_hide.x > 0.5) discard;
    } else {
        // Which side of it is meant is not known from here.
        float up = abs(FACING(v_world).z);
        if (up > 0.7071 ? u_hide.y + u_hide.z > 0.5 : u_hide.x > 0.5) discard;
    }
    if (u_cut > 0.5 && TEX(u_tex, v_uv).a * (1.0 + 0.3 * LEVEL(u_tex, v_uv)) < 0.4) discard;
    out_color = vec4(1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    fn basis(c: &Camera, aspect: f32) -> [Vec3; 3] {
        let t = (c.fov_y.to_radians() * 0.5).tan();
        [c.forward(), c.right() * (t * aspect), c.up() * t]
    }

    #[test]
    fn every_place_in_view_is_in_a_map_of_the_sun() {
        for (pitch, fov, near, far) in [(-20.0, 60.0, 0.0, 250.0), (-80.0, 100.0, 0.0, 12.0), (0.0, 22.0, 9.0, 15.0), (-5.0, 60.0, 30.0, 900.0)] {
            let c = Camera { position: Vec3::new(13.0, -7.0, 5.0), heading: 37.0, pitch, fov_y: fov, ..Camera::default() };
            let b = basis(&c, 1.6);
            let sun = Vec3::new(0.35, -0.55, 0.76).normalized();
            let maps = sun_maps(c.position, &b, near, far, sun, 1536);
            assert!(maps.windows(2).all(|w| w[0].pixel < w[1].pixel), "{maps:?}");
            for d in [near.max(0.2), near + (far.min(290.0) - near) * 0.3, far.min(290.0)] {
                for (x, y) in [(0.0, 0.0), (-1.0, -1.0), (1.0, 1.0), (1.0, -1.0)] {
                    let p = c.position + (b[0] + b[1] * x + b[2] * y) * d;
                    let inside = |m: &SunMap| m.view_proj.mul_vec4([p.x, p.y, p.z, 1.0])[..3].iter().all(|v| v.abs() <= 1.0);
                    assert!(maps.iter().any(inside), "{d} {x} {y}: {:?}", maps.map(|m| m.view_proj.transform_point(p)));
                }
            }
            // What is towards the sun is nearer, by metres and not by the map.
            let m = maps[0].view_proj;
            let at = c.position + b[0] * near.max(1.0);
            assert!(m.transform_point(at + sun * 2.0).z < m.transform_point(at).z);
            assert!(m.transform_point(at + sun * 400.0).z > -1.0, "a tower far towards the sun still casts");
        }
    }

    #[test]
    fn a_small_step_of_the_camera_moves_the_maps_by_whole_pixels() {
        let c = Camera::default();
        let sun = Vec3::new(0.3, 0.2, 0.9).normalized();
        let at = |p: Vec3| sun_maps(p, &basis(&c, 1.5), 0.0, 100.0, sun, 1024)[1].view_proj.transform_point(Vec3::new(1.0, 2.0, 3.0));
        let (a, b) = (at(c.position), at(c.position + Vec3::new(0.123, 0.0456, 0.01)));
        for d in [(a.x - b.x) * 512.0, (a.y - b.y) * 512.0] {
            assert!((d - d.round()).abs() < 0.02, "{d}");
        }
    }

    #[test]
    fn each_place_around_a_lamp_is_in_one_of_its_maps() {
        let lamp = Lamp { at: Vec3::new(2.0, 1.0, 2.5), color: [1.0; 3], reach: 7.0, body: None };
        let maps = lamp_maps(&lamp, 256);
        for k in 0..200 {
            let (a, z) = (k as f32 * 2.4, 1.0 - 2.0 * (k as f32 + 0.5) / 200.0);
            let r = (1.0 - z * z).sqrt();
            let v = Vec3::new(a.cos() * r, a.sin() * r, z) * (0.2 + k as f32 * 0.03);
            let abs = [v.x.abs(), v.y.abs(), v.z.abs()];
            let side = if abs[0] >= abs[1] && abs[0] >= abs[2] {
                usize::from(v.x < 0.0)
            } else if abs[1] >= abs[2] {
                2 + usize::from(v.y < 0.0)
            } else {
                4 + usize::from(v.z < 0.0)
            };
            let p = lamp.at + v;
            let q = maps[side].mul_vec4([p.x, p.y, p.z, 1.0]);
            assert!(q[3] > 0.0 && q[0].abs() <= q[3] && q[1].abs() <= q[3] && q[2].abs() <= q[3], "{v:?}: {q:?}");
            // The shader's own way to the same place.
            let along = abs[0].max(abs[1]).max(abs[2]);
            let uv = [[v.y, v.z], [v.x, v.z], [v.x, v.y]][side / 2];
            let want = uv.map(|c| c / (along * lamp_reach(256)));
            assert!((q[0] / q[3] - want[0]).abs() < 1e-3 && (q[1] / q[3] - want[1]).abs() < 1e-3);
            let depth = (lamp.reach + LAMP_NEAR - 2.0 * lamp.reach * LAMP_NEAR / along) / (lamp.reach - LAMP_NEAR);
            assert!((q[2] / q[3] - depth).abs() < 1e-3, "{} {depth}", q[2] / q[3]);
        }
        assert_eq!((lamp_tile(0), lamp_tile(13), lamp_tile(95)), ([0, 0], [1, 1], [11, 7]));
        for said in [format!("LAMP_COLUMNS {LAMP_COLUMNS}.0\n"), format!("LAMP_ROWS {LAMP_ROWS}.0\n"), format!("LAMP_NEAR {LAMP_NEAR}\n")] {
            assert!(DEFINE.contains(&said), "the shader says otherwise than {said}");
        }
    }
}

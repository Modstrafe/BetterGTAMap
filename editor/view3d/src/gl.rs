//! The GL side: shaders, buffers and the draw calls of one frame. Created on
//! the first paint, freed by [`Renderer::destroy`].
//!
//! State contract with egui_glow (see `Painter::paint_primitives` and
//! `prepare_painting` in egui_glow 0.38): after a callback egui itself sets
//! again scissor test on, cull face off, depth test off, colour mask, blend
//! on with its blend functions, the viewport, its program, texture unit 0,
//! its vertex array and element buffer. It does not touch the depth mask,
//! depth function, polygon offset, the array buffer binding or the vertex
//! array of other code, so [`Renderer::paint`] puts those back itself.

#![allow(unsafe_code)]

use crate::cache::MeshCache;
use crate::frame::{FrameData, LineDepth, GRID_HALF, GRID_MAJOR, MAJOR_FADE, MINOR_FADE};
use crate::math::{Mat4, Vec3};
use crate::mesh::{self, f32_bytes, line_floats, u32_bytes};
use crate::scene::{Material, MeshId, Shine, Surface, TextureData, TextureFormat, Wires};
use crate::shadow::{self, Quality, SunMap, LAMP_COLUMNS, LAMP_ROWS, SUN_MAPS};
use crate::style::Body;
use egui::Color32;
use egui_glow::ShaderVersion;
use glow::HasContext as _;
use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

const SOLID_VS: &str = r#"
IN vec3 a_pos;
IN vec3 a_normal;
IN vec3 a_tint;
IN vec2 a_uv;
IN vec3 a_layers;
uniform mat4 u_mvp;
uniform mat4 u_model;
uniform mat4 u_normal_mat;
OUT vec3 v_world;
OUT vec3 v_normal;
OUT vec3 v_tint;
OUT vec2 v_uv;
OUT vec3 v_layers;
void main() {
    v_layers = a_layers;
    v_world = (u_model * vec4(a_pos, 1.0)).xyz;
    v_normal = (u_normal_mat * vec4(a_normal, 0.0)).xyz;
    v_tint = a_tint;
    v_uv = a_uv;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const SOLID_FS: &str = r#"
IN vec3 v_world;
IN vec3 v_normal;
IN vec3 v_tint;
IN vec2 v_uv;
IN vec3 v_layers;
uniform vec4 u_color;
uniform vec3 u_camera;
uniform vec3 u_light;
uniform float u_ambient;
uniform vec3 u_light_color;
uniform vec2 u_fog;
uniform vec3 u_fog_color;
uniform vec4 u_clip;
uniform vec3 u_hole;
uniform vec3 u_box_lo;
uniform vec3 u_box_hi;
uniform vec3 u_hide;
uniform float u_walk;
uniform sampler2D u_tex;
uniform sampler2D u_tex1;
uniform sampler2D u_tex2;
uniform sampler2D u_tex3;
uniform float u_textured;
uniform int u_lamps;
uniform vec4 u_lamp[16];
uniform vec3 u_lamp_color[16];
uniform float u_shiny;
uniform vec3 u_shine;
uniform vec4 u_turn;
uniform float u_bumpy;
uniform sampler2D u_bumps;
uniform float u_worn_on;
uniform sampler2D u_worn;
uniform vec4 u_glow;
uniform sampler2D u_glow_map;
uniform vec3 u_sky;
uniform vec3 u_ground;
//SHADOWS

// What a surface of this roughness throws from a light at `l` to the eye at `v`.
vec3 glint(vec3 n, vec3 v, vec3 l, float rough, vec3 straight) {
    vec3 h = normalize(v + l);
    float nl = max(dot(n, l), 0.0);
    float nv = max(dot(n, v), 0.001);
    float nh = max(dot(n, h), 0.0);
    float a = rough * rough;
    float a2 = a * a;
    float d = nh * nh * (a2 - 1.0) + 1.0;
    float k = (rough + 1.0) * (rough + 1.0) / 8.0;
    float seen = 1.0 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k) * 4.0);
    vec3 part = straight + (1.0 - straight) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    return part * min(a2 / (d * d) * seen * nl, 8.0);
}

// What stands around: the sky, the horizon and the ground, the duller the less sharp.
vec3 around(vec3 to, float rough) {
    float soft = 0.06 + rough * 0.9;
    vec3 c = mix(u_fog_color, u_sky, smoothstep(0.0, 0.5 + soft, to.z));
    c = mix(u_ground, c, smoothstep(-soft, soft * 0.5, to.z));
    return pow(c, vec3(2.2));
}

vec3 mirrored(vec3 n, vec3 v, float rough, vec3 straight) {
    float edge = pow(1.0 - max(dot(n, v), 0.0), 5.0);
    return around(reflect(-v, n), rough) * (straight + (max(vec3(1.0 - rough), straight) - straight) * edge);
}

void main() {
    if (dot(u_clip, vec4(v_world, 1.0)) > 0.0) discard;
    if (distance(v_world.xy, u_hole.xy) < u_hole.z) discard;
    if (any(lessThan(v_world, u_box_lo)) || any(greaterThan(v_world, u_box_hi))) discard;
    vec3 n = dot(v_normal, v_normal) > 1e-8 ? normalize(v_normal) : FACING(v_world);
    // What to leave out, by the way it faces: upright, up, down.
    float up = n.z;
    if (up > 0.7071) { if (u_hide.y > 0.5) discard; }
    else if (up < -0.7071) { if (u_hide.z > 0.5) discard; }
    else if (u_hide.x > 0.5) discard;
    // Light the side that faces the camera, whatever the winding.
    if (dot(n, u_camera - v_world) < 0.0) { n = -n; }
#ifdef SLOPES
    if (u_bumpy > 0.5) {
        // Which way the texture runs on the surface, from how both change here.
        vec3 px = dFdx(v_world), py = dFdy(v_world);
        vec2 ux = dFdx(v_uv), uy = dFdy(v_uv);
        vec3 qx = cross(py, n), qy = cross(n, px);
        vec3 right = qx * ux.x + qy * uy.x;
        vec3 high = qx * ux.y + qy * uy.y;
        float size = inversesqrt(max(max(dot(right, right), dot(high, high)), 1e-20));
        vec2 lean = TEX(u_bumps, v_uv).rg * 2.0 - 1.0;
        n = normalize(right * size * lean.x - high * size * lean.y + n * sqrt(max(0.05, 1.0 - dot(lean, lean))));
    }
#endif
    float diffuse = max(dot(n, u_light), 0.0);
    float sun = diffuse > 0.0 ? 1.0 : 0.0;
    float open = 1.0;
    vec3 shine = u_shine;
    // How much of the light from all around gets here, and what glows by itself.
    float shade = 1.0;
    vec3 glow = u_glow.rgb;
#ifdef SLOPES
    if (u_worn_on > 0.5) {
        vec3 w = TEX(u_worn, v_uv).rgb;
        shade = w.r;
        shine.x = clamp(shine.x * w.g, 0.04, 1.0);
        shine.y *= w.b;
    }
    if (u_glow.a > 0.5) { glow *= pow(TEX(u_glow_map, v_uv).rgb, vec3(2.2)); }
#endif
    // Diffuse texture (sRGB) modulates the colour when one is bound. 1: its
    // alpha is not looked at; 2: it cuts holes; 3: it is how solid this is;
    // 4: ground, of four textures by their share.
    vec3 albedo = u_color.rgb * v_tint;
    float solid = u_color.a;
    if (u_textured > 0.5) {
        vec4 t = TEX(u_tex, v_uv);
        if (u_textured > 3.5) {
            vec3 w = v_layers;
            t = t * w.x + TEX(u_tex1, v_uv) * w.y + TEX(u_tex2, v_uv) * w.z + TEX(u_tex3, v_uv) * max(0.0, 1.0 - w.x - w.y - w.z);
        }
        else if (u_textured > 2.5) { solid *= t.a; }
        else if (u_textured > 1.5) {
            // Smaller levels average leaves with the holes between them: without
            // this a tree loses its leaves with distance.
            if (t.a * (1.0 + 0.3 * LEVEL(u_tex, v_uv)) < 0.4) discard;
        }
        albedo *= t.rgb;
    }
    if (up >= u_walk) { albedo = mix(albedo, vec3(0.25, 0.85, 0.40), 0.65); }
    vec3 lin = pow(albedo, vec3(2.2));
#ifdef SHADOWS
    if (diffuse > 0.0 && u_sun_maps > 0) { sun = sun_part(v_world, n, diffuse); diffuse *= sun; }
    open = open_part(v_world, n, gl_FragCoord.xy) * shade;
    // The sky is above: without the sun walls, floor and ceiling still differ.
    float sky = u_ambient * (0.94 + 0.08 * n.z + 0.05 * n.x - 0.03 * n.y) * open;
    vec3 light = u_light_color * (sky + (1.0 - u_ambient) * diffuse);
#else
    open = shade;
    vec3 light = u_light_color * (u_ambient * shade + (1.0 - u_ambient) * diffuse);
#endif
    // What it throws back: the sun, all around it, and below the lamps.
    vec3 v = normalize(u_camera - v_world);
    vec3 back = vec3(0.0);
    vec3 straight = vec3(0.04);
    if (u_shiny > 0.5) {
        float side = 1.0 - max(dot(n, v), 0.0);
        lin = mix(lin, pow(u_turn.rgb, vec3(2.2)), u_turn.a * side * side);
        straight = mix(straight, lin, shine.y);
        lin *= 1.0 - shine.y;
        vec3 sunlight = u_light_color * (1.0 - u_ambient) * sun;
        back = glint(n, v, u_light, shine.x, straight) * sunlight + mirrored(n, v, shine.x, straight) * open;
        back += shine.z * (glint(n, v, u_light, 0.12, vec3(0.04)) * sunlight + mirrored(n, v, 0.04, vec3(0.04)) * open);
    }
    for (int i = 0; i < 16; i++) {
        if (i >= u_lamps) break;
        vec3 to = u_lamp[i].xyz - v_world;
        float far = length(to);
        float part = max(0.0, 1.0 - far / u_lamp[i].w);
        if (part <= 0.0) continue;
        float facing = max(dot(n, to / max(far, 0.001)), 0.0);
#ifdef SHADOWS
        float arrives = lamp_part(i, v_world, n, u_lamp[i], facing);
#else
        float arrives = 1.0;
#endif
        // A little on what faces away: light that comes back from the room.
        light += u_lamp_color[i] * part * part * arrives * (0.2 + 0.8 * facing);
        if (u_shiny > 0.5 && facing > 0.0) {
            vec3 l = to / max(far, 0.001);
            back += u_lamp_color[i] * part * part * arrives * (glint(n, v, l, shine.x, straight) + shine.z * glint(n, v, l, 0.12, vec3(0.04)));
        }
    }
    vec3 c = min(pow(lin * light + back + glow, vec3(1.0 / 2.2)), vec3(1.0));
    // Far away, fade into the horizon.
    if (u_fog.y > 0.0) {
        c = mix(c, u_fog_color, smoothstep(u_fog.x, u_fog.y, length(v_world - u_camera)));
    }
    out_color = vec4(c * solid, solid);
}
"#;

const LINE_VS: &str = r#"
IN vec3 a_pos;
IN vec4 a_color;
uniform mat4 u_mvp;
uniform mat4 u_model;
OUT vec4 v_color;
OUT vec3 v_world;
void main() {
    v_color = a_color;
    v_world = (u_model * vec4(a_pos, 1.0)).xyz;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const LINE_FS: &str = r#"
IN vec4 v_color;
IN vec3 v_world;
uniform vec3 u_camera;
uniform vec2 u_fade;
void main() {
    float a = v_color.a;
    if (u_fade.y > 0.0) {
        a *= 1.0 - smoothstep(u_fade.x, u_fade.y, length(v_world - u_camera));
    }
    out_color = vec4(v_color.rgb * a, a);
}
"#;

const SKY_VS: &str = r#"
IN vec2 a_pos;
OUT vec2 v_ndc;
void main() {
    v_ndc = a_pos;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const SKY_FS: &str = r#"
IN vec2 v_ndc;
uniform vec3 u_forward;
uniform vec3 u_right;
uniform vec3 u_up;
uniform vec3 u_sky;
uniform vec3 u_horizon;
uniform vec3 u_ground;
void main() {
    float z = normalize(u_forward + u_right * v_ndc.x + u_up * v_ndc.y).z;
    vec3 c = z >= 0.0
        ? mix(u_horizon, u_sky, sqrt(clamp(z, 0.0, 1.0)))
        : mix(u_horizon, u_ground, clamp(-z * 6.0, 0.0, 1.0));
    out_color = vec4(c, 1.0);
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Vertex,
    Fragment,
}

/// The lines put in front of a shader: `#version` as egui_glow picks it for
/// this context, precision for GLES, and `IN` / `OUT` / `out_color` mapped to
/// the old (`attribute`, `varying`, `gl_FragColor`) or new (`in`, `out`)
/// interface.
pub fn shader_header(v: ShaderVersion, stage: Stage) -> String {
    let mut s = v.version_declaration().to_owned();
    if v.is_embedded() {
        s.push_str(match stage {
            Stage::Vertex => "precision highp float;\n",
            Stage::Fragment => "#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n",
        });
    }
    s.push_str(match (stage, v.is_new_shader_interface()) {
        (Stage::Vertex, true) => "#define IN in\n#define OUT out\n",
        (Stage::Vertex, false) => "#define IN attribute\n#define OUT varying\n",
        (Stage::Fragment, true) => "#define IN in\nout vec4 out_color;\n",
        (Stage::Fragment, false) => "#define IN varying\n#define out_color gl_FragColor\n",
    });
    // Texture sampling function name differs between the old and new interfaces.
    s.push_str(if v.is_new_shader_interface() { "#define TEX texture\n" } else { "#define TEX texture2D\n" });
    if stage == Stage::Fragment {
        // Which of a texture's levels is shown at `uv`; 0 where that cannot be told.
        s.push_str(if v.is_new_shader_interface() {
            "float texture_level(sampler2D t, vec2 uv) {\n    vec2 p = uv * vec2(textureSize(t, 0));\n    vec2 a = dFdx(p), b = dFdy(p);\n    return max(0.0, 0.5 * log2(max(max(dot(a, a), dot(b, b)), 1e-8)));\n}\n#define LEVEL texture_level\n"
        } else {
            "#define LEVEL(t, uv) 0.0\n"
        });
        // The way a surface faces whose mesh does not say: towards the camera.
        s.push_str(if v.is_new_shader_interface() {
            "#define FACING(p) normalize(cross(dFdx(p), dFdy(p)))\n#define SLOPES\n"
        } else {
            "#define FACING(p) vec3(0.0, 0.0, 1.0)\n"
        });
    }
    s
}

struct Program {
    program: glow::Program,
    uniforms: Vec<(&'static str, Option<glow::UniformLocation>)>,
}

impl Program {
    unsafe fn new(gl: &glow::Context, version: ShaderVersion, vs: &str, fs: &str, attribs: &[&str], uniforms: &[&'static str]) -> Result<Program, String> {
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, stage, src) in [(glow::VERTEX_SHADER, Stage::Vertex, vs), (glow::FRAGMENT_SHADER, Stage::Fragment, fs)] {
                let sh = gl.create_shader(kind)?;
                gl.shader_source(sh, &format!("{}{}", shader_header(version, stage), src));
                gl.compile_shader(sh);
                if !gl.get_shader_compile_status(sh) {
                    let log = gl.get_shader_info_log(sh);
                    gl.delete_shader(sh);
                    for s in shaders {
                        gl.delete_shader(s);
                    }
                    gl.delete_program(program);
                    return Err(format!("{stage:?} shader: {log}"));
                }
                gl.attach_shader(program, sh);
                shaders.push(sh);
            }
            for (i, name) in attribs.iter().enumerate() {
                gl.bind_attrib_location(program, i as u32, name);
            }
            gl.link_program(program);
            let ok = gl.get_program_link_status(program);
            let log = if ok { String::new() } else { gl.get_program_info_log(program) };
            for s in shaders {
                gl.detach_shader(program, s);
                gl.delete_shader(s);
            }
            if !ok {
                gl.delete_program(program);
                return Err(format!("link: {log}"));
            }
            let uniforms = uniforms.iter().map(|&n| (n, gl.get_uniform_location(program, n))).collect();
            Ok(Program { program, uniforms })
        }
    }

    fn loc(&self, name: &str) -> Option<&glow::UniformLocation> {
        self.uniforms.iter().find(|(n, _)| *n == name).and_then(|(_, l)| l.as_ref())
    }

    unsafe fn mat4(&self, gl: &glow::Context, name: &str, m: &Mat4) {
        unsafe { gl.uniform_matrix_4_f32_slice(self.loc(name), false, &m.to_cols_array()) };
    }

    unsafe fn vec3(&self, gl: &glow::Context, name: &str, v: [f32; 3]) {
        unsafe { gl.uniform_3_f32(self.loc(name), v[0], v[1], v[2]) };
    }
}

/// An uploaded texture, shared by the meshes that use it.
struct GpuTexture {
    texture: glow::Texture,
}

/// What the GPU is to be told about a block format, and the extensions any one
/// of which brings it.
fn block_format(f: TextureFormat) -> Option<(u32, &'static [&'static str])> {
    const S3TC: &[&str] = &["GL_EXT_texture_compression_s3tc", "WEBGL_compressed_texture_s3tc"];
    const BPTC: &[&str] = &["GL_ARB_texture_compression_bptc", "GL_EXT_texture_compression_bptc"];
    const RGTC: &[&str] = &["GL_ARB_texture_compression_rgtc", "GL_EXT_texture_compression_rgtc"];
    match f {
        TextureFormat::Rgba8 => None,
        TextureFormat::Bc1 => Some((glow::COMPRESSED_RGBA_S3TC_DXT1_EXT, S3TC)),
        TextureFormat::Bc2 => Some((glow::COMPRESSED_RGBA_S3TC_DXT3_EXT, S3TC)),
        TextureFormat::Bc3 => Some((glow::COMPRESSED_RGBA_S3TC_DXT5_EXT, S3TC)),
        TextureFormat::Bc7 => Some((glow::COMPRESSED_RGBA_BPTC_UNORM, BPTC)),
        TextureFormat::Bc5 => Some((glow::COMPRESSED_RG_RGTC2, RGTC)),
    }
}

impl GpuTexture {
    /// The colours go up as they are, not as sRGB: the shader does that step.
    unsafe fn new(gl: &glow::Context, tex: &TextureData) -> Result<GpuTexture, String> {
        tex.validate()?;
        let modern = gl.version().major >= 3;
        let format = block_format(tex.format);
        if let Some((_, any)) = format {
            let since = match tex.format {
                TextureFormat::Bc5 => (3, 0),
                TextureFormat::Bc7 => (4, 2),
                _ => (u32::MAX, 0),
            };
            let core = !gl.version().is_embedded && (gl.version().major, gl.version().minor) >= since;
            if !core && !any.iter().any(|e| gl.supported_extensions().contains(*e)) {
                return Err(format!("this graphics driver has no {:?} textures", tex.format));
            }
        }
        unsafe {
            let t = gl.create_texture()?;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            for (l, (w, h, at)) in tex.level_ranges().into_iter().enumerate() {
                let (l, w, h, data) = (l as i32, w as i32, h as i32, &tex.data[at]);
                match format {
                    Some((f, _)) => gl.compressed_tex_image_2d(glow::TEXTURE_2D, l, f as i32, w, h, 0, data.len() as i32, data),
                    None => gl.tex_image_2d(
                        glow::TEXTURE_2D,
                        l,
                        glow::RGBA as i32,
                        w,
                        h,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(data)),
                    ),
                }
            }
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
            // Smaller copies for far away: those that came with it, or made here
            // where this context can make them of any size. Without them distant
            // textures shimmer.
            let mips = if tex.levels > 1 {
                if modern {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, tex.levels as i32 - 1);
                }
                modern
            } else {
                if modern && format.is_none() {
                    gl.generate_mipmap(glow::TEXTURE_2D);
                }
                modern && format.is_none()
            };
            let min = if mips { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR };
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(GpuTexture { texture: t })
        }
    }
}

/// The textures on the GPU by the data they were made from. The data is held
/// weakly: that keeps its address from being given to another texture.
#[derive(Default)]
struct Textures {
    by_data: HashMap<usize, (Weak<TextureData>, Weak<GpuTexture>)>,
    /// Why the last one that could not be uploaded was not.
    error: Option<String>,
}

impl Textures {
    fn get(&mut self, gl: &glow::Context, data: &Arc<TextureData>) -> Option<Arc<GpuTexture>> {
        let key = Arc::as_ptr(data) as usize;
        if let Some(t) = self.by_data.get(&key).and_then(|(_, t)| t.upgrade()) {
            return Some(t);
        }
        match unsafe { GpuTexture::new(gl, data) } {
            Ok(t) => {
                let t = Arc::new(t);
                self.by_data.insert(key, (Arc::downgrade(data), Arc::downgrade(&t)));
                Some(t)
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    /// Forgets those no mesh uses any more.
    fn tidy(&mut self) {
        self.by_data.retain(|_, (_, t)| t.strong_count() > 0);
    }
}

/// A mesh's normal map, how worn it is, and what of it glows.
type Maps = [Option<Arc<GpuTexture>>; 3];

/// One uploaded triangle mesh, optionally with a diffuse texture. A textured
/// mesh uses the 11-float layout (adds `a_uv` at offset 36) and binds its
/// texture when drawn; a plain mesh uses the 9-float layout and `u_textured` 0.
///
/// Its vertices and indices lie in a [`Page`] together with other meshes':
/// switching the vertex array costs the driver far more than drawing does.
pub struct GpuMesh {
    page: Arc<Page>,
    verts: Range<usize>,
    indices: Range<usize>,
    tex: Option<Arc<GpuTexture>>,
    /// The second, third and fourth texture of ground.
    more: Option<[Arc<GpuTexture>; 3]>,
    maps: Maps,
    /// In the mesh's own frame, for leaving out what is not in view.
    bounds: ([f32; 3], [f32; 3]),
}

impl GpuMesh {
    /// `gl` must be the context that made it. A page goes with its last mesh.
    unsafe fn destroy(self, gl: &glow::Context) {
        let GpuMesh { page, verts, indices, tex, more, maps, .. } = self;
        let empty = {
            let mut room = page.room.lock().unwrap_or_else(PoisonError::into_inner);
            room.verts.give(verts);
            room.indices.give(indices);
            room.verts.is_empty()
        };
        unsafe {
            if empty {
                gl.delete_vertex_array(page.vao);
                gl.delete_buffer(page.vbo);
                gl.delete_buffer(page.ibo);
            }
            // With the last mesh that uses it.
            for t in tex.into_iter().chain(more.into_iter().flatten()).chain(maps.into_iter().flatten()) {
                if let Some(t) = Arc::into_inner(t) {
                    gl.delete_texture(t.texture);
                }
            }
        }
    }

    /// Deletes the GL objects; `gl` must be the context that made them.
    pub fn free(self, gl: &glow::Context) {
        unsafe { self.destroy(gl) };
    }
}

/// One vertex array with buffers that many meshes of one layout share.
struct Page {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ibo: glow::Buffer,
    /// Floats per vertex.
    layout: usize,
    room: Mutex<Room>,
}

struct Room {
    verts: Space,
    indices: Space,
}

/// Vertices of a page: the first is small, so that a small scene stays small.
const PAGE_MIN: usize = 1 << 14;
const PAGE_MAX: usize = 1 << 20;
/// Indices for each vertex of a page; the game's models need 3 to 5.
const PAGE_INDICES: usize = 4;

/// The pages in use. The meshes own them.
#[derive(Default)]
struct Pages(Vec<Weak<Page>>);

impl Pages {
    unsafe fn upload(&mut self, gl: &glow::Context, floats: &[f32], indices: &[u32], layout: usize, tex: Option<Arc<GpuTexture>>) -> Result<GpuMesh, String> {
        let count = floats.len() / layout;
        self.0.retain(|p| p.strong_count() > 0);
        let mut vertices = 0;
        let mut found = None;
        // The newest has the most room.
        for page in self.0.iter().rev().filter_map(Weak::upgrade).filter(|p| p.layout == layout) {
            let mut room = page.room.lock().unwrap_or_else(PoisonError::into_inner);
            vertices += room.verts.size;
            if let Some(v) = room.verts.take(count) {
                if let Some(i) = room.indices.take(indices.len()) {
                    drop(room);
                    found = Some((page, v, i));
                    break;
                }
                room.verts.give(v);
            }
        }
        let (page, verts, places) = match found {
            Some(f) => f,
            None => {
                let size = vertices.clamp(PAGE_MIN, PAGE_MAX).max(count);
                let mut room = Room { verts: Space::new(size), indices: Space::new((size * PAGE_INDICES).max(indices.len())) };
                let (v, i) = room.verts.take(count).zip(room.indices.take(indices.len())).ok_or("a new page is too small")?;
                let page = Arc::new(unsafe { Page::new(gl, layout, room)? });
                self.0.push(Arc::downgrade(&page));
                (page, v, i)
            }
        };
        // Counted from the start of the page: OpenGL ES 3.0 cannot add it itself.
        let first = verts.start as u32;
        let moved: Vec<u32> = indices.iter().map(|i| i + first).collect();
        unsafe {
            gl.bind_vertex_array(Some(page.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(page.vbo));
            gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, (verts.start * layout * 4) as i32, &f32_bytes(floats));
            gl.buffer_sub_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, (places.start * 4) as i32, &u32_bytes(&moved));
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
        let mut bounds = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for v in floats.chunks_exact(layout) {
            for k in 0..3 {
                bounds.0[k] = bounds.0[k].min(v[k]);
                bounds.1[k] = bounds.1[k].max(v[k]);
            }
        }
        Ok(GpuMesh { page, verts, indices: places, tex, more: None, maps: Maps::default(), bounds })
    }
}

impl Page {
    unsafe fn new(gl: &glow::Context, layout: usize, room: Room) -> Result<Page, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            let ibo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = (layout * 4) as i32;
            gl.buffer_data_size(glow::ARRAY_BUFFER, i32::try_from(room.verts.size * layout * 4).map_err(|_| "mesh too large")?, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 3, glow::FLOAT, false, stride, 24);
            if layout >= mesh::TEXTURED_FLOATS {
                gl.enable_vertex_attrib_array(3);
                gl.vertex_attrib_pointer_f32(3, 2, glow::FLOAT, false, stride, 36);
            }
            if layout >= mesh::LAYERED_FLOATS {
                gl.enable_vertex_attrib_array(4);
                gl.vertex_attrib_pointer_f32(4, 3, glow::UNSIGNED_BYTE, true, stride, 44);
            }
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
            gl.buffer_data_size(glow::ELEMENT_ARRAY_BUFFER, i32::try_from(room.indices.size * 4).map_err(|_| "mesh too large")?, glow::STATIC_DRAW);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            Ok(Page { vao, vbo, ibo, layout, room: Mutex::new(room) })
        }
    }
}

/// Which parts of a buffer are free: by start, never touching each other.
struct Space {
    size: usize,
    free: Vec<Range<usize>>,
}

impl Space {
    fn new(size: usize) -> Space {
        Space { size, free: std::iter::once(0..size).collect() }
    }

    /// The first place where `count` fit.
    fn take(&mut self, count: usize) -> Option<Range<usize>> {
        let k = self.free.iter().position(|f| f.len() >= count)?;
        let start = self.free[k].start;
        self.free[k].start += count;
        if self.free[k].is_empty() {
            self.free.remove(k);
        }
        Some(start..start + count)
    }

    fn give(&mut self, part: Range<usize>) {
        if part.is_empty() {
            return;
        }
        let k = self.free.partition_point(|f| f.start < part.start);
        self.free.insert(k, part);
        if k + 1 < self.free.len() && self.free[k].end == self.free[k + 1].start {
            self.free[k].end = self.free.remove(k + 1).end;
        }
        if k > 0 && self.free[k - 1].end == self.free[k].start {
            self.free[k - 1].end = self.free.remove(k).end;
        }
    }

    fn is_empty(&self) -> bool {
        self.free.first().is_some_and(|f| f.len() == self.size)
    }
}

/// A vertex array over one buffer of line vertices (`pos3 color4`).
struct LineBuffer {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
}

impl LineBuffer {
    unsafe fn new(gl: &glow::Context) -> Result<LineBuffer, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = 7 * 4;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, stride, 12);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            Ok(LineBuffer { vao, vbo })
        }
    }

    unsafe fn upload(&self, gl: &glow::Context, floats: &[f32], usage: u32) {
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &f32_bytes(floats), usage);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
        }
    }

    unsafe fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
        }
    }
}

const SOLID_ATTRIBS: [&str; 5] = ["a_pos", "a_normal", "a_tint", "a_uv", "a_layers"];
/// The last 11 are only in the program with shadows.
const SOLID_UNIFORMS: [&str; 46] = [
    "u_mvp",
    "u_model",
    "u_normal_mat",
    "u_color",
    "u_camera",
    "u_light",
    "u_ambient",
    "u_light_color",
    "u_fog",
    "u_fog_color",
    "u_clip",
    "u_hole",
    "u_box_lo",
    "u_box_hi",
    "u_hide",
    "u_walk",
    "u_tex",
    "u_tex1",
    "u_tex2",
    "u_tex3",
    "u_textured",
    "u_lamps",
    "u_lamp",
    "u_lamp_color",
    "u_shiny",
    "u_shine",
    "u_turn",
    "u_bumpy",
    "u_bumps",
    "u_worn_on",
    "u_worn",
    "u_glow",
    "u_glow_map",
    "u_sky",
    "u_ground",
    "u_sun_map",
    "u_lamp_map",
    "u_depth",
    "u_sun",
    "u_sun_pixel",
    "u_sun_maps",
    "u_lamp_wide",
    "u_view_proj",
    "u_flat",
    "u_corners",
    "u_corner_reach",
];
const CAST_UNIFORMS: [&str; 13] =
    ["u_mvp", "u_model", "u_normal_mat", "u_clip", "u_hole", "u_box_lo", "u_box_hi", "u_hide", "u_tex", "u_cut", "u_body", "u_body_turn", "u_body_half"];
/// Texture units of the maps; the ones before are for the surfaces.
const BUMP_UNIT: u32 = 4;
const SUN_UNIT: u32 = 5;
const LAMP_UNIT: u32 = 6;
const DEPTH_UNIT: u32 = 7;
const WORN_UNIT: u32 = 8;
const GLOW_UNIT: u32 = 9;
/// Where each of [`Maps`] is read from.
const MAP_UNITS: [u32; 3] = [BUMP_UNIT, WORN_UNIT, GLOW_UNIT];

/// A texture that holds how far things are, and what draws into it.
struct DepthMap {
    frame: glow::Framebuffer,
    texture: glow::Texture,
    size: [u32; 2],
}

impl DepthMap {
    /// `compare`: the shader asks whether something is nearer than a depth, and
    /// gets the mean of four pixels; else it gets the depth of one.
    unsafe fn new(gl: &glow::Context, size: [u32; 2], compare: bool) -> Result<DepthMap, String> {
        unsafe {
            let texture = gl.create_texture()?;
            let frame = gl.create_framebuffer().inspect_err(|_| gl.delete_texture(texture))?;
            let map = DepthMap { frame, texture, size };
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::DEPTH_COMPONENT24 as i32,
                size[0] as i32,
                size[1] as i32,
                0,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_INT,
                glow::PixelUnpackData::Slice(None),
            );
            let filter = if compare { glow::LINEAR } else { glow::NEAREST };
            let set = |what, v: u32| gl.tex_parameter_i32(glow::TEXTURE_2D, what, v as i32);
            set(glow::TEXTURE_MIN_FILTER, filter);
            set(glow::TEXTURE_MAG_FILTER, filter);
            set(glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE);
            set(glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE);
            if compare {
                set(glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE);
                set(glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(frame));
            gl.framebuffer_texture_2d(glow::DRAW_FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(texture), 0);
            gl.draw_buffers(&[glow::NONE]);
            match gl.check_framebuffer_status(glow::DRAW_FRAMEBUFFER) {
                glow::FRAMEBUFFER_COMPLETE => Ok(map),
                status => {
                    map.destroy(gl);
                    Err(format!("no shadows: a map of {} x {} is not possible (0x{status:x})", size[0], size[1]))
                }
            }
        }
    }

    unsafe fn destroy(self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.frame);
            gl.delete_texture(self.texture);
        }
    }
}

/// A map that is made when it is first needed, and again in another size.
#[derive(Default)]
struct Kept {
    map: Option<DepthMap>,
    /// What it was drawn from; 0: nothing yet.
    of: u64,
}

impl Kept {
    /// Ready to be drawn into, or `None` when what it holds is still right.
    unsafe fn want(&mut self, gl: &glow::Context, size: [u32; 2], compare: bool, of: u64) -> Result<Option<&DepthMap>, String> {
        if self.map.as_ref().is_none_or(|m| m.size != size) {
            self.of = 0;
            unsafe {
                if let Some(old) = self.map.take() {
                    old.destroy(gl);
                }
                self.map = Some(DepthMap::new(gl, size, compare)?);
            }
        }
        if of != 0 && self.of == of {
            return Ok(None);
        }
        self.of = of;
        Ok(self.map.as_ref())
    }
}

/// What draws with shadows. Made when they are first asked for.
struct Shading {
    solid: Program,
    hot: Hot,
    cast: Program,
    sun: Kept,
    lamps: Kept,
    view: Kept,
    sun_maps: [SunMap; SUN_MAPS],
    /// The longest side a texture may have.
    most: u32,
}

impl Shading {
    unsafe fn new(gl: &glow::Context, version: ShaderVersion) -> Result<Shading, String> {
        if !version.is_new_shader_interface() || gl.version().major < 3 {
            return Err("no shadows: this graphics driver is too old for them".into());
        }
        let fs = format!("{}{}", shadow::DEFINE, SOLID_FS.replace("//SHADOWS", shadow::READ));
        unsafe {
            let solid = Program::new(gl, version, SOLID_VS, &fs, &SOLID_ATTRIBS, &SOLID_UNIFORMS)?;
            let cast = Program::new(gl, version, shadow::CAST_VS, shadow::CAST_FS, &SOLID_ATTRIBS, &CAST_UNIFORMS)
                .inspect_err(|_| gl.delete_program(solid.program))?;
            let most = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(1024) as u32;
            Ok(Shading {
                hot: Hot::new(&solid),
                solid,
                cast,
                sun: Kept::default(),
                lamps: Kept::default(),
                view: Kept::default(),
                sun_maps: [SunMap { view_proj: Mat4::IDENTITY, pixel: 1.0 }; SUN_MAPS],
                most,
            })
        }
    }

    unsafe fn destroy(self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.solid.program);
            gl.delete_program(self.cast.program);
            for m in [self.sun, self.lamps, self.view].into_iter().filter_map(|k| k.map) {
                m.destroy(gl);
            }
        }
    }
}

impl Shading {
    unsafe fn draw_maps(&mut self, gl: &glow::Context, frame: &FrameData, casters: &[Caster], q: Quality, view: [i32; 2]) -> Result<(), String> {
        let view = view.map(|v| v.max(1) as u32);
        unsafe {
            gl.use_program(Some(self.cast.program));
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.clear_depth(1.0);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.enable(glow::SCISSOR_TEST);
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(1.5, 2.0);
            gl.uniform_1_i32(self.cast.loc("u_tex"), 0);
            self.body(gl, None);

            // The view itself, for its corners. Large pictures ask a smaller one.
            let mut small = view;
            while small[0].max(small[1]) > 4096.min(self.most) {
                small = small.map(|v| v.div_ceil(2));
            }
            if let Some(m) = self.view.want(gl, small, false, 0)? {
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(m.frame));
                draw_casters(gl, &self.cast, frame, casters, &frame.view_proj, [0, 0, small[0] as i32, small[1] as i32], 0.0);
            }

            if sun_shines(frame) {
                let size = q.sun.min(self.most / 2);
                let (near, far) = seen_between(frame, casters);
                self.sun_maps = shadow::sun_maps(frame.camera_pos, &frame.sky_basis, near, far, frame.light_dir, size);
                let mut sum = Sum::of(frame, casters.iter());
                self.sun_maps.iter().for_each(|m| sum.floats(&m.view_proj.to_cols_array()));
                if let Some(m) = self.sun.want(gl, [size * 2; 2], true, sum.end())? {
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(m.frame));
                    for (k, s) in (0i32..).zip(&self.sun_maps) {
                        let size = size as i32;
                        draw_casters(gl, &self.cast, frame, casters, &s.view_proj, [k % 2 * size, k / 2 * size, size, size], s.pixel);
                    }
                }
            }

            if !frame.lamps.is_empty() {
                let size = q.lamp.min(self.most / LAMP_COLUMNS);
                let near: Vec<Vec<&Caster>> =
                    frame.lamps.iter().map(|l| casters.iter().filter(|c| (c.middle - l.at).length() < c.radius + l.reach).collect()).collect();
                let mut sum = Sum::of(frame, near.iter().flatten().copied());
                for l in &frame.lamps {
                    let b = l.body.unwrap_or(NO_BODY);
                    sum.floats(&[l.at.x, l.at.y, l.at.z, l.reach, b.middle.x, b.middle.y, b.middle.z, b.heading, b.half[0], b.half[1], b.half[2]]);
                }
                if let Some(m) = self.lamps.want(gl, [size * LAMP_COLUMNS, size * LAMP_ROWS], true, sum.end())? {
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(m.frame));
                    let mut k = 0;
                    for (l, near) in frame.lamps.iter().zip(&near) {
                        self.body(gl, l.body.as_ref());
                        for map in shadow::lamp_maps(l, size) {
                            let [x, y] = shadow::lamp_tile(k).map(|v| (v * size) as i32);
                            draw_casters(gl, &self.cast, frame, near.iter().copied(), &map, [x, y, size as i32, size as i32], 0.0);
                            k += 1;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// What stands in the way of nothing.
    unsafe fn body(&self, gl: &glow::Context, body: Option<&Body>) {
        let b = body.unwrap_or(&NO_BODY);
        let (s, c) = b.heading.to_radians().sin_cos();
        unsafe {
            self.cast.vec3(gl, "u_body", b.middle.to_array());
            gl.uniform_2_f32(self.cast.loc("u_body_turn"), c, s);
            self.cast.vec3(gl, "u_body_half", b.half);
        }
    }
}

const NO_BODY: Body = Body { middle: Vec3::ZERO, heading: 0.0, half: [0.0; 3] };

/// Whether the sun adds anything to the light that is everywhere.
fn sun_shines(frame: &FrameData) -> bool {
    frame.ambient < 1.0 && frame.light_color.iter().any(|c| *c > 0.0)
}

/// A number that differs when what it was made from does. Never 0.
struct Sum(std::collections::hash_map::DefaultHasher);

impl Sum {
    /// Of what is in the way of light.
    fn of<'a>(frame: &FrameData, casters: impl Iterator<Item = &'a Caster<'a>>) -> Sum {
        let mut s = Sum(Default::default());
        s.floats(&frame.mesh_clip);
        s.floats(&frame.stand_in_hole);
        s.floats(&frame.mesh_box[0]);
        s.floats(&frame.mesh_box[1]);
        s.floats(&frame.mesh_hide);
        for c in casters {
            (Arc::as_ptr(&c.gpu.page) as usize, c.gpu.indices.start, c.gpu.indices.len(), c.version, c.cut, c.stand_in, c.whole).hash(&mut s.0);
            s.floats(&c.model.to_cols_array());
        }
        s
    }

    fn floats(&mut self, all: &[f32]) {
        all.iter().for_each(|v| v.to_bits().hash(&mut self.0));
    }

    fn end(self) -> u64 {
        self.0.finish().max(1)
    }
}

/// What stops light: solids that are drawn as such. Those that are drawn with
/// the same buffers and picture follow each other.
fn casters<'a>(frame: &FrameData, cache: &'a MeshCache<Option<GpuMesh>>, cube: &'a GpuMesh) -> Vec<Caster<'a>> {
    let new = |gpu: &'a GpuMesh, model: Mat4, normal_mat: Mat4, surface: Surface, version: u64| {
        let (lo, hi) = gpu.bounds;
        let half = [0, 1, 2].map(|k| (hi[k] - lo[k]) * 0.5);
        let long = [0, 1, 2].map(|k| {
            let [x, y, z, _] = model.cols[k];
            Vec3::new(x, y, z).length() * half[k]
        });
        let middle = model.transform_point(Vec3::new(lo[0] + half[0], lo[1] + half[1], lo[2] + half[2]));
        Caster {
            gpu,
            model,
            normal_mat,
            cut: surface == Surface::Cutout,
            stand_in: surface == Surface::StandIn,
            whole: false,
            version,
            middle,
            radius: long[0] + long[1] + long[2],
        }
    };
    let mut all: Vec<Caster> = Vec::new();
    if frame.mesh_opacity >= 0.999 && frame.wires != Wires::Only {
        let solid = frame.meshes.iter().filter(|m| !m.surface.blends());
        all.extend(solid.filter_map(|m| Some(new(cache.get(m.id)?.as_ref()?, m.model, m.normal_mat, m.surface, m.version))));
        all.sort_by_key(|c| (Arc::as_ptr(&c.gpu.page) as usize, c.cut, c.gpu.tex.as_ref().map_or(0, |t| Arc::as_ptr(t) as usize)));
    }
    all.extend(frame.opaque.iter().map(|b| Caster { whole: true, ..new(cube, b.model, b.normal_mat, Surface::Solid, 0) }));
    all
}

/// Between which distances there is something in view.
fn seen_between(frame: &FrameData, casters: &[Caster]) -> (f32, f32) {
    let (mut near, mut far) = (f32::INFINITY, 0.0f32);
    for c in casters.iter().filter(|c| !(frame.view_proj * c.model).misses_view(c.gpu.bounds.0, c.gpu.bounds.1)) {
        let away = (c.middle - frame.camera_pos).dot(frame.sky_basis[0]);
        near = near.min(away - c.radius);
        far = far.max(away + c.radius);
    }
    if far <= 0.0 {
        return (0.0, 10.0);
    }
    (near.max(0.0), far)
}

/// Draws the depth of `casters` as `look` sees them into a part of the map in
/// use (x, y, width, height). Things smaller than `least` metres are left out.
unsafe fn draw_casters<'a>(
    gl: &glow::Context,
    cast: &Program,
    frame: &FrameData,
    casters: impl IntoIterator<Item = &'a Caster<'a>>,
    look: &Mat4,
    [x, y, w, h]: [i32; 4],
    least: f32,
) {
    unsafe {
        gl.viewport(x, y, w, h);
        gl.scissor(x, y, w, h);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        let (mvp, model, normal_mat) = (cast.loc("u_mvp"), cast.loc("u_model"), cast.loc("u_normal_mat"));
        let (mut vao, mut cut, mut hole, mut whole) = (None, None, None, None);
        for c in casters {
            let all = *look * c.model;
            if c.radius * 2.0 < least || all.misses_view(c.gpu.bounds.0, c.gpu.bounds.1) {
                continue;
            }
            if vao.replace(c.gpu.page.vao) != Some(c.gpu.page.vao) {
                gl.bind_vertex_array(Some(c.gpu.page.vao));
            }
            if whole.replace(c.whole) != Some(c.whole) {
                let (clip, [lo, hi], hide) =
                    if c.whole { ([0.0; 4], [[-1e9; 3], [1e9; 3]], [0.0; 3]) } else { (frame.mesh_clip, frame.mesh_box, frame.mesh_hide) };
                gl.uniform_4_f32_slice(cast.loc("u_clip"), &clip);
                cast.vec3(gl, "u_box_lo", lo);
                cast.vec3(gl, "u_box_hi", hi);
                cast.vec3(gl, "u_hide", hide);
            }
            // Only holes cut into a picture need that picture.
            let picture = c.gpu.tex.as_ref().filter(|_| c.cut).map(|t| t.texture);
            if cut.replace(picture) != Some(picture) {
                gl.uniform_1_f32(cast.loc("u_cut"), f32::from(u8::from(picture.is_some())));
                gl.bind_texture(glow::TEXTURE_2D, picture);
            }
            if hole.replace(c.stand_in) != Some(c.stand_in) {
                cast.vec3(gl, "u_hole", if c.stand_in { frame.stand_in_hole } else { [0.0; 3] });
            }
            gl.uniform_matrix_4_f32_slice(mvp, false, &all.to_cols_array());
            gl.uniform_matrix_4_f32_slice(model, false, &c.model.to_cols_array());
            gl.uniform_matrix_4_f32_slice(normal_mat, false, &c.normal_mat.to_cols_array());
            gl.draw_elements(glow::TRIANGLES, c.gpu.indices.len() as i32, glow::UNSIGNED_INT, (c.gpu.indices.start * 4) as i32);
        }
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
}

/// Something that stands in the way of light.
struct Caster<'a> {
    gpu: &'a GpuMesh,
    model: Mat4,
    normal_mat: Mat4,
    cut: bool,
    stand_in: bool,
    /// A box: the view's cuts are for meshes only.
    whole: bool,
    version: u64,
    /// The ball around it.
    middle: Vec3,
    radius: f32,
}

/// All GPU objects of one view.
pub struct Renderer {
    version: ShaderVersion,
    solid: Program,
    hot: Hot,
    shading: Option<Shading>,
    /// Why there are no shadows although they were asked for.
    shading_error: Option<String>,
    /// This frame is drawn with shadows.
    shaded: bool,
    line: Program,
    sky: Program,
    cube: GpuMesh,
    pages: Pages,
    sky_vao: glow::VertexArray,
    sky_vbo: glow::Buffer,
    grid: LineBuffer,
    grid_minor: Range<usize>,
    grid_major: Range<usize>,
    grid_color: Option<Color32>,
    lines: LineBuffer,
    /// Wires need glPolygonMode, which OpenGL ES does not have.
    can_wire: bool,
    textures: Textures,
    /// Of the last frame.
    pub stats: Stats,
}

/// How much of the meshes a frame drew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub meshes_drawn: usize,
    /// Left out because they are outside the view.
    pub meshes_skipped: usize,
    /// Left out because they would not fill a pixel.
    pub meshes_tiny: usize,
    pub triangles: usize,
    /// Textures on the GPU.
    pub textures: usize,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Renderer, String> {
        let version = ShaderVersion::get(gl);
        unsafe {
            let solid = Program::new(gl, version, SOLID_VS, SOLID_FS, &SOLID_ATTRIBS, &SOLID_UNIFORMS)?;
            let line = Program::new(gl, version, LINE_VS, LINE_FS, &["a_pos", "a_color"], &["u_mvp", "u_model", "u_camera", "u_fade"])?;
            let sky = Program::new(gl, version, SKY_VS, SKY_FS, &["a_pos"], &["u_forward", "u_right", "u_up", "u_sky", "u_horizon", "u_ground"])?;
            let (verts, idx) = mesh::unit_box();
            let floats = mesh::solid_floats(verts.iter().map(|v| (&v.pos, &v.normal, mesh::WHITE3)));
            let mut pages = Pages::default();
            let cube = pages.upload(gl, &floats, &idx, mesh::SOLID_FLOATS, None)?;

            let sky_vao = gl.create_vertex_array()?;
            let sky_vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(sky_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(sky_vbo));
            // One triangle that covers the whole view.
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &f32_bytes(&[-1.0, -1.0, 3.0, -1.0, -1.0, 3.0]), glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);

            let grid = LineBuffer::new(gl)?;
            let lines = LineBuffer::new(gl)?;
            Ok(Renderer {
                version,
                hot: Hot::new(&solid),
                solid,
                shading: None,
                shading_error: None,
                shaded: false,
                line,
                sky,
                cube,
                pages,
                sky_vao,
                sky_vbo,
                grid,
                grid_minor: 0..0,
                grid_major: 0..0,
                grid_color: None,
                lines,
                can_wire: !version.is_embedded(),
                textures: Textures::default(),
                stats: Stats::default(),
            })
        }
    }

    /// Why a texture could not be shown, if any could not.
    pub fn texture_error(&self) -> Option<&str> {
        self.textures.error.as_deref()
    }

    /// Why there are no shadows although they were asked for.
    pub fn shadow_error(&self) -> Option<&str> {
        self.shading_error.as_deref()
    }

    fn solid(&self) -> &Program {
        self.shading.as_ref().filter(|_| self.shaded).map_or(&self.solid, |s| &s.solid)
    }

    fn hot(&self) -> &Hot {
        self.shading.as_ref().filter(|_| self.shaded).map_or(&self.hot, |s| &s.hot)
    }

    pub fn destroy(self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.solid.program);
            if let Some(s) = self.shading {
                s.destroy(gl);
            }
            gl.delete_program(self.line.program);
            gl.delete_program(self.sky.program);
            self.cube.destroy(gl);
            gl.delete_vertex_array(self.sky_vao);
            gl.delete_buffer(self.sky_vbo);
            self.grid.destroy(gl);
            self.lines.destroy(gl);
        }
    }

    /// Brings the mesh cache in line with this frame: frees what is gone,
    /// uploads what is new. A mesh whose data is invalid is cached as `None`
    /// (not drawn, not retried until its version changes).
    ///
    /// Stops after `budget`, the nearest meshes first; the next call goes on.
    /// Returns how many are still to come.
    pub fn sync_meshes(&mut self, gl: &glow::Context, cache: &mut MeshCache<Option<GpuMesh>>, frame: &FrameData, budget: Option<Duration>) -> usize {
        let start = Instant::now();
        let wanted: Vec<(u64, u64)> = frame.meshes.iter().map(|m| (m.id, m.version)).collect();
        let plan = cache.plan(&wanted);
        for h in plan.free.into_iter().flatten() {
            unsafe { h.destroy(gl) };
        }
        self.textures.tidy();
        if plan.upload.is_empty() {
            return 0;
        }
        let mut first: HashMap<(MeshId, u64), &crate::frame::MeshDraw> = HashMap::with_capacity(plan.upload.len());
        for m in &frame.meshes {
            first.entry((m.id, m.version)).or_insert(m);
        }
        let mut upload: Vec<&crate::frame::MeshDraw> = plan.upload.iter().filter_map(|key| first.get(key).copied()).collect();
        if budget.is_some() {
            let away = |m: &crate::frame::MeshDraw| (m.model.transform_point(crate::math::Vec3::ZERO) - frame.camera_pos).length();
            upload.sort_by(|a, b| away(a).total_cmp(&away(b)));
        }
        for (done, m) in upload.iter().enumerate() {
            if budget.is_some_and(|b| done > 0 && start.elapsed() > b) {
                return upload.len() - done;
            }
            let (id, version) = (m.id, m.version);
            let d = &m.data;
            // A texture is used only when it is valid and the mesh has one UV
            // per vertex; otherwise the mesh draws untextured.
            let has_uvs = d.uvs.len() == d.positions.len();
            let s = &m.material;
            let maps: Maps = if has_uvs && d.validate().is_ok() {
                [s.bumps.as_ref(), s.worn.as_ref(), s.glow.as_ref().and_then(|g| g.texture.as_ref())].map(|t| self.textures.get(gl, t?))
            } else {
                Maps::default()
            };
            let textured = || mesh::textured_floats((0..d.positions.len()).map(|i| (&d.positions[i], &d.normals[i], d.vertex_color(i), &d.uvs[i])));
            let gpu = match m.data.validate() {
                Ok(()) if !m.data.indices.is_empty() => {
                    match m.texture.as_ref().filter(|_| has_uvs).and_then(|t| self.textures.get(gl, t)) {
                        Some(t) => {
                            let floats = textured();
                            // Ground shows its first texture alone when one of the others cannot be shown.
                            let more = d.layers.as_ref().and_then(|l| {
                                Some((
                                    l,
                                    [self.textures.get(gl, &l.textures[0])?, self.textures.get(gl, &l.textures[1])?, self.textures.get(gl, &l.textures[2])?],
                                ))
                            });
                            match more {
                                Some((l, more)) => {
                                    unsafe { self.pages.upload(gl, &mesh::layered_floats(&floats, &l.weights), &d.indices, mesh::LAYERED_FLOATS, Some(t)) }
                                        .map(|g| GpuMesh { more: Some(more), ..g })
                                        .ok()
                                }
                                None => unsafe { self.pages.upload(gl, &floats, &d.indices, mesh::TEXTURED_FLOATS, Some(t)) }.ok(),
                            }
                        }
                        None if maps.iter().any(Option::is_some) => unsafe { self.pages.upload(gl, &textured(), &d.indices, mesh::TEXTURED_FLOATS, None) }.ok(),
                        None => {
                            let floats = mesh::solid_floats(d.positions.iter().zip(&d.normals).enumerate().map(|(i, (p, n))| (p, n, d.vertex_color(i))));
                            unsafe { self.pages.upload(gl, &floats, &d.indices, mesh::SOLID_FLOATS, None) }.ok()
                        }
                    }
                }
                _ => None,
            };
            cache.insert(id, version, gpu.map(|g| GpuMesh { maps, ..g }));
        }
        0
    }

    /// Draws one frame into the callback's rectangle.
    pub fn paint(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, frame: &FrameData, cache: &MeshCache<Option<GpuMesh>>) {
        let vp = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        let x0 = vp.left_px.max(clip.left_px);
        let x1 = (vp.left_px + vp.width_px).min(clip.left_px + clip.width_px);
        let y0 = vp.from_bottom_px.max(clip.from_bottom_px);
        let y1 = (vp.from_bottom_px + vp.height_px).min(clip.from_bottom_px + clip.height_px);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        self.shaded = frame.shadows.quality().is_some_and(|q| {
            let done = unsafe { self.cast_shadows(gl, frame, cache, q, [vp.width_px, vp.height_px]) };
            self.shading_error = done.as_ref().err().cloned();
            done.is_ok()
        });
        unsafe {
            gl.viewport(vp.left_px, vp.from_bottom_px, vp.width_px, vp.height_px);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(x0, y0, x1 - x0, y1 - y0);
            gl.disable(glow::CULL_FACE);
            gl.color_mask(true, true, true, true);

            // Background, and a clean depth buffer inside our rectangle only.
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.clear_depth(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.sky.program));
            self.sky.vec3(gl, "u_forward", frame.sky_basis[0].to_array());
            self.sky.vec3(gl, "u_right", frame.sky_basis[1].to_array());
            self.sky.vec3(gl, "u_up", frame.sky_basis[2].to_array());
            self.sky.vec3(gl, "u_sky", frame.sky);
            self.sky.vec3(gl, "u_horizon", frame.horizon);
            self.sky.vec3(gl, "u_ground", frame.ground);
            gl.bind_vertex_array(Some(self.sky_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            // Solids.
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(1.0, 1.0);
            gl.use_program(Some(self.solid().program));
            self.solid().vec3(gl, "u_camera", frame.camera_pos.to_array());
            self.solid().vec3(gl, "u_light", frame.light_dir.to_array());
            gl.uniform_1_f32(self.solid().loc("u_ambient"), frame.ambient);
            self.solid().vec3(gl, "u_light_color", frame.light_color);
            gl.uniform_1_i32(self.solid().loc("u_lamps"), frame.lamps.len() as i32);
            if !frame.lamps.is_empty() {
                let at: Vec<f32> = frame.lamps.iter().flat_map(|l| [l.at.x, l.at.y, l.at.z, l.reach]).collect();
                let color: Vec<f32> = frame.lamps.iter().flat_map(|l| l.color).collect();
                gl.uniform_4_f32_slice(self.solid().loc("u_lamp"), &at);
                gl.uniform_3_f32_slice(self.solid().loc("u_lamp_color"), &color);
            }
            gl.uniform_2_f32(self.solid().loc("u_fog"), frame.fog[0], frame.fog[1]);
            self.solid().vec3(gl, "u_fog_color", frame.horizon);
            self.solid().vec3(gl, "u_sky", frame.sky);
            self.solid().vec3(gl, "u_ground", frame.ground);
            for (unit, name) in MAP_UNITS.into_iter().zip(["u_bumps", "u_worn", "u_glow_map"]) {
                gl.uniform_1_i32(self.solid().loc(name), unit as i32);
            }
            // The diffuse sampler reads from texture unit 0 for the whole pass.
            gl.uniform_1_i32(self.solid().loc("u_tex"), 0);
            // The others of ground from the three after it.
            for (unit, name) in [(1, "u_tex1"), (2, "u_tex2"), (3, "u_tex3")] {
                gl.uniform_1_i32(self.solid().loc(name), unit);
            }
            if self.shaded {
                self.read_shadows(gl, frame);
            }
            // Only the meshes that reach into the view.
            self.stats = Stats { textures: self.textures.by_data.len(), ..Stats::default() };
            let mut seen = Vec::with_capacity(frame.meshes.len());
            let size = PixelSize::new(frame, vp.height_px as f32);
            for m in &frame.meshes {
                let Some(Some(gpu)) = cache.get(m.id) else { continue };
                if size.of(&m.model, gpu.bounds) < TINY {
                    self.stats.meshes_tiny += 1;
                } else if (frame.view_proj * m.model).misses_view(gpu.bounds.0, gpu.bounds.1) {
                    self.stats.meshes_skipped += 1;
                } else {
                    self.stats.meshes_drawn += 1;
                    self.stats.triangles += gpu.indices.len() / 3;
                    seen.push((m, gpu));
                }
            }
            let see_through = frame.mesh_opacity < 0.999;
            // Those that mix with what is behind wait until it is there.
            let mut later: Vec<(&crate::frame::MeshDraw, &GpuMesh)> = Vec::new();
            if !see_through {
                seen.retain(|s| {
                    if s.0.surface.blends() {
                        later.push(*s);
                    }
                    !s.0.surface.blends()
                });
                // Solids may come in any order: those with the same page, picture
                // and shape together, so that little has to be changed between them.
                seen.sort_unstable_by_key(|(m, gpu)| (Arc::as_ptr(&gpu.page) as usize, gpu.tex.as_ref().map_or(0, |t| Arc::as_ptr(t) as usize), m.id));
                self.draw_meshes(gl, frame, &seen);
            }
            self.no_mesh_view(gl);
            for b in &frame.opaque {
                self.draw_solid(gl, &self.cube, &frame.view_proj, &b.model, &b.normal_mat, b.color, Surface::Solid);
            }
            let middle = |(m, gpu): &(&crate::frame::MeshDraw, &GpuMesh)| {
                let (lo, hi) = gpu.bounds;
                let c = m.model.transform_point(crate::math::Vec3::new((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5)) - frame.camera_pos;
                c.dot(c)
            };
            if !later.is_empty() {
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                // Decals first, they lie on the solids: a little nearer than those.
                let (decals, mut glass): (Vec<_>, Vec<_>) = later.into_iter().partition(|(m, _)| m.surface == Surface::Decal);
                gl.polygon_offset(-1.0, -2.0);
                self.draw_meshes(gl, frame, &decals);
                gl.polygon_offset(1.0, 1.0);
                glass.sort_by(|a, b| middle(b).total_cmp(&middle(a)));
                self.draw_meshes(gl, frame, &glass);
                self.no_mesh_view(gl);
            }

            // Lines behind solids: grid, outlines, markers.
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            gl.use_program(Some(self.line.program));
            self.line.vec3(gl, "u_camera", frame.camera_pos.to_array());
            if let Some([gx, gy]) = frame.grid_offset {
                if self.grid_color != Some(frame.grid_color) {
                    let g = mesh::grid_lines(GRID_HALF, GRID_MAJOR, frame.grid_color);
                    self.grid.upload(gl, &line_floats(&g.vertices), glow::STATIC_DRAW);
                    self.grid_minor = g.minor;
                    self.grid_major = g.major;
                    self.grid_color = Some(frame.grid_color);
                }
                let model = Mat4::translation(crate::math::Vec3::new(gx, gy, 0.0));
                let mvp = frame.view_proj * model;
                self.line.mat4(gl, "u_mvp", &mvp);
                self.line.mat4(gl, "u_model", &model);
                gl.bind_vertex_array(Some(self.grid.vao));
                for (range, fade) in [(self.grid_minor.clone(), MINOR_FADE), (self.grid_major.clone(), MAJOR_FADE)] {
                    gl.uniform_2_f32(self.line.loc("u_fade"), fade.0, fade.1);
                    gl.draw_arrays(glow::LINES, range.start as i32, range.len() as i32);
                }
            }
            if !frame.lines.is_empty() {
                self.lines.upload(gl, &line_floats(&frame.lines), glow::STREAM_DRAW);
                self.line.mat4(gl, "u_mvp", &frame.view_proj);
                self.line.mat4(gl, "u_model", &Mat4::IDENTITY);
                gl.bind_vertex_array(Some(self.lines.vao));
                for d in frame.line_draws.iter().filter(|d| d.depth == LineDepth::Tested) {
                    let (a, b) = d.fade.unwrap_or((0.0, 0.0));
                    gl.uniform_2_f32(self.line.loc("u_fade"), a, b);
                    gl.draw_arrays(glow::LINES, d.range.start as i32, d.range.len() as i32);
                }
            }

            // See-through meshes over the solid boxes, so what is inside shows.
            if see_through {
                seen.sort_by(|a, b| middle(b).total_cmp(&middle(a)));
                gl.use_program(Some(self.solid().program));
                self.draw_meshes(gl, frame, &seen);
                self.no_mesh_view(gl);
            }

            // See-through boxes, back to front, not writing depth.
            if !frame.translucent.is_empty() {
                gl.use_program(Some(self.solid().program));
                for b in &frame.translucent {
                    self.draw_solid(gl, &self.cube, &frame.view_proj, &b.model, &b.normal_mat, b.color, Surface::Solid);
                }
            }

            // Overlay lines (hidden parts of the selection).
            let overlays: Vec<_> = frame.line_draws.iter().filter(|d| d.depth == LineDepth::Overlay).collect();
            if !overlays.is_empty() {
                gl.disable(glow::DEPTH_TEST);
                gl.use_program(Some(self.line.program));
                gl.uniform_2_f32(self.line.loc("u_fade"), 0.0, 0.0);
                gl.bind_vertex_array(Some(self.lines.vao));
                for d in overlays {
                    gl.draw_arrays(glow::LINES, d.range.start as i32, d.range.len() as i32);
                }
            }

            for unit in 1..=GLOW_UNIT {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.active_texture(glow::TEXTURE0);

            // Leave what egui_glow does not reset itself as it was.
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
            gl.disable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(0.0, 0.0);
            gl.disable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.enable(glow::BLEND);
        }
    }

    /// Draws the maps of what stops the light, those that are not up to date.
    unsafe fn cast_shadows(
        &mut self,
        gl: &glow::Context,
        frame: &FrameData,
        cache: &MeshCache<Option<GpuMesh>>,
        q: Quality,
        view: [i32; 2],
    ) -> Result<(), String> {
        if self.shading.is_none() {
            // Not tried again: the driver does not change.
            if let Some(e) = &self.shading_error {
                return Err(e.clone());
            }
            self.shading = Some(unsafe { Shading::new(gl, self.version)? });
        }
        let Some(s) = &mut self.shading else { return Ok(()) };
        let casters = casters(frame, cache, &self.cube);
        let was = unsafe { gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING) };
        let done = unsafe { s.draw_maps(gl, frame, &casters, q, view) };
        unsafe {
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, was);
            gl.bind_vertex_array(None);
            gl.disable(glow::POLYGON_OFFSET_FILL);
        }
        done
    }

    /// Gives the maps to the program in use.
    unsafe fn read_shadows(&self, gl: &glow::Context, frame: &FrameData) {
        let (Some(s), Some(q)) = (&self.shading, frame.shadows.quality()) else { return };
        let p = &s.solid;
        unsafe {
            for (unit, name, map) in [(SUN_UNIT, "u_sun_map", &s.sun), (LAMP_UNIT, "u_lamp_map", &s.lamps), (DEPTH_UNIT, "u_depth", &s.view)] {
                gl.uniform_1_i32(p.loc(name), unit as i32);
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, map.map.as_ref().map(|m| m.texture));
            }
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(p.loc("u_sun_maps"), if sun_shines(frame) { SUN_MAPS as i32 } else { 0 });
            let maps: Vec<f32> = s.sun_maps.iter().flat_map(|m| m.view_proj.to_cols_array()).collect();
            gl.uniform_matrix_4_f32_slice(p.loc("u_sun"), false, &maps);
            gl.uniform_1_f32_slice(p.loc("u_sun_pixel"), &s.sun_maps.map(|m| m.pixel));
            gl.uniform_1_f32(p.loc("u_lamp_wide"), shadow::lamp_reach(s.lamps.map.as_ref().map_or(q.lamp, |m| m.size[0] / LAMP_COLUMNS)));
            p.mat4(gl, "u_view_proj", &frame.view_proj);
            gl.uniform_2_f32(p.loc("u_flat"), frame.depth_scale[0], frame.depth_scale[1]);
            gl.uniform_1_i32(p.loc("u_corners"), q.corners as i32);
            gl.uniform_1_f32(p.loc("u_corner_reach"), 0.7);
        }
    }

    /// The meshes, with the view's cuts and as surfaces, wires or both. The
    /// solid program must be in use.
    unsafe fn draw_meshes(&self, gl: &glow::Context, frame: &FrameData, seen: &[(&crate::frame::MeshDraw, &GpuMesh)]) {
        unsafe {
            gl.uniform_4_f32_slice(self.solid().loc("u_clip"), &frame.mesh_clip);
            self.solid().vec3(gl, "u_box_lo", frame.mesh_box[0]);
            self.solid().vec3(gl, "u_box_hi", frame.mesh_box[1]);
            self.solid().vec3(gl, "u_hide", frame.mesh_hide);
            gl.uniform_1_f32(self.solid().loc("u_walk"), frame.walkable_cos);
            let hole_now = std::cell::Cell::new(false);
            self.solid().vec3(gl, "u_hole", [0.0; 3]);
            let set_hole = |surface: Surface| {
                let hole = surface == Surface::StandIn;
                if hole_now.replace(hole) != hole {
                    self.solid().vec3(gl, "u_hole", if hole { frame.stand_in_hole } else { [0.0; 3] });
                }
            };
            let wires = if self.can_wire { frame.wires } else { Wires::Off };
            let mut last = None;
            if wires != Wires::Only {
                for (m, gpu) in seen {
                    set_hole(m.surface);
                    self.draw_after(gl, &mut last, gpu, &frame.view_proj, &m.model, &m.normal_mat, m.color, m.surface, &m.material);
                }
            }
            if wires != Wires::Off {
                gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE);
                // Edges lie on the surfaces: without the offset they win.
                gl.disable(glow::POLYGON_OFFSET_FILL);
                last = None;
                for (m, gpu) in seen {
                    set_hole(m.surface);
                    let c = m.color;
                    let edge = if wires == Wires::Over { [0.05, 0.07, 0.10, 1.0] } else { [c[0], c[1], c[2], 1.0] };
                    self.draw_after(gl, &mut last, gpu, &frame.view_proj, &m.model, &m.normal_mat, edge, Surface::Solid, &Material::default());
                }
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
            }
        }
    }

    /// Boxes are never cut, hidden or coloured by the mesh view.
    unsafe fn no_mesh_view(&self, gl: &glow::Context) {
        unsafe {
            gl.uniform_4_f32(self.solid().loc("u_clip"), 0.0, 0.0, 0.0, 0.0);
            self.solid().vec3(gl, "u_hole", [0.0; 3]);
            self.solid().vec3(gl, "u_box_lo", [-1e9; 3]);
            self.solid().vec3(gl, "u_box_hi", [1e9; 3]);
            self.solid().vec3(gl, "u_hide", [0.0; 3]);
            gl.uniform_1_f32(self.solid().loc("u_walk"), 2.0);
        }
    }

    unsafe fn draw_solid(&self, gl: &glow::Context, mesh: &GpuMesh, view_proj: &Mat4, model: &Mat4, normal_mat: &Mat4, color: [f32; 4], surface: Surface) {
        unsafe { self.draw_after(gl, &mut None, mesh, view_proj, model, normal_mat, color, surface, &Material::default()) }
    }

    /// Draws one mesh and sets only what differs from `last`, the draw before it.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_after(
        &self,
        gl: &glow::Context,
        last: &mut Option<Drawn>,
        mesh: &GpuMesh,
        view_proj: &Mat4,
        model: &Mat4,
        normal_mat: &Mat4,
        color: [f32; 4],
        surface: Surface,
        material: &Material,
    ) {
        let now = Drawn {
            vao: mesh.page.vao,
            texture: mesh.tex.as_ref().map(|t| t.texture),
            more: mesh.more.as_ref().map(|m| [m[0].texture, m[1].texture, m[2].texture]),
            depth: !(color[3] < 0.999 || surface.blends()),
            color,
            shine: material.shine.map(Shine::clamped),
            maps: [0, 1, 2].map(|k| mesh.maps[k].as_ref().map(|t| t.texture)),
            glow: material.glow.as_ref().map(|g| g.color),
            // Whether and how the shader samples the diffuse texture.
            textured: match (&mesh.tex, surface) {
                (None, _) => 0.0,
                (_, Surface::Solid | Surface::StandIn) if mesh.more.is_some() => 4.0,
                (_, Surface::Solid | Surface::StandIn) => 1.0,
                (_, Surface::Cutout) => 2.0,
                (_, Surface::Decal | Surface::Glass) => 3.0,
            },
        };
        let was = last.replace(now);
        let same = |of: fn(&Drawn, &Drawn) -> bool| was.as_ref().is_some_and(|w| of(w, &now));
        let at = self.hot();
        unsafe {
            if !same(|a, b| a.depth == b.depth) {
                gl.depth_mask(now.depth);
            }
            gl.uniform_matrix_4_f32_slice(at.mvp.as_ref(), false, &(*view_proj * *model).to_cols_array());
            gl.uniform_matrix_4_f32_slice(at.model.as_ref(), false, &model.to_cols_array());
            gl.uniform_matrix_4_f32_slice(at.normal_mat.as_ref(), false, &normal_mat.to_cols_array());
            if !same(|a, b| a.color == b.color) {
                gl.uniform_4_f32(at.color.as_ref(), color[0], color[1], color[2], color[3]);
            }
            if !same(|a, b| a.shine == b.shine) {
                gl.uniform_1_f32(at.shiny.as_ref(), f32::from(u8::from(now.shine.is_some())));
                if let Some(s) = now.shine {
                    gl.uniform_3_f32(at.shine.as_ref(), s.rough, s.metal, s.coat);
                    let [r, g, b] = s.turn.unwrap_or_default();
                    gl.uniform_4_f32(at.turn.as_ref(), r, g, b, f32::from(u8::from(s.turn.is_some())));
                }
            }
            if !same(|a, b| a.maps == b.maps && a.glow == b.glow) {
                let there = now.maps.map(|t| f32::from(u8::from(t.is_some())));
                gl.uniform_1_f32(at.bumpy.as_ref(), there[0]);
                gl.uniform_1_f32(at.worn.as_ref(), there[1]);
                let [r, g, b] = now.glow.unwrap_or_default();
                gl.uniform_4_f32(at.glow.as_ref(), r, g, b, there[2]);
                for (unit, t) in MAP_UNITS.into_iter().zip(now.maps).filter(|(_, t)| t.is_some()) {
                    gl.active_texture(glow::TEXTURE0 + unit);
                    gl.bind_texture(glow::TEXTURE_2D, t);
                }
                gl.active_texture(glow::TEXTURE0);
            }
            if !same(|a, b| a.textured == b.textured) {
                gl.uniform_1_f32(at.textured.as_ref(), now.textured);
            }
            // The diffuse texture is on unit 0.
            if !same(|a, b| a.texture == b.texture) {
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, now.texture);
            }
            // What others leave there is not looked at by those without.
            if let Some(more) = now.more.filter(|_| !same(|a, b| a.more == b.more)) {
                for (unit, t) in (1..).zip(more) {
                    gl.active_texture(glow::TEXTURE0 + unit);
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                }
                gl.active_texture(glow::TEXTURE0);
            }
            if !same(|a, b| a.vao == b.vao) {
                gl.bind_vertex_array(Some(mesh.page.vao));
            }
            gl.draw_elements(glow::TRIANGLES, mesh.indices.len() as i32, glow::UNSIGNED_INT, (mesh.indices.start * 4) as i32);
        }
    }
}

/// What a draw left set.
#[derive(Clone, Copy)]
struct Drawn {
    vao: glow::VertexArray,
    texture: Option<glow::Texture>,
    more: Option<[glow::Texture; 3]>,
    depth: bool,
    color: [f32; 4],
    shine: Option<Shine>,
    maps: [Option<glow::Texture>; 3],
    glow: Option<[f32; 3]>,
    textured: f32,
}

/// Uniforms of the solid program that every mesh sets, found once.
struct Hot {
    mvp: Option<glow::UniformLocation>,
    model: Option<glow::UniformLocation>,
    normal_mat: Option<glow::UniformLocation>,
    color: Option<glow::UniformLocation>,
    textured: Option<glow::UniformLocation>,
    shiny: Option<glow::UniformLocation>,
    shine: Option<glow::UniformLocation>,
    turn: Option<glow::UniformLocation>,
    bumpy: Option<glow::UniformLocation>,
    worn: Option<glow::UniformLocation>,
    glow: Option<glow::UniformLocation>,
}

impl Hot {
    fn new(p: &Program) -> Hot {
        let at = |n: &str| p.loc(n).cloned();
        Hot {
            mvp: at("u_mvp"),
            model: at("u_model"),
            normal_mat: at("u_normal_mat"),
            color: at("u_color"),
            textured: at("u_textured"),
            shiny: at("u_shiny"),
            shine: at("u_shine"),
            turn: at("u_turn"),
            bumpy: at("u_bumpy"),
            worn: at("u_worn_on"),
            glow: at("u_glow"),
        }
    }
}

/// Meshes whose largest extent is under this many pixels are not drawn.
const TINY: f32 = 1.0;

/// How large things come out on the screen.
struct PixelSize {
    camera: crate::math::Vec3,
    /// Pixels of something 1 m large, 1 m away.
    scale: f32,
}

impl PixelSize {
    fn new(frame: &FrameData, height_px: f32) -> PixelSize {
        // The second row of the view's matrix is its up axis, times the zoom.
        let c = &frame.view_proj.cols;
        let zoom = (c[0][1] * c[0][1] + c[1][1] * c[1][1] + c[2][1] * c[2][1]).sqrt();
        PixelSize { camera: frame.camera_pos, scale: zoom * height_px * 0.5 }
    }

    /// Diameter in pixels of the ball around a mesh. Near or inside: infinite.
    fn of(&self, model: &Mat4, (lo, hi): ([f32; 3], [f32; 3])) -> f32 {
        let half = [0, 1, 2].map(|k| (hi[k] - lo[k]) * 0.5);
        let middle = model.transform_point(crate::math::Vec3::new(lo[0] + half[0], lo[1] + half[1], lo[2] + half[2]));
        // Half the box's diagonal, however the axes are turned and scaled.
        let long = [0, 1, 2].map(|k| {
            let [x, y, z, _] = model.cols[k];
            (x * x + y * y + z * z).sqrt() * half[k]
        });
        let radius = long[0] + long[1] + long[2];
        let away = (middle - self.camera).length() - radius;
        if away <= 0.0 {
            f32::INFINITY
        } else {
            2.0 * radius * self.scale / away
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_is_taken_and_given_back_whole() {
        let mut s = Space::new(10);
        assert_eq!((s.take(4), s.take(3), s.take(4), s.take(3)), (Some(0..4), Some(4..7), None, Some(7..10)));
        assert!(s.free.is_empty() && !s.is_empty());
        s.give(4..7);
        assert_eq!(s.take(2), Some(4..6));
        s.give(0..4);
        s.give(4..6);
        assert_eq!(s.free.as_slice(), std::slice::from_ref(&(0..7)));
        s.give(7..10);
        assert!(s.is_empty());
        assert_eq!(s.free.as_slice(), std::slice::from_ref(&(0..10)));
        assert_eq!(s.take(0), Some(0..0));
        s.give(0..0);
        assert!(s.is_empty());
    }

    #[test]
    fn pixel_size_follows_distance_and_scale() {
        let mut camera = crate::camera::Camera::default();
        camera.look_from(crate::math::Vec3::new(0.0, 0.0, 0.0), 0.0);
        camera.pitch = 0.0;
        camera.fov_y = 90.0;
        let frame = crate::frame::build(&crate::scene::Scene::default(), &camera, 1.5, &crate::style::Style::default(), None, None);
        let size = PixelSize::new(&frame, 1000.0);
        let at = |y: f32, s: f32| {
            let mut m = Mat4::translation(crate::math::Vec3::new(0.0, y, 0.0));
            (0..3).for_each(|k| m.cols[k][k] = s);
            size.of(&m, ([-0.01, 0.0, 0.0], [0.01, 0.0, 0.0]))
        };
        // 90 degrees show 2 m at 1 m: 2 cm at 10 m are 1 pixel of 1000.
        assert!((at(10.0, 1.0) - 1.0).abs() < 0.01, "{}", at(10.0, 1.0));
        assert!((at(20.0, 2.0) - 1.0).abs() < 0.01);
        assert!((at(-10.0, 1.0) - 1.0).abs() < 0.01, "behind is as far");
        assert_eq!(at(0.005, 1.0), f32::INFINITY);
    }

    #[test]
    fn shader_headers_per_version() {
        let h = shader_header(ShaderVersion::Gl140, Stage::Fragment);
        assert!(h.starts_with("#version 140\n"));
        assert!(h.contains("out vec4 out_color;"));
        assert!(!h.contains("precision"));
        let h = shader_header(ShaderVersion::Es300, Stage::Vertex);
        assert!(h.starts_with("#version 300 es\n"));
        assert!(h.contains("precision highp float;") && h.contains("#define IN in"));
        let h = shader_header(ShaderVersion::Es300, Stage::Fragment);
        assert!(h.contains("GL_FRAGMENT_PRECISION_HIGH"));
        let h = shader_header(ShaderVersion::Gl120, Stage::Fragment);
        assert!(h.contains("#define out_color gl_FragColor") && h.contains("#define IN varying"));
        let h = shader_header(ShaderVersion::Gl120, Stage::Vertex);
        assert!(h.contains("#define IN attribute") && h.contains("#define OUT varying"));
        // Every shader uses only the mapped names.
        for src in [SOLID_VS, SOLID_FS, LINE_VS, LINE_FS, SKY_VS, SKY_FS] {
            assert!(!src.contains("gl_FragColor") && !src.contains("attribute ") && !src.contains("varying "));
        }
        // The fog uniforms are declared where they are set.
        assert!(SOLID_FS.contains("uniform vec2 u_fog;") && SOLID_FS.contains("uniform vec3 u_fog_color;"));
    }
}

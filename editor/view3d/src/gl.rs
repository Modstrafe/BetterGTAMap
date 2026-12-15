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
use crate::math::Mat4;
use crate::mesh::{self, f32_bytes, line_floats, u32_bytes};
use crate::scene::Wires;
use egui::Color32;
use egui_glow::ShaderVersion;
use glow::HasContext as _;
use std::ops::Range;

const SOLID_VS: &str = r#"
IN vec3 a_pos;
IN vec3 a_normal;
IN vec3 a_tint;
IN vec2 a_uv;
uniform mat4 u_mvp;
uniform mat4 u_model;
uniform mat4 u_normal_mat;
OUT vec3 v_world;
OUT vec3 v_normal;
OUT vec3 v_tint;
OUT vec2 v_uv;
void main() {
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
uniform vec4 u_color;
uniform vec3 u_camera;
uniform vec3 u_light;
uniform float u_ambient;
uniform vec2 u_fog;
uniform vec3 u_fog_color;
uniform vec4 u_clip;
uniform vec3 u_box_lo;
uniform vec3 u_box_hi;
uniform vec3 u_hide;
uniform float u_walk;
uniform sampler2D u_tex;
uniform float u_textured;
void main() {
    if (dot(u_clip, vec4(v_world, 1.0)) > 0.0) discard;
    if (any(lessThan(v_world, u_box_lo)) || any(greaterThan(v_world, u_box_hi))) discard;
    vec3 n = normalize(v_normal);
    // What to leave out, by the way it faces: upright, up, down.
    float up = n.z;
    if (up > 0.7071) { if (u_hide.y > 0.5) discard; }
    else if (up < -0.7071) { if (u_hide.z > 0.5) discard; }
    else if (u_hide.x > 0.5) discard;
    // Light the side that faces the camera, whatever the winding.
    if (dot(n, u_camera - v_world) < 0.0) { n = -n; }
    float diffuse = max(dot(n, u_light), 0.0);
    // Diffuse texture (sRGB) modulates the colour when one is bound.
    vec3 albedo = u_color.rgb * v_tint;
    if (u_textured > 0.5) { albedo *= TEX(u_tex, v_uv).rgb; }
    if (up >= u_walk) { albedo = mix(albedo, vec3(0.25, 0.85, 0.40), 0.65); }
    vec3 lin = pow(albedo, vec3(2.2));
    vec3 c = pow(lin * (u_ambient + (1.0 - u_ambient) * diffuse), vec3(1.0 / 2.2));
    // Far away, fade into the horizon.
    if (u_fog.y > 0.0) {
        c = mix(c, u_fog_color, smoothstep(u_fog.x, u_fog.y, length(v_world - u_camera)));
    }
    out_color = vec4(c * u_color.a, u_color.a);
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

/// One uploaded triangle mesh, optionally with a diffuse texture. A textured
/// mesh uses the 11-float layout (adds `a_uv` at offset 36) and binds its
/// texture when drawn; a plain mesh uses the 9-float layout and `u_textured` 0.
pub struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ibo: glow::Buffer,
    count: i32,
    tex: Option<glow::Texture>,
    /// In the mesh's own frame, for leaving out what is not in view.
    bounds: ([f32; 3], [f32; 3]),
}

impl GpuMesh {
    /// Upload a plain (untextured) mesh in the 9-float layout.
    unsafe fn new(gl: &glow::Context, floats: &[f32], indices: &[u32]) -> Result<GpuMesh, String> {
        unsafe { GpuMesh::upload(gl, floats, indices, mesh::SOLID_FLOATS, None) }
    }

    /// Upload a textured mesh in the 11-float layout with its diffuse texture.
    unsafe fn new_textured(gl: &glow::Context, floats: &[f32], indices: &[u32], tex: &crate::scene::TextureData) -> Result<GpuMesh, String> {
        unsafe {
            let t = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            gl.tex_image_2d(
                glow::TEXTURE_2D, 0, glow::RGBA as i32,
                tex.width as i32, tex.height as i32, 0,
                glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(tex.rgba.as_slice())),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
            // Smaller copies for far away, where this context can make them of any
            // size; without them distant textures shimmer.
            let mips = gl.version().major >= 3;
            if mips {
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            let min = if mips { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR };
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, min as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);
            GpuMesh::upload(gl, floats, indices, mesh::TEXTURED_FLOATS, Some(t))
        }
    }

    unsafe fn upload(gl: &glow::Context, floats: &[f32], indices: &[u32], layout: usize, tex: Option<glow::Texture>) -> Result<GpuMesh, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            let ibo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &f32_bytes(floats), glow::STATIC_DRAW);
            let stride = (layout * 4) as i32;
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
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, &u32_bytes(indices), glow::STATIC_DRAW);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            let mut bounds = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for v in floats.chunks_exact(layout) {
                for k in 0..3 {
                    bounds.0[k] = bounds.0[k].min(v[k]);
                    bounds.1[k] = bounds.1[k].max(v[k]);
                }
            }
            Ok(GpuMesh { vao, vbo, ibo, count: indices.len() as i32, tex, bounds })
        }
    }

    unsafe fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
            gl.delete_buffer(self.ibo);
            if let Some(t) = self.tex {
                gl.delete_texture(t);
            }
        }
    }

    /// Deletes the GL objects; `gl` must be the context that made them.
    pub fn free(&self, gl: &glow::Context) {
        unsafe { self.destroy(gl) };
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

/// All GPU objects of one view.
pub struct Renderer {
    solid: Program,
    line: Program,
    sky: Program,
    cube: GpuMesh,
    sky_vao: glow::VertexArray,
    sky_vbo: glow::Buffer,
    grid: LineBuffer,
    grid_minor: Range<usize>,
    grid_major: Range<usize>,
    grid_color: Option<Color32>,
    lines: LineBuffer,
    /// Wires need glPolygonMode, which OpenGL ES does not have.
    can_wire: bool,
    /// Of the last frame.
    pub stats: Stats,
}

/// How much of the meshes a frame drew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub meshes_drawn: usize,
    /// Left out because they are outside the view.
    pub meshes_skipped: usize,
    pub triangles: usize,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Renderer, String> {
        let version = ShaderVersion::get(gl);
        unsafe {
            let solid = Program::new(
                gl,
                version,
                SOLID_VS,
                SOLID_FS,
                &["a_pos", "a_normal", "a_tint", "a_uv"],
                &["u_mvp", "u_model", "u_normal_mat", "u_color", "u_camera", "u_light", "u_ambient", "u_fog", "u_fog_color", "u_clip", "u_box_lo", "u_box_hi", "u_hide", "u_walk", "u_tex", "u_textured"],
            )?;
            let line = Program::new(gl, version, LINE_VS, LINE_FS, &["a_pos", "a_color"], &["u_mvp", "u_model", "u_camera", "u_fade"])?;
            let sky = Program::new(
                gl,
                version,
                SKY_VS,
                SKY_FS,
                &["a_pos"],
                &["u_forward", "u_right", "u_up", "u_sky", "u_horizon", "u_ground"],
            )?;
            let (verts, idx) = mesh::unit_box();
            let floats = mesh::solid_floats(verts.iter().map(|v| (&v.pos, &v.normal, mesh::WHITE3)));
            let cube = GpuMesh::new(gl, &floats, &idx)?;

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
                solid,
                line,
                sky,
                cube,
                sky_vao,
                sky_vbo,
                grid,
                grid_minor: 0..0,
                grid_major: 0..0,
                grid_color: None,
                lines,
                can_wire: !version.is_embedded(),
                stats: Stats::default(),
            })
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_program(self.solid.program);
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
    pub fn sync_meshes(&self, gl: &glow::Context, cache: &mut MeshCache<Option<GpuMesh>>, frame: &FrameData) {
        let wanted: Vec<(u64, u64)> = frame.meshes.iter().map(|m| (m.id, m.version)).collect();
        let plan = cache.plan(&wanted);
        for h in plan.free.into_iter().flatten() {
            unsafe { h.destroy(gl) };
        }
        for (id, version) in plan.upload {
            let Some(m) = frame.meshes.iter().find(|m| m.id == id && m.version == version) else {
                continue;
            };
            let d = &m.data;
            // A texture is used only when it is valid and the mesh has one UV
            // per vertex; otherwise the mesh draws untextured.
            let tex = m.texture.as_ref().filter(|t| t.validate().is_ok() && d.uvs.len() == d.positions.len());
            let gpu = match m.data.validate() {
                Ok(()) if !m.data.indices.is_empty() => match tex {
                    Some(t) => {
                        let floats = mesh::textured_floats(
                            (0..d.positions.len()).map(|i| (&d.positions[i], &d.normals[i], d.vertex_color(i), &d.uvs[i])),
                        );
                        unsafe { GpuMesh::new_textured(gl, &floats, &d.indices, t) }.ok()
                    }
                    None => {
                        let floats = mesh::solid_floats(
                            d.positions.iter().zip(&d.normals).enumerate().map(|(i, (p, n))| (p, n, d.vertex_color(i))),
                        );
                        unsafe { GpuMesh::new(gl, &floats, &d.indices) }.ok()
                    }
                },
                _ => None,
            };
            cache.insert(id, version, gpu);
        }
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
            gl.use_program(Some(self.solid.program));
            self.solid.vec3(gl, "u_camera", frame.camera_pos.to_array());
            self.solid.vec3(gl, "u_light", frame.light_dir.to_array());
            gl.uniform_1_f32(self.solid.loc("u_ambient"), frame.ambient);
            gl.uniform_2_f32(self.solid.loc("u_fog"), frame.fog[0], frame.fog[1]);
            self.solid.vec3(gl, "u_fog_color", frame.horizon);
            // The diffuse sampler reads from texture unit 0 for the whole pass.
            gl.uniform_1_i32(self.solid.loc("u_tex"), 0);
            // Only the meshes that reach into the view.
            self.stats = Stats::default();
            let mut seen = Vec::with_capacity(frame.meshes.len());
            for m in &frame.meshes {
                let Some(Some(gpu)) = cache.get(m.id) else { continue };
                if (frame.view_proj * m.model).misses_view(gpu.bounds.0, gpu.bounds.1) {
                    self.stats.meshes_skipped += 1;
                } else {
                    self.stats.meshes_drawn += 1;
                    self.stats.triangles += gpu.count as usize / 3;
                    seen.push((m, gpu));
                }
            }
            let see_through = seen.first().is_some_and(|(m, _)| m.color[3] < 0.999);
            if !see_through {
                self.draw_meshes(gl, frame, &seen);
            }
            self.no_mesh_view(gl);
            for b in &frame.opaque {
                self.draw_solid(gl, &self.cube, &frame.view_proj, &b.model, &b.normal_mat, b.color);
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
                let middle = |(m, gpu): &(&crate::frame::MeshDraw, &GpuMesh)| {
                    let (lo, hi) = gpu.bounds;
                    let c = m.model.transform_point(crate::math::Vec3::new((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5)) - frame.camera_pos;
                    c.dot(c)
                };
                seen.sort_by(|a, b| middle(b).total_cmp(&middle(a)));
                gl.use_program(Some(self.solid.program));
                self.draw_meshes(gl, frame, &seen);
                self.no_mesh_view(gl);
            }

            // See-through boxes, back to front, not writing depth.
            if !frame.translucent.is_empty() {
                gl.use_program(Some(self.solid.program));
                for b in &frame.translucent {
                    self.draw_solid(gl, &self.cube, &frame.view_proj, &b.model, &b.normal_mat, b.color);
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

    /// The meshes, with the view's cuts and as surfaces, wires or both. The
    /// solid program must be in use.
    unsafe fn draw_meshes(&self, gl: &glow::Context, frame: &FrameData, seen: &[(&crate::frame::MeshDraw, &GpuMesh)]) {
        unsafe {
            gl.uniform_4_f32_slice(self.solid.loc("u_clip"), &frame.mesh_clip);
            self.solid.vec3(gl, "u_box_lo", frame.mesh_box[0]);
            self.solid.vec3(gl, "u_box_hi", frame.mesh_box[1]);
            self.solid.vec3(gl, "u_hide", frame.mesh_hide);
            gl.uniform_1_f32(self.solid.loc("u_walk"), frame.walkable_cos);
            let wires = if self.can_wire { frame.wires } else { Wires::Off };
            if wires != Wires::Only {
                for (m, gpu) in seen {
                    self.draw_solid(gl, gpu, &frame.view_proj, &m.model, &m.normal_mat, m.color);
                }
            }
            if wires != Wires::Off {
                gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE);
                // Edges lie on the surfaces: without the offset they win.
                gl.disable(glow::POLYGON_OFFSET_FILL);
                for (m, gpu) in seen {
                    let c = m.color;
                    let edge = if wires == Wires::Over { [0.05, 0.07, 0.10, 1.0] } else { [c[0], c[1], c[2], 1.0] };
                    self.draw_solid(gl, gpu, &frame.view_proj, &m.model, &m.normal_mat, edge);
                }
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
            }
        }
    }

    /// Boxes are never cut, hidden or coloured by the mesh view.
    unsafe fn no_mesh_view(&self, gl: &glow::Context) {
        unsafe {
            gl.uniform_4_f32(self.solid.loc("u_clip"), 0.0, 0.0, 0.0, 0.0);
            self.solid.vec3(gl, "u_box_lo", [-1e9; 3]);
            self.solid.vec3(gl, "u_box_hi", [1e9; 3]);
            self.solid.vec3(gl, "u_hide", [0.0; 3]);
            gl.uniform_1_f32(self.solid.loc("u_walk"), 2.0);
        }
    }

    unsafe fn draw_solid(&self, gl: &glow::Context, mesh: &GpuMesh, view_proj: &Mat4, model: &Mat4, normal_mat: &Mat4, color: [f32; 4]) {
        unsafe {
            if color[3] < 0.999 {
                gl.depth_mask(false);
            } else {
                gl.depth_mask(true);
            }
            self.solid.mat4(gl, "u_mvp", &(*view_proj * *model));
            self.solid.mat4(gl, "u_model", model);
            self.solid.mat4(gl, "u_normal_mat", normal_mat);
            gl.uniform_4_f32(self.solid.loc("u_color"), color[0], color[1], color[2], color[3]);
            // Bind the diffuse texture on unit 0 and flag the shader to sample it.
            match mesh.tex {
                Some(t) => {
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.uniform_1_f32(self.solid.loc("u_textured"), 1.0);
                }
                None => {
                    gl.uniform_1_f32(self.solid.loc("u_textured"), 0.0);
                    gl.bind_texture(glow::TEXTURE_2D, None);
                }
            }
            gl.bind_vertex_array(Some(mesh.vao));
            gl.draw_elements(glow::TRIANGLES, mesh.count, glow::UNSIGNED_INT, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

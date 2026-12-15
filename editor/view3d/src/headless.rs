//! Offscreen (headless) rendering through the *production* glow renderer.
//!
//! Given a glow context supplied by the host (the editor creates a windowless
//! context — nothing is ever shown on screen), this renders a [`Scene`] with the
//! exact same [`Renderer`], shaders, materials and scene pipeline the live
//! viewport uses, into an off-screen framebuffer, and returns the RGBA pixels
//! (top-left origin). It is the authorised path to visual evidence without a
//! visible window, and it is **not** the software rasteriser.

use crate::cache::MeshCache;
use crate::camera::Camera;
use crate::frame;
use crate::gl::{GpuMesh, Renderer};
use crate::scene::Scene;
use crate::style::Style;
use glow::HasContext as _;

/// Render `scene` through the production renderer into a `width`×`height`
/// off-screen framebuffer and return RGBA8 pixels (top-left origin, 4 bytes per
/// pixel). The caller owns the (windowless) glow context.
pub fn render_offscreen(
    gl: &glow::Context,
    scene: &Scene,
    camera: &Camera,
    style: &Style,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("zero-size framebuffer".into());
    }
    let aspect = width as f32 / height as f32;
    unsafe {
        // Off-screen target: a colour texture + a depth renderbuffer.
        let fbo = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        let color = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(color));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            width as i32,
            height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(color), 0);
        let depth = gl.create_renderbuffer()?;
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, width as i32, height as i32);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(fbo);
            gl.delete_texture(color);
            gl.delete_renderbuffer(depth);
            return Err(format!("framebuffer incomplete: 0x{status:x}"));
        }

        // Drive the exact production path: build the frame, sync GPU meshes,
        // paint. `paint` sets its own viewport/scissor from the callback info.
        let mut r = Renderer::new(gl)?;
        let data = frame::build(scene, camera, aspect, style, None, None);
        let mut cache: MeshCache<Option<GpuMesh>> = MeshCache::default();
        r.sync_meshes(gl, &mut cache, &data, None);
        if let Some(e) = r.texture_error() {
            eprintln!("a texture could not be shown: {e}");
        }
        let full = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, height as f32));
        let info = egui::PaintCallbackInfo {
            viewport: full,
            clip_rect: full,
            pixels_per_point: 1.0,
            screen_size_px: [width, height],
        };
        r.paint(gl, &info, &data, &cache);
        gl.flush();

        // Read the colour attachment back, flipping GL's bottom-left origin to
        // a conventional top-left image.
        let mut raw = vec![0u8; (width * height * 4) as usize];
        gl.read_buffer(glow::COLOR_ATTACHMENT0);
        gl.read_pixels(
            0,
            0,
            width as i32,
            height as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut raw)),
        );
        let row = (width * 4) as usize;
        let mut out = vec![0u8; raw.len()];
        for y in 0..height as usize {
            let dst = (height as usize - 1 - y) * row;
            out[dst..dst + row].copy_from_slice(&raw[y * row..y * row + row]);
        }

        r.destroy(gl);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.delete_framebuffer(fbo);
        gl.delete_texture(color);
        gl.delete_renderbuffer(depth);
        Ok(out)
    }
}

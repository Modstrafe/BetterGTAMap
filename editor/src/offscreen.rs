//! A window's content drawn and clicked without a window, for checks.
//!
//! The Studio's own checks (`app/uicheck.rs`) do the same with more to look at.

use eframe::{
    egui::{self, Modifiers, Pos2, Rect, Shape, Ui, Vec2},
    egui_glow,
    glow::{self, HasContext as _},
};
use std::{path::Path, sync::Arc};

pub struct Stage<'a> {
    gl: &'a Arc<glow::Context>,
    target: glow::Framebuffer,
    painter: egui_glow::Painter,
    ctx: egui::Context,
    size: [u32; 2],
    time: f64,
    /// Every text on the screen after the last frame, with its place.
    texts: Vec<(String, Rect)>,
}

fn collect(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| collect(s, clip, out)),
        Shape::Text(t) => {
            let r = t.visual_bounding_rect().intersect(clip);
            if r.is_positive() {
                out.push((t.galley.text().to_owned(), r));
            }
        }
        _ => {}
    }
}

impl<'a> Stage<'a> {
    pub fn new(gl: &'a Arc<glow::Context>, size: [u32; 2]) -> Result<Stage<'a>, String> {
        // SAFETY: the context of `gl` is current on this thread.
        let target = unsafe {
            let target = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
            let buffer = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, size[0] as i32, size[1] as i32);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(buffer));
            target
        };
        let painter = egui_glow::Painter::new(gl.clone(), "", None, true).map_err(|e| e.to_string())?;
        let ctx = egui::Context::default();
        crate::theme::apply_theme(&ctx);
        Ok(Stage { gl, target, painter, ctx, size, time: 0.0, texts: Vec::new() })
    }

    fn frame(&mut self, events: Vec<egui::Event>, draw: &mut dyn FnMut(&mut Ui)) {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(self.size[0] as f32, self.size[1] as f32))),
            time: Some(self.time),
            max_texture_side: Some(self.painter.max_texture_side()),
            events,
            ..Default::default()
        };
        let mut out = self.ctx.run_ui(input, |ui| draw(ui));
        self.texts.clear();
        for s in &out.shapes {
            collect(&s.shape, s.clip_rect, &mut self.texts);
        }
        let shapes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        // SAFETY: as above.
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target)) };
        self.painter.clear(self.size, [0.0, 0.0, 0.0, 1.0]);
        self.painter.paint_and_update_textures(self.size, out.pixels_per_point, &shapes, &mut out.textures_delta);
    }

    /// A few frames without input.
    pub fn settle(&mut self, draw: &mut dyn FnMut(&mut Ui)) {
        for _ in 0..4 {
            self.frame(Vec::new(), draw);
        }
    }

    /// Click the one thing on the screen that says exactly `text`.
    pub fn click(&mut self, text: &str, draw: &mut dyn FnMut(&mut Ui)) -> Result<(), String> {
        let found: Vec<Pos2> = self.texts.iter().filter(|(t, _)| t == text).map(|(_, r)| r.center()).collect();
        let [pos] = found[..] else { return Err(format!("\"{text}\" is on the screen {} times, not once", found.len())) };
        self.frame(vec![egui::Event::PointerMoved(pos)], draw);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }], draw);
        }
        self.time += 1.0;
        self.settle(draw);
        Ok(())
    }

    /// Whether `text` is somewhere on the screen.
    pub fn must_see(&self, text: &str) -> Result<(), String> {
        if self.texts.iter().any(|(t, _)| t.contains(text)) {
            return Ok(());
        }
        Err(format!("\"{text}\" is not on the screen, but: {:?}", self.texts.iter().map(|(t, _)| t).collect::<Vec<_>>()))
    }

    pub fn save(&self, out: Option<&Path>, name: &str) -> Result<(), String> {
        let Some(dir) = out else { return Ok(()) };
        // SAFETY: as above.
        unsafe { self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.target)) };
        let img = self.painter.read_screen_rgba(self.size);
        let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b(), 255]).collect();
        let path = dir.join(name);
        image::save_buffer(&path, &rgba, self.size[0], self.size[1], image::ColorType::Rgba8).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn destroy(mut self) {
        self.painter.destroy();
    }
}

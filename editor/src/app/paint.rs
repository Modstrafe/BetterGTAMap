//! "Colour a surface": the user says what colour a surface of the world, or of
//! a prop, is shown in. See [`crate::surfaces`].

use super::*;
use crate::surfaces::{Colours, Keys, Of};
use vodka_view3d::{Bvh, MeshInstance, Ray};

pub(super) struct Paint {
    pub colours: Colours,
    chosen: Option<(Keys, [f32; 3])>,
    /// The colour goes to everything with the texture, not to the one part.
    by_texture: bool,
    pub color: [u8; 3],
}

impl Paint {
    pub fn new() -> Paint {
        Paint { colours: Colours::load(), chosen: None, by_texture: false, color: [196, 178, 150] }
    }

    /// What the colour goes to now.
    fn of(&self) -> Option<Of> {
        let keys = self.chosen?.0;
        Some(keys.texture.filter(|_| self.by_texture).unwrap_or(keys.part))
    }
}

impl EditorApp {
    pub(super) fn toggle_paint(&mut self) {
        self.tool = if self.tool == Tool::Paint { Tool::Select } else { Tool::Paint };
        self.paint.chosen = None;
    }

    /// A click on a surface: it is chosen, and bears its colour in the window.
    pub(super) fn choose_surface(&mut self, seen: &[MeshInstance], ray: &Ray) {
        let Some(hit) = Bvh::build(seen).cast(ray, 0.0, 5000.0) else {
            return self.say_error("No surface there. The map scan has no colours of its own");
        };
        let m = &seen[hit.instance];
        let p = &mut self.paint;
        let keys = p.colours.keys(m);
        let size = m.data.bounds().map_or([0.0; 3], |(lo, hi)| [0, 1, 2].map(|k| hi[k] - lo[k]));
        let own = p.colours.get(keys.part);
        let of_texture = keys.texture.and_then(|t| p.colours.get(t));
        p.by_texture = own.is_none() && of_texture.is_some();
        if let Some(c) = own.or(of_texture) {
            p.color = c;
        }
        p.chosen = Some((keys, size));
    }

    pub(super) fn paint_window(&mut self, ctx: &egui::Context) {
        if self.tool != Tool::Paint {
            return;
        }
        let (mut open, mut done) = (true, None);
        let p = &mut self.paint;
        egui::Window::new("Colour a surface")
            .id(egui::Id::unique("colour a surface"))
            .default_pos([270.0, 340.0])
            .default_width(290.0)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                match p.chosen {
                    None => {
                        ui.label("Click a surface in the view.");
                    }
                    Some((keys, size)) => {
                        ui.label(format!(
                            "A part of {:.1} x {:.1} x {:.1} m, {}",
                            size[0],
                            size[1],
                            size[2],
                            if keys.texture.is_some() { "with a texture" } else { "in one colour" }
                        ));
                        ui.radio_value(&mut p.by_texture, false, "This part, wherever the model stands");
                        ui.add_enabled_ui(keys.texture.is_some(), |ui| ui.radio_value(&mut p.by_texture, true, "Everything with this texture"));
                        let of = p.of().unwrap_or(keys.part);
                        let has = p.colours.get(of);
                        ui.horizontal(|ui| {
                            let picked = ui.color_edit_button_srgb(&mut p.color).changed();
                            // Once coloured, it follows the picker.
                            if ui.button("Colour it").clicked() || (picked && has.is_some()) {
                                done = Some(p.colours.set(of, Some(p.color)));
                            }
                            if ui.add_enabled(has.is_some(), egui::Button::new("As it was")).clicked() {
                                done = Some(p.colours.set(of, None));
                            }
                        });
                    }
                }
                if p.colours.len() > 0 {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{} with a colour of yours", p.colours.len())).color(WEAK).small());
                        if ui.small_button("All as they were").clicked() {
                            done = Some(p.colours.clear());
                        }
                    });
                }
                ui.label(
                    egui::RichText::new("For looking, and for pictures taken here. The game shows its own colours; nothing of this is exported.")
                        .color(WEAK)
                        .small(),
                );
            });
        // Also after a click in the window, when the view does not hear the key.
        let esc = !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(Key::Escape));
        if !open || esc {
            self.tool = Tool::Select;
        }
        if let Some(r) = done {
            self.world_placed = None;
            if let Err(e) = r {
                self.say_error(format!("The colour is shown until the editor is closed: {e}"));
            }
        }
    }
}

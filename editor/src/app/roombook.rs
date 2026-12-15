//! Rooms in the library, and what is said of one that stands in the place.

use super::*;
use crate::rooms::{self, Fit, Room, Way};
use vodka_view3d::Vec3;

/// The library's category that is not one of props.
pub(super) const ROOMS: &str = "rooms";

impl EditorApp {
    /// The point of a model, in its own frame, that is put where one points at:
    /// its origin for a prop, just under the middle of the floor for a room.
    pub(super) fn anchor(&self, model: &str) -> [f32; 3] {
        match self.rooms.find(model) {
            Some(r) => [r.inside[0], r.inside[1], r.inside[2] - rooms::AIR],
            None => [0.0, 0.0, -scene3d::prop_shape(&self.lib, &self.models, model).lift()],
        }
    }

    /// The rooms of the game in pictures. The one clicked is to be added.
    pub(super) fn room_book(&mut self, ui: &mut Ui) -> Option<String> {
        let Some(list) = &self.rooms.of.list else {
            let (c, text) = match &self.rooms.of.error {
                Some(e) => (RED, e.as_str()),
                None if self.rooms.of.busy() => (AMBER, "Looking for rooms among the game's models. The first time this takes about half a minute…"),
                None => (WEAK, "Rooms come from the installed game. This is off while the world is not loaded from it."),
            };
            ui.add(egui::Label::new(egui::RichText::new(text).color(c)).wrap());
            return None;
        };
        let needle = self.lib_search.trim().to_lowercase();
        let fits = |r: &&Room| (!self.rooms.open_only || r.doorway().is_some()) && (needle.is_empty() || r.name().contains(&needle));
        let rows: Vec<usize> = list.all.iter().enumerate().filter(|(_, r)| fits(r)).map(|(i, _)| i).collect();
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.rooms.open_only, "With a way in").on_hover_text("Leaves out those closed all round");
            ui.label(egui::RichText::new(format!("{} room{}", rows.len(), if rows.len() == 1 { "" } else { "s" })).color(WEAK)).on_hover_text("Whole rooms of the game in one piece: floor, walls and ceiling are solid. None was tried in the game yet.");
            if let Some(e) = &self.rooms.of.sheet_error {
                ui.label(egui::RichText::new("No pictures").color(AMBER)).on_hover_text(e);
            }
        });
        let mut pick = None;
        let (gap, least) = (6.0, 130.0);
        let width = ui.available_width() - 14.0;
        let columns = (((width + gap) / (least + gap)) as usize).max(1);
        let cw = (width - gap * (columns - 1) as f32) / columns as f32;
        let ch = cw * rooms::CELL[1] as f32 / rooms::CELL[0] as f32;
        egui::ScrollArea::vertical().id_salt("room_scroll").auto_shrink([false, false]).show_rows(ui, ch + gap, rows.len().div_ceil(columns), |ui, lines| {
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            for line in lines {
                ui.horizontal(|ui| {
                    for &i in rows.iter().skip(line * columns).take(columns) {
                        let room = &list.all[i];
                        let (rect, r) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click_and_drag());
                        let p = ui.painter();
                        match self.rooms.of.picture(i, list.all.len()) {
                            Some((t, part)) => {
                                p.image(t, rect, part, Color32::WHITE);
                            }
                            None => {
                                p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(44, 50, 58));
                            }
                        }
                        p.text(rect.left_top() + Vec2::new(5.0, 3.0), Align2::LEFT_TOP, format!("{:.0} m²", room.area), FontId::proportional(11.5), Color32::from_white_alpha(215));
                        if r.hovered() {
                            p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
                        }
                        let way = room.doorway().map_or("closed all round".to_owned(), |o| format!("doorway {:.1} x {:.1} m", o.width, o.height));
                        let r = r.on_hover_text(format!("{:.0} m² of floor, {:.2} m high, {way}\n{}\nNot tried in the game. Click to add, or drag onto the view.", room.area, room.height, room.name()));
                        if r.clicked() {
                            pick = Some(room.name());
                        }
                        if r.drag_started() {
                            r.dnd_set_drag_payload(LibDrag(room.name()));
                        }
                    }
                });
            }
        });
        pick
    }

    /// How the selected prop stands in the world, if it is a room.
    pub(super) fn room_fit(&mut self) -> Option<(Room, Option<Fit>)> {
        let Sel::Prop(i) = self.sel else { return None };
        self.look_at_the_world(i);
        let place = &self.store.as_ref()?.premises.get(self.cur?)?.data;
        let p = place.props.get(i)?;
        let room = self.rooms.find(&p.model)?;
        let solid = self.models.get(&p.model).and_then(|m| m.collision.as_ref());
        let fit = solid.zip(self.world.as_ref()).map(|(own, w)| {
            let (at, heading) = (scene3d::prop_origin(p.offset), p.heading as f32);
            // Asked in every frame, and nothing has moved in most of them.
            if let Some((m, a, h, fit)) = self.fit_of.as_ref().filter(|_| self.sight.is_some()) {
                if *m == p.model && *a == at && *h == heading {
                    return *fit;
                }
            }
            let own = |r: &vodka_view3d::Ray| own.cast(r, at, heading);
            let seen = self.sight.as_ref().map_or(0, |s| s.within(room, at, heading, own).0);
            let fit = Fit { seen, ..rooms::fit(room, at, heading, own, |r| w.collision.cast(r, place.position)) };
            self.fit_of = Some((p.model.clone(), at, heading, fit));
            fit
        });
        Some((room.clone(), fit))
    }

    /// Moves the selected room to the nearest spot where it stands clear.
    pub(super) fn clear_the_room(&mut self, i: usize, room: &Room) {
        self.look_at_the_world(i);
        let found = (|| {
            let place = &self.store.as_ref()?.premises.get(self.cur?)?.data;
            let p = place.props.get(i)?;
            let model = self.models.get(&p.model)?;
            let (own, w) = (model.collision.as_ref()?, self.world.as_ref()?);
            let world = |r: &vodka_view3d::Ray| w.collision.cast(r, place.position);
            Some(rooms::clear_spot(room, |r, at, h| own.cast(r, at, h), scene3d::prop_origin(p.offset), p.heading as f32, 1.5, world, self.sight.as_ref()))
        })();
        match found {
            None => self.say_error("The world or the room is not loaded yet"),
            Some(None) => self.say_error(format!("No clear spot within {:.0} m: move the room elsewhere and try again", rooms::SEARCH)),
            Some(Some((at, heading))) => {
                if let Some(p) = self.cur_doc().and_then(|d| d.data.props.get_mut(i)) {
                    p.offset = scene3d::drop_offset(at);
                    p.heading = heading as f64;
                }
                self.say("The room stands clear, with a way in");
            }
        }
    }

    /// Gets ready what one sees of the world, when prop `i` is a room.
    fn look_at_the_world(&mut self, i: usize) {
        let model = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)?.data.props.get(i)).map(|p| p.model.as_str());
        if model.and_then(|m| self.rooms.find(m)).is_none() {
            return;
        }
        let world = self.world_placed.as_ref().map(|w| w.1.clone());
        if !self.sight.as_ref().zip(world.as_ref()).is_some_and(|(s, w)| s.is_of(w)) {
            self.sight = world.map(rooms::Sight::new);
            self.fit_of = None;
        }
    }

    /// Puts the camera into the room that is prop `i`, its back to the doorway.
    pub(super) fn look_into_room(&mut self, i: usize, room: &Room) {
        let Some(p) = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)?.data.props.get(i)) else { return };
        let heading = p.heading as f32;
        let place = |v: [f32; 3]| Vec3::from(v).rotated_z(heading) + Vec3::from(scene3d::prop_origin(p.offset));
        let (from, way) = match room.doorway() {
            Some(o) => ([o.at[0] - o.out[0] * 0.5, o.at[1] - o.out[1] * 0.5, room.floor], [-o.out[0], -o.out[1]]),
            None => (room.inside, [0.0, 1.0]),
        };
        if let Some(saved) = self.top_view.take() {
            self.view3d.camera = saved;
        }
        // A heading of 0 looks north and grows to the left.
        let turn = (-way[0]).atan2(way[1]).to_degrees();
        self.view3d.camera.look_from(place(from) + Vec3::new(0.0, 0.0, 1.6), turn + heading);
    }
}

/// What is known of a room where it stands, in two lines with their colours.
pub(super) fn describe(fit: Option<Fit>) -> [(Color32, String); 2] {
    let Some(f) = fit else {
        return [(WEAK, "Not checked: the world or the room is not loaded".into()), (WEAK, "-".into())];
    };
    let inside = match f.blocked {
        0 if f.is_clear() => (GREEN, "Nothing of the world is in it".to_owned()),
        0 => (AMBER, "Something one sees but does not bump into is in it: plants or a bit of ground, for example".to_owned()),
        n => (RED, format!("The world reaches into it, at {:.0} % of what was looked at", (n as f32 * 100.0 / f.looked.max(1) as f32).max(1.0))),
    };
    let way = match f.way {
        Way::NoDoorway => (AMBER, "None: it is closed all round".to_owned()),
        Way::Blocked => (RED, "Something stands before the doorway".to_owned()),
        Way::Out { width, step: None } => (RED, format!("{width:.1} m wide, but there is no ground before it")),
        Way::Out { width, step: Some(s) } if s.abs() < 0.35 => (GREEN, format!("{width:.1} m wide, {:.0} cm {} the ground", s.abs() * 100.0, if s < 0.0 { "under" } else { "over" })),
        Way::Out { width, step: Some(s) } => (AMBER, format!("{width:.1} m wide, but {:.1} m {} the ground", s.abs(), if s < 0.0 { "under" } else { "over" })),
    };
    [inside, way]
}

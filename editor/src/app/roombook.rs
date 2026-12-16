//! Rooms in the library, and what is said of one that stands in the place.

use super::*;
use crate::rooms::{self, Fit, Passage, Room, Way};
use vodka_view3d::Vec3;

/// The library's category that is not one of props.
pub(super) const ROOMS: &str = "rooms";

/// What a room's opening can lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum To {
    /// Another room, by its number among the props.
    Room(usize),
    /// A door of the property.
    Door(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Of {
    Room,
    /// A door of a building; `walled`: the wall goes on behind it.
    Building {
        walled: bool,
    },
}

/// Something a room can be joined to.
#[derive(Clone, Debug)]
pub(super) struct Offer {
    pub to: To,
    pub label: String,
    passage: Passage,
}

impl Offer {
    pub fn width(&self) -> f32 {
        self.passage.width
    }

    /// The eye and the heading of who looks through it from `away` metres before it.
    pub fn seen_from(&self, away: f32) -> (Vec3, f32) {
        let p = &self.passage;
        (p.at - p.out * away + Vec3::new(0.0, 0.0, 1.6), (-p.out.x).atan2(p.out.y).to_degrees())
    }
}

/// What the selected room is joined to.
#[derive(Clone, Debug, Default)]
pub(super) struct Joints {
    /// In words, and what it is of.
    pub with: Vec<(String, Of)>,
    /// No doorway is left to come in by, in this room or in those joined to it.
    pub shut: bool,
    pub offers: Vec<Offer>,
}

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
            ui.label(egui::RichText::new(format!("{} room{}", rows.len(), if rows.len() == 1 { "" } else { "s" })).color(WEAK))
                .on_hover_text("Whole rooms of the game in one piece: floor, walls and ceiling are solid. None was tried in the game yet.");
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
                        p.text(
                            rect.left_top() + Vec2::new(5.0, 3.0),
                            Align2::LEFT_TOP,
                            format!("{:.0} m²", room.area),
                            FontId::proportional(11.5),
                            Color32::from_white_alpha(215),
                        );
                        if r.hovered() {
                            p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
                        }
                        let way = room.doorway().map_or("closed all round".to_owned(), |o| format!("doorway {:.1} x {:.1} m", o.width, o.height));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), format!("{way}, {:.0} m²", room.area)));
                        let r = r.on_hover_text(format!(
                            "{:.0} m² of floor, {:.2} m high, {way}\n{}\nNot tried in the game. Click to add, or drag onto the view.",
                            room.area,
                            room.height,
                            room.name()
                        ));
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
        // A doorway that leads into another room is no way in.
        let taken = self.joined(i);
        let open =
            Room { openings: room.openings.iter().enumerate().filter(|(n, _)| !taken.iter().any(|t| t.0 == *n)).map(|(_, o)| *o).collect(), ..room.clone() };
        let fit = solid.zip(self.world.as_ref()).map(|(own, w)| {
            let (at, heading) = (scene3d::prop_origin(p.offset), p.heading as f32);
            // Asked in every frame, and nothing has moved in most of them.
            let mut asked: Vec<_> = self.rooms_but(i).map(|(_, p, _)| (p.model.clone(), p.offset, p.heading)).collect();
            asked.push((p.model.clone(), p.offset, p.heading));
            let asked = (asked, open.openings.len());
            if let Some((a, fit)) = self.fit_of.as_ref().filter(|_| self.sight.is_some()) {
                if *a == asked {
                    return (asked, *fit);
                }
            }
            let own = |r: &vodka_view3d::Ray| own.cast(r, at, heading);
            let seen = self.sight.as_ref().map_or(0, |s| s.within(room, at, heading, own).0);
            let fit = Fit { seen, ..rooms::fit(&open, at, heading, own, |r| self.around(i, r, w.collision.cast(r, place.position))) };
            (asked, fit)
        });
        let room = room.clone();
        self.fit_of = fit;
        Some((room, self.fit_of.as_ref().map(|f| f.1)))
    }

    /// Moves the selected room to the nearest spot where it stands clear.
    pub(super) fn clear_the_room(&mut self, i: usize, room: &Room) {
        self.look_at_the_world(i);
        let found = (|| {
            let place = &self.store.as_ref()?.premises.get(self.cur?)?.data;
            let p = place.props.get(i)?;
            let model = self.models.get(&p.model)?;
            let (own, w) = (model.collision.as_ref()?, self.world.as_ref()?);
            let world = |r: &vodka_view3d::Ray| self.around(i, r, w.collision.cast(r, place.position));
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

    /// The rooms of the place, but for prop `i`.
    fn rooms_but(&self, i: usize) -> impl Iterator<Item = (usize, &Prop, &Room)> {
        let props = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map_or(&[][..], |d| &d.data.props);
        props.iter().enumerate().filter(move |(n, _)| *n != i).filter_map(|(n, p)| Some((n, p, self.rooms.find(&p.model)?)))
    }

    /// What a ray meets first: `met` of the world, or a room that is not prop `i`.
    fn around(&self, i: usize, ray: &vodka_view3d::Ray, met: Option<crate::collision::Met>) -> Option<crate::collision::Met> {
        self.rooms_but(i).fold(met, |met, (_, p, _)| {
            let solid = self.models.get(&p.model).and_then(|m| m.collision.as_ref());
            crate::collision::nearer(ray, met, solid.and_then(|s| s.cast(ray, scene3d::prop_origin(p.offset), p.heading as f32)))
        })
    }

    /// The doors of the place of which one knows the way they face, as ways into
    /// their building. The floor is the one behind the door, where it was measured.
    fn doors_in(&self) -> impl Iterator<Item = (usize, &Door, Passage)> {
        let place = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map(|d| &d.data);
        place.into_iter().flat_map(|place| {
            place.doors.iter().enumerate().filter_map(|(n, d)| {
                let known = d.survey(place.position);
                let up = known.as_ref().map_or(0.0, |r| r.step.unwrap_or(0.0).max(r.sill)) as f32;
                // Kept 1 m above the foot, and so is the place above the ground.
                let [x, y, z] = d.offset.map(|v| v as f32);
                let out = Vec3::new(0.0, -1.0, 0.0).rotated_z(d.heading? as f32);
                let width = known.and_then(|r| r.size).map_or(0.9, |s| s[0] as f32);
                Some((n, d, Passage { at: Vec3::new(x, y, z + up + rooms::AIR), out, width }))
            })
        })
    }

    /// Which openings of the room that is prop `i` lead to what.
    fn joined(&self, i: usize) -> Vec<(usize, To)> {
        let Some((_, p, room)) = self.rooms_but(usize::MAX).find(|r| r.0 == i) else { return Vec::new() };
        let own = room.ways(scene3d::prop_origin(p.offset), p.heading as f32);
        let others: Vec<(To, Passage)> = self
            .rooms_but(i)
            .flat_map(|(n, p, r)| {
                r.ways(scene3d::prop_origin(p.offset), p.heading as f32)
                    .into_iter()
                    .zip(&r.openings)
                    .filter(|(_, o)| o.is_doorway())
                    .map(move |(w, _)| (To::Room(n), w))
            })
            .chain(self.doors_in().map(|(n, _, w)| (To::Door(n), w)))
            .collect();
        own.iter().enumerate().filter_map(|(n, w)| Some((n, others.iter().find(|(_, o)| o.meets(w))?.0))).collect()
    }

    /// What the room that is prop `i` is joined to, and what it could be.
    pub(super) fn joints(&self, i: usize) -> Joints {
        let named = |p: &Prop, r: &Room| if p.label.is_empty() { r.label() } else { p.label.clone() };
        let door = |d: &Door| format!("the door \"{}\"", d.label);
        let place = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map(|d| &d.data);
        let own = self.rooms_but(usize::MAX).find(|r| r.0 == i).map_or_else(Vec::new, |(_, p, r)| r.ways(scene3d::prop_origin(p.offset), p.heading as f32));
        let with = self
            .joined(i)
            .iter()
            .filter_map(|(k, to)| {
                Some(match *to {
                    To::Room(n) => (self.rooms_but(i).find(|r| r.0 == n).map(|(_, p, r)| named(p, r))?, Of::Room),
                    To::Door(n) => {
                        let (_, d, way) = self.doors_in().find(|d| d.0 == n)?;
                        let wall = |r: &vodka_view3d::Ray| self.world.as_ref()?.collision.cast_map(r, place?.position);
                        (door(d), Of::Building { walled: way.is_walled(&own[*k], wall) })
                    }
                })
            })
            .collect();
        // From room to room, until one has a way out.
        let (mut seen, mut next, mut shut) = (vec![i], vec![i], true);
        while let Some(n) = next.pop().filter(|_| shut) {
            let joined = self.joined(n);
            let openings = self.rooms_but(usize::MAX).find(|r| r.0 == n).map_or(&[][..], |r| &r.2.openings);
            shut = !joined.iter().any(|(_, t)| matches!(t, To::Door(_)))
                && !openings.iter().enumerate().any(|(k, o)| o.is_doorway() && !joined.iter().any(|j| j.0 == k));
            for (_, t) in joined {
                if let To::Room(m) = t {
                    if !seen.contains(&m) {
                        seen.push(m);
                        next.push(m);
                    }
                }
            }
        }
        let mut offers = Vec::new();
        for (n, p, r) in self.rooms_but(i) {
            let taken = self.joined(n);
            let ways = r.ways(scene3d::prop_origin(p.offset), p.heading as f32);
            for (k, w) in ways.into_iter().enumerate().filter(|(k, _)| r.openings[*k].is_doorway() && !taken.iter().any(|t| t.0 == *k)) {
                offers.push(Offer {
                    to: To::Room(n),
                    label: format!(
                        "{}: the doorway of {:.1} m{}",
                        named(p, r),
                        w.width,
                        if r.openings.len() > 1 { format!(" ({})", k + 1) } else { String::new() }
                    ),
                    passage: w,
                });
            }
        }
        let doors: Vec<_> = self.doors_in().collect();
        for (n, d, w) in doors {
            if !self.rooms_but(usize::MAX).any(|r| self.joined(r.0).iter().any(|j| j.1 == To::Door(n))) {
                offers.push(Offer { to: To::Door(n), label: format!("Behind {}", door(d)), passage: w });
            }
        }
        Joints { with, shut, offers }
    }

    /// Moves the room that is prop `i` so that one of its doorways leads to
    /// what is offered.
    pub(super) fn join_room(&mut self, i: usize, room: &Room, offer: &Offer) {
        // What it was joined to before it leaves behind.
        let like = |o: &rooms::Opening| (o.width - offer.passage.width).abs();
        let own = room.openings.iter().filter(|o| o.is_doorway()).min_by(|a, b| like(a).total_cmp(&like(b))).copied();
        let Some(own) = own else {
            self.say_error("This room has no doorway");
            return;
        };
        // A building's wall is as thick as it is: behind it, where the least of
        // it is in the room.
        let behind: &[f32] = if matches!(offer.to, To::Door(_)) { &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, rooms::BEHIND] } else { &[0.0] };
        let mut best: Option<(usize, [f32; 3], f32)> = None;
        for b in behind {
            let (at, heading) = room.against(&own, &offer.passage, *b);
            let wrong = self.fit_there(i, room, at, heading).map_or(0, |f| f.blocked + f.seen);
            if best.is_none_or(|b| wrong < b.0) {
                best = Some((wrong, at, heading));
            }
        }
        if let Some((_, at, heading)) = best {
            self.set_prop(i, at, heading);
            self.say(format!("Joined: {}", offer.label));
        }
    }

    fn set_prop(&mut self, i: usize, at: [f32; 3], heading: f32) {
        if let Some(p) = self.cur_doc().and_then(|d| d.data.props.get_mut(i)) {
            p.offset = scene3d::drop_offset(at);
            p.heading = heading as f64;
        }
    }

    /// How the room that is prop `i` would stand elsewhere.
    fn fit_there(&self, i: usize, room: &Room, at: [f32; 3], heading: f32) -> Option<Fit> {
        let place = &self.store.as_ref()?.premises.get(self.cur?)?.data;
        let solid = self.models.get(&place.props.get(i)?.model)?.collision.as_ref()?;
        let w = self.world.as_ref()?;
        let own = |r: &vodka_view3d::Ray| solid.cast(r, at, heading);
        let seen = self.sight.as_ref().map_or(0, |s| s.within(room, at, heading, own).0);
        Some(Fit { seen, ..rooms::fit(room, at, heading, own, |r| self.around(i, r, w.collision.cast(r, place.position))) })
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
pub(super) fn describe(fit: Option<Fit>, joints: &Joints) -> [(Color32, String); 2] {
    let Some(f) = fit else {
        return [(WEAK, "Not checked: the world or the room is not loaded".into()), (WEAK, "-".into())];
    };
    let behind = joints.with.iter().any(|w| w.1 != Of::Room);
    let inside = match f.blocked {
        0 if f.is_clear() && behind && f.roofed < 0.95 => {
            (AMBER, format!("Nothing of the world is in it, but {:.0} % of it has no roof of the building over it: it sticks out", (1.0 - f.roofed) * 100.0))
        }
        0 if f.is_clear() => (GREEN, "Nothing of the world is in it".to_owned()),
        0 => (AMBER, "Something one sees but does not bump into is in it: plants or a bit of ground, for example".to_owned()),
        n => (RED, format!("The world reaches into it, at {:.0} % of what was looked at", (n as f32 * 100.0 / f.looked.max(1) as f32).max(1.0))),
    };
    let way = match f.way {
        _ if joints.with.iter().any(|w| w.1 == Of::Building { walled: true }) => {
            (RED, "None: the wall goes on behind the door, so there is no opening to the room".to_owned())
        }
        _ if joints.shut && !joints.with.is_empty() => (RED, "None: neither this room nor those joined to it have a doorway left".to_owned()),
        Way::NoDoorway if behind => (AMBER, "Through the door, once something can open it".to_owned()),
        Way::NoDoorway if !joints.with.is_empty() => (GREEN, "Through what it is joined to".to_owned()),
        Way::NoDoorway => (AMBER, "None: it is closed all round".to_owned()),
        Way::Blocked => (RED, "Something stands before the doorway".to_owned()),
        Way::Out { width, step: None } => (RED, format!("{width:.1} m wide, but there is no ground before it")),
        Way::Out { width, step: Some(s) } if s.abs() < 0.35 => {
            (GREEN, format!("{width:.1} m wide, {:.0} cm {} the ground", s.abs() * 100.0, if s < 0.0 { "under" } else { "over" }))
        }
        Way::Out { width, step: Some(s) } => (AMBER, format!("{width:.1} m wide, but {:.1} m {} the ground", s.abs(), if s < 0.0 { "under" } else { "over" })),
    };
    [inside, way]
}

//! Entrances that move the player to a spot inside and back: placed by clicks
//! in the 3D view, listed beside the property's doors, and drawn as circles.

use super::*;
use crate::transitions::{self, Transition};
use vodka_view3d::{Line, Marker, MarkerKind};

const WAY_IN: Color32 = ACCENT;
const ARRIVES: Color32 = Color32::from_rgb(176, 148, 236);
const WAY_OUT: Color32 = AMBER;

/// A place of one entrance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    /// Where one stands to go in.
    Entrance,
    /// Where the player arrives.
    Inside,
    /// Where one stands to go back out.
    Exit,
}

impl Spot {
    pub fn banner(self) -> &'static str {
        match self {
            Spot::Entrance => "Click where one stands to go in   (Esc: cancel)",
            Spot::Inside => "Click the floor where the player arrives; fly there first, the keys work   (Esc: cancel)",
            Spot::Exit => "Click where one stands to go back out   (Esc: cancel)",
        }
    }
}

#[derive(Default)]
pub(super) struct Entrances {
    /// The first click of a new one: the property, the place and the heading
    /// the player comes out with.
    begun: Option<(usize, [f64; 3], f64)>,
    /// Scroll to the last one: it was just made, or the list just opened.
    show: bool,
    /// The list was all open in the last frame.
    open: bool,
}

/// Where a person is put who looks from `heading` at a place: whole degrees.
fn whole(heading: f64) -> f64 {
    geom::wrap_heading(heading.round())
}

fn new_id(list: &[Transition]) -> String {
    (1..).map(|n| format!("entrance-{n}")).find(|id| list.iter().all(|t| t.id != *id)).unwrap_or_default()
}

/// Puts one place of an entrance somewhere else; `view` is where the camera
/// looks. `Err`, with the list as it was: the mod would refuse the result.
fn put(list: &mut [Transition], n: usize, spot: Spot, at: [f64; 3], view: f64) -> Result<(), String> {
    let Some(old) = list.get(n).cloned() else { return Err("That entrance is gone".into()) };
    let t = &mut list[n];
    match spot {
        // Whoever places it looks at the entrance: out is towards them.
        Spot::Entrance => (t.entrance, t.entrance_heading) = (at, whole(view + 180.0)),
        Spot::Inside => {
            // A way out of its own stays as far from it as it was.
            let by = [0, 1, 2].map(|k| at[k] - t.inside[k]);
            (t.inside, t.inside_heading) = (at, whole(view));
            t.exit = t.exit.map(|e| [0, 1, 2].map(|k| geom::snap(e[k] + by[k], 0.01)));
        }
        Spot::Exit => t.exit = Some(at),
    }
    let checked = wrong(list);
    if checked.is_some() {
        list[n] = old;
    }
    checked.map_or(Ok(()), Err)
}

/// What the mod would refuse about the list.
fn wrong(list: &[Transition]) -> Option<String> {
    let all = serde_json::Value::Array(list.iter().map(Transition::to_json).collect());
    transitions::parse(&all).err()
}

/// Circles where one stands, arrows where the player looks, and a line from
/// the entrance to where it leads. An offset is the height of a player's
/// middle, and the scene's origin is 1 m under the place's: feet are there.
pub(super) fn overlay(list: &[Transition]) -> (Vec<Line>, Vec<Marker>) {
    let (mut lines, mut marks) = (Vec::new(), Vec::new());
    for t in list {
        let feet = |p: [f64; 3]| p.map(|x| x as f32);
        let mut add = |from: [f32; 3], to: [f32; 3], color| lines.push(Line { from, to, color, on_top: true });
        let mut circle = |at: [f32; 3], r: f64, color| {
            let on = |k: usize| {
                let (s, c) = (k as f32 * std::f32::consts::TAU / 32.0).sin_cos();
                [at[0] + c * r as f32, at[1] + s * r as f32, at[2] + 0.03]
            };
            for k in 0..32 {
                add(on(k), on(k + 1), color);
            }
        };
        let (from, to) = (feet(t.entrance), feet(t.inside));
        let out = feet(t.exit.unwrap_or(t.inside));
        circle(from, t.entrance_radius, WAY_IN);
        circle(out, t.exit_radius, WAY_OUT);
        let mut arrow = |at: [f32; 3], heading: f64, color| {
            let way = |turn: f64, far: f64| {
                let [x, y] = geom::rotate([0.0, far], heading + turn);
                [at[0] + x as f32, at[1] + y as f32, at[2] + 1.0]
            };
            let tip = way(0.0, 0.9);
            add(at, [at[0], at[1], at[2] + 1.8], color);
            add(way(0.0, 0.0), tip, color);
            add(way(18.0, 0.65), tip, color);
            add(way(-18.0, 0.65), tip, color);
        };
        arrow(from, t.entrance_heading, WAY_IN);
        arrow(to, t.inside_heading, ARRIVES);
        add([from[0], from[1], from[2] + 1.0], [to[0], to[1], to[2] + 1.0], ARRIVES);
        let name = if t.label.is_empty() { &t.id } else { &t.label };
        let mut mark = |position, says: &str, color| {
            marks.push(Marker { kind: MarkerKind::Spot, position, heading: 0.0, label: format!("{name}: {says}"), color });
        };
        mark(from, "way in", WAY_IN);
        if t.exit.is_some() {
            mark(to, "arrives here", ARRIVES);
            mark(out, "way out", WAY_OUT);
        } else {
            mark(to, "arrives here, way out", ARRIVES);
        }
    }
    (lines, marks)
}

/// The same seen from above; `scale` is points to a metre.
pub(super) fn plan(painter: &egui::Painter, list: &[Transition], scale: f64, to: impl Fn([f64; 2]) -> Pos2) {
    let font = FontId::proportional(11.5);
    for t in list {
        let flat = |p: [f64; 3]| [p[0], p[1]];
        let exit = t.exit.unwrap_or(t.inside);
        let (from, inside) = (to(flat(t.entrance)), to(flat(t.inside)));
        painter.extend(Shape::dashed_line(&[from, inside], Stroke::new(1.0, ARRIVES), 6.0, 4.0));
        painter.circle_stroke(from, (t.entrance_radius * scale) as f32, Stroke::new(1.5, WAY_IN));
        painter.circle_stroke(to(flat(exit)), (t.exit_radius * scale) as f32, Stroke::new(1.5, WAY_OUT));
        for (at, heading, color) in [(from, t.entrance_heading, WAY_IN), (inside, t.inside_heading, ARRIVES)] {
            let [x, y] = geom::rotate([0.0, 1.0], heading);
            painter.circle_filled(at, 3.0, color);
            painter.arrow(at, Vec2::new(x as f32, -y as f32) * 18.0, Stroke::new(2.0, color));
        }
        let name = if t.label.is_empty() { &t.id } else { &t.label };
        painter.text(from + Vec2::new(8.0, 8.0), Align2::LEFT_TOP, name, font.clone(), WAY_IN);
        painter.text(inside + Vec2::new(8.0, 8.0), Align2::LEFT_TOP, format!("{name}: arrives"), font.clone(), ARRIVES);
    }
}

impl EditorApp {
    /// A click in the 3D view that says where `spot` of entrance `n` is; of a
    /// new one when there is no `n`. `hit` is what one would stand on.
    pub(super) fn place_spot(&mut self, n: Option<usize>, spot: Spot, hit: Option<[f32; 3]>) {
        let Some(hit) = hit else { return self.say_error("Nothing there to stand on") };
        let at = hit.map(|x| geom::snap(f64::from(x), 0.01));
        let view = f64::from(self.view3d.camera.heading);
        let Some(ci) = self.cur else { return };
        let Some(doc) = self.store.as_mut().and_then(|s| s.premises.get_mut(ci)) else { return };
        let list = &mut doc.data.transitions;
        let begun = self.entrances.begun.filter(|b| b.0 == ci);
        let done = match (n, spot, begun) {
            (Some(n), ..) => put(list, n, spot, at, view).map(|()| "Placed"),
            (None, Spot::Inside, Some((_, entrance, entrance_heading))) => {
                list.push(Transition {
                    id: new_id(list),
                    label: format!("Entrance {}", list.len() + 1),
                    everyone: false,
                    entrance,
                    entrance_heading,
                    entrance_radius: transitions::NORMAL_RADIUS,
                    inside: at,
                    inside_heading: whole(view),
                    exit: None,
                    exit_radius: transitions::NORMAL_RADIUS,
                    extra: Default::default(),
                });
                let bad = wrong(list);
                if bad.is_some() {
                    list.pop();
                }
                bad.map_or(Ok("Added the entrance; its name and who may use it are under \"Entrances\" on the right"), Err)
            }
            (None, ..) => {
                self.entrances.begun = Some((ci, at, whole(view + 180.0)));
                self.tool = Tool::Spot(None, Spot::Inside);
                return;
            }
        };
        match done {
            Ok(says) => {
                self.entrances.begun = None;
                self.entrances.show = n.is_none();
                self.tool = Tool::Select;
                self.say(says);
            }
            // The tool stays in hand: the next click may be right.
            Err(why) => self.say_error(why),
        }
    }

    /// The camera goes where the player would stand, looking where they would.
    fn look_from_spot(&mut self, at: [f64; 3], heading: f64) {
        self.settings.plan_view = false;
        if let Some(saved) = self.top_view.take() {
            self.view3d.camera = saved;
        }
        let eye = vodka_view3d::Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32 + 1.6);
        self.view3d.camera.look_from(eye, heading as f32);
    }

    pub(super) fn entrances_panel(&mut self, ui: &mut Ui) {
        let Some(ci) = self.cur else { return };
        let asked = self.focus_field == Some("transitions");
        let made = std::mem::take(&mut self.entrances.show);
        let player = self.live.player().map(|p| (p.position, p.heading));
        let status = self.caps.find("interior.transition").map(|c| c.status.label());
        let tool = self.tool;
        let Some(doc) = self.store.as_mut().and_then(|s| s.premises.get_mut(ci)) else { return };
        let place = &mut doc.data;
        let position = place.position;
        let (mut take, mut look, mut failed) = (None, None, None);
        let header = egui::CollapsingHeader::new(format!("Entrances ({})", place.transitions.len()))
            .id_salt("entrances")
            .default_open(!place.transitions.is_empty())
            .open((asked || made).then_some(true))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Who stands in the circle is moved inside, and back the same way. It is a move: no door opens.").color(WEAK).small(),
                );
                if let Some(s) = status {
                    ui.label(egui::RichText::new(format!("The mod: {s}")).color(WEAK).small());
                }
                // A list that cannot be read is kept as it is until it is thrown away here.
                if let Some(why) = place.extra.get("transitions").and_then(|v| transitions::parse(v).err()) {
                    ui.colored_label(RED, format!("The file's entrances cannot be used. {why}"));
                    if ui.button("Throw them away").clicked() {
                        place.extra.shift_remove("transitions");
                    }
                    return;
                }
                let mut remove = None;
                for n in 0..place.transitions.len() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let before = place.transitions[n].clone();
                        let t = &mut place.transitions[n];
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut t.label).id_salt(("entrance", n)).char_limit(40).desired_width(130.0).hint_text("Label"));
                            if ui.small_button("Remove").clicked() {
                                remove = Some(n);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("For");
                            ui.selectable_value(&mut t.everyone, false, "the owner")
                                .on_hover_text("Only after the property is bought. The way out is open to everyone");
                            ui.selectable_value(&mut t.everyone, true, "everyone");
                        });
                        let mut here = None;
                        let mut row = |ui: &mut Ui, name: &str, color, spot, at: [f64; 3], heading: f64| {
                            ui.horizontal(|ui| {
                                ui.add_sized([58.0, 18.0], egui::Label::new(egui::RichText::new(name).color(color)));
                                if ui.selectable_label(tool == Tool::Spot(Some(n), spot), "Place").on_hover_text("Then click the spot in the 3D view").clicked()
                                {
                                    take = Some(Tool::Spot(Some(n), spot));
                                }
                                if ui.small_button("Look").on_hover_text("Look from there, as the player would").clicked() {
                                    look = Some((at, heading));
                                }
                                if let Some((p, h)) = player {
                                    if ui.small_button("Here").on_hover_text("Where the player stands in the game now").clicked() {
                                        here = Some((spot, [0, 1, 2].map(|k| geom::snap(p[k] - position[k], 0.01)), h));
                                    }
                                }
                                ui.label(egui::RichText::new(at.map(|x| format!("{x:.1}")).join(" ")).color(WEAK).small());
                            });
                        };
                        row(ui, "Way in", WAY_IN, Spot::Entrance, t.entrance, t.entrance_heading + 180.0);
                        row(ui, "Arrives", ARRIVES, Spot::Inside, t.inside, t.inside_heading);
                        if let Some(e) = t.exit {
                            row(ui, "Way out", WAY_OUT, Spot::Exit, e, t.inside_heading);
                        }
                        if let Some((spot, at, heading)) = here {
                            // In the game one looks where the player will look.
                            let view = if spot == Spot::Entrance { heading + 180.0 } else { heading };
                            failed = put(&mut place.transitions, n, spot, at, view).err();
                        }
                        let t = &mut place.transitions[n];
                        let turn = |h: &mut f64, ui: &mut Ui, name: &str| {
                            if ui.add(egui::DragValue::new(h).speed(1.0).max_decimals(0).suffix("°").prefix(name)).changed() {
                                *h = geom::wrap_heading(*h);
                            }
                        };
                        let circle = |r: &mut f64, ui: &mut Ui, name: &str| {
                            ui.add(
                                egui::DragValue::new(r)
                                    .speed(0.05)
                                    .range(transitions::MIN_RADIUS..=transitions::MAX_RADIUS)
                                    .fixed_decimals(1)
                                    .suffix(" m")
                                    .prefix(name),
                            );
                        };
                        ui.horizontal(|ui| {
                            turn(&mut t.entrance_heading, ui, "looks, outside ");
                            turn(&mut t.inside_heading, ui, "inside ");
                        });
                        ui.horizontal(|ui| {
                            circle(&mut t.entrance_radius, ui, "circle, in ");
                            circle(&mut t.exit_radius, ui, "out ");
                        });
                        let mut own = t.exit.is_some();
                        if ui.checkbox(&mut own, "The way out is elsewhere").on_hover_text("Off: the way out is where the player arrives").changed() {
                            if own {
                                take = Some(Tool::Spot(Some(n), Spot::Exit));
                            } else {
                                t.exit = None;
                            }
                        }
                        // A circle may not grow over the other one.
                        if place.transitions[n] != before {
                            if let Some(why) = wrong(&place.transitions) {
                                place.transitions[n] = before;
                                failed = Some(why);
                            }
                        }
                    });
                }
                if let Some(n) = remove {
                    place.transitions.remove(n);
                    take = Some(Tool::Select);
                }
                let room = place.transitions.len() < transitions::MAX_PER_PROPERTY;
                let add = ui.add_enabled(room, egui::Button::new("Add an entrance").selected(matches!(tool, Tool::Spot(None, _))));
                if add
                    .on_hover_text("Two clicks in the 3D view: where one goes in, then where the player arrives")
                    .on_disabled_hover_text("A property has at most 8")
                    .clicked()
                {
                    take = Some(Tool::Spot(None, Spot::Entrance));
                }
            });
        if asked {
            self.focus("transitions", &header.header_response);
        }
        // The list is under the fold: what was opened or made comes into view.
        if let Some(body) = header.body_response.filter(|_| made) {
            let all = header.header_response.rect.union(body.rect);
            let low = Rect::from_min_max(Pos2::new(all.left(), all.top().max(all.bottom() - 320.0)), all.max);
            ui.scroll_to_rect(low, None);
            self.entrances.show = made && header.openness < 1.0;
        }
        self.entrances.show |= header.header_response.clicked() && !self.entrances.open;
        self.entrances.open = header.openness >= 1.0;
        if let Some(t) = take {
            // The same button again puts the tool away.
            self.tool = if t == tool { Tool::Select } else { t };
            self.entrances.begun = None;
            if self.tool != Tool::Select {
                self.settings.plan_view = false;
            }
        }
        if let Some((at, heading)) = look {
            self.look_from_spot(at, heading);
        }
        if let Some(why) = failed {
            self.say_error(why);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(id: &str) -> Transition {
        transitions::parse(&serde_json::json!([{
            "id": id, "label": "Front", "entrance": { "offset": [0, -4, 0] }, "inside": { "offset": [0, 0, 40], "heading": 90 },
            "exit": { "offset": [0, -3, 40] }
        }]))
        .unwrap()
        .remove(0)
    }

    #[test]
    fn a_spot_is_put_where_the_click_is_and_looks_the_right_way() {
        let mut l = [one("a")];
        // Looking north at the entrance: the player comes out looking south.
        put(&mut l, 0, Spot::Entrance, [1.0, -6.0, 0.0], 0.4).unwrap();
        assert_eq!((l[0].entrance, l[0].entrance_heading), ([1.0, -6.0, 0.0], 180.0));
        // The way out goes with the room.
        put(&mut l, 0, Spot::Inside, [5.0, 0.0, 41.0], 359.8).unwrap();
        assert_eq!((l[0].inside, l[0].inside_heading, l[0].exit), ([5.0, 0.0, 41.0], 0.0, Some([5.0, -3.0, 41.0])));
        put(&mut l, 0, Spot::Exit, [5.0, 2.0, 41.0], 0.0).unwrap();
        assert_eq!(l[0].exit, Some([5.0, 2.0, 41.0]));
    }

    #[test]
    fn what_the_mod_would_refuse_changes_nothing() {
        let mut l = [one("a")];
        let was = l.clone();
        assert!(put(&mut l, 0, Spot::Entrance, [0.0, 0.0, 40.0], 0.0).unwrap_err().contains("same place"));
        assert!(put(&mut l, 0, Spot::Exit, [0.0, 0.0, 400.0], 0.0).unwrap_err().contains("200 metres"));
        assert!(put(&mut l, 1, Spot::Exit, [0.0; 3], 0.0).is_err());
        assert_eq!(l, was);
    }

    #[test]
    fn ids_are_new_and_the_drawing_is_at_the_feet() {
        assert_eq!(new_id(&[]), "entrance-1");
        assert_eq!(new_id(&[one("entrance-1"), one("entrance-3")]), "entrance-2");
        let (lines, marks) = overlay(&[one("a")]);
        assert_eq!(marks.iter().map(|m| m.label.as_str()).collect::<Vec<_>>(), ["Front: way in", "Front: arrives here", "Front: way out"]);
        assert_eq!(marks[0].position, [0.0, -4.0, 0.0]);
        let round: Vec<_> = lines.iter().filter(|l| l.color == WAY_IN && l.from[2] < 0.5 && l.to[2] < 0.5).collect();
        assert_eq!(round.len(), 32);
        assert!(round.iter().all(|l| ((l.from[0]).hypot(l.from[1] + 4.0) - 1.2).abs() < 1e-4));
        // The arrow inside points west: a heading of 90.
        assert!(lines.iter().any(|l| l.color == ARRIVES && (l.to[0] + 0.9).abs() < 1e-4 && l.to[1].abs() < 1e-4));
        let mut alone = one("a");
        alone.exit = None;
        assert_eq!(overlay(&[alone]).1.len(), 2);
    }
}

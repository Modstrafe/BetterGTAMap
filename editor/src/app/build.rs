//! "Build a room": walls, floor, ceiling or stairs of the user's own size, put
//! together from models of the library. What would come is drawn in the 3D view
//! while the numbers change.

use super::*;
use crate::builder::{self, Built, Doorway, Flight, Form, Part, Plan, Size, MOST_STOREYS};
use crate::floorplan::{self, Corners};
use crate::propmodels::PropModels;
use vodka_view3d::Line;

/// A model chosen for a part, and its size as far as it is known.
#[derive(Clone, Debug, Default)]
struct Material {
    model: String,
    size: Size,
    /// Measured on the model; else the size is the user's to give.
    measured: bool,
    /// People pass through it.
    open: bool,
    find: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Doorway(usize),
    /// Of a room of one's own shape.
    Wall(usize),
    /// Of such a room as well; and whether it was one in a straight wall.
    Corner(usize, bool),
    /// The stairs, held this far from their front.
    Flight([f64; 2]),
    /// The whole room, held this far from its front.
    Room([f64; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Outline {
    Rectangle,
    Corner,
    Own,
}

pub(super) struct Site {
    pub open: bool,
    stairs: bool,
    kind: Outline,
    cut: [f64; 2],
    own: Corners,
    /// The wall the buttons of an own shape are for, and how far it goes.
    wall_now: usize,
    by: f64,
    /// Why the last change of the shape did not go.
    refused: String,
    plan: Plan,
    wall: Material,
    floor: Material,
    ceiling: Material,
    step: Material,
    leaf: Material,
    pane: Material,
    climbs: bool,
    flight: Flight,
    /// The steps the stairs were last put to the wall for.
    set_for: Option<Size>,
    /// What is being dragged on the plan.
    moving: Option<Grab>,
    rise: f64,
    /// The middle of the front edge, in the scene of the property `0`.
    at: Option<(usize, [f64; 3])>,
    pub(super) heading: f64,
    /// The floor this much above what was clicked.
    up: f64,
}

impl Default for Site {
    fn default() -> Self {
        let plan = Plan {
            form: Form::Rectangle,
            width: 4.0,
            depth: 5.0,
            height: 2.8,
            doorways: vec![Doorway::door(0, 0.0, 1.0, 2.1)],
            wall: None,
            floor: None,
            ceiling: None,
            turned: false,
            corners: true,
            without: Vec::new(),
            leaf: None,
            right: false,
            pane: None,
            storeys: 1,
            flight: None,
            step: None,
        };
        Site {
            open: false,
            stairs: false,
            kind: Outline::Rectangle,
            cut: [1.5, 2.0],
            own: Vec::new(),
            wall_now: 0,
            by: 1.0,
            refused: String::new(),
            plan,
            wall: Default::default(),
            floor: Default::default(),
            ceiling: Default::default(),
            step: Default::default(),
            leaf: Default::default(),
            pane: Default::default(),
            climbs: true,
            flight: Flight { at: [-1.2, 0.8], turns: 0, length: 3.4, rise: 0.2, landing: false },
            set_for: None,
            moving: None,
            rise: 0.18,
            at: None,
            heading: 0.0,
            up: 0.0,
        }
    }
}

impl Material {
    fn known(&self) -> Option<Size> {
        (!self.model.is_empty()).then_some(self.size)
    }
}

impl Site {
    fn built(&self, most: usize) -> Result<Built, String> {
        if self.stairs {
            let Some(s) = self.step.known() else { return Err("Choose a piece for the steps".into()) };
            return builder::stairs(s, self.plan.height, self.plan.depth, self.rise, most);
        }
        self.whole().build(most)
    }

    /// The room with what it is made of.
    fn whole(&self) -> Plan {
        Plan {
            wall: self.wall.known(),
            floor: self.floor.known(),
            ceiling: self.ceiling.known(),
            leaf: self.leaf.known(),
            pane: self.pane.known(),
            step: self.step.known(),
            flight: self.climbs.then_some(self.flight),
            ..self.shape()
        }
    }

    /// The room without what it is made of.
    fn shape(&self) -> Plan {
        let form = match self.kind {
            Outline::Rectangle => Form::Rectangle,
            Outline::Corner => Form::Corner(self.cut),
            Outline::Own => Form::Own(self.own.clone()),
        };
        Plan { form, ..self.plan.clone() }
    }

    /// Takes the plan of a changed shape, or says why there is none.
    fn take(&mut self, new: Result<Plan, String>) {
        match new {
            Ok(Plan { form: Form::Own(own), doorways, without, .. }) => {
                (self.own, self.plan.doorways, self.plan.without) = (own, doorways, without);
                self.refused.clear();
            }
            Ok(_) => {}
            Err(why) => self.refused = why,
        }
    }

    /// The wall goes as far towards `out` as it can.
    fn pull(&mut self, wall: usize, out: f64) {
        let shape = self.shape();
        let steps = (out.abs().min(100.0) / 0.05).round() as i32;
        let found = (1..=steps).rev().find_map(|n| shape.pushed(wall, f64::from(n) * 0.05 * out.signum()).ok());
        if let Some(p) = found {
            self.take(Ok(p));
        }
    }

    /// Corner `c` goes to `p`, or into line with a corner beside it, or between
    /// the two, when it is near that. It stays where no room would be left.
    fn bend(&mut self, c: usize, p: [f64; 2]) {
        let n = self.own.len();
        let beside = [self.own[(c + n - 1) % n], self.own[(c + 1) % n]];
        let mut to = p.map(|x| geom::snap(x, 0.05));
        for axis in 0..2 {
            if let Some(b) = beside.iter().find(|b| (b[axis] - p[axis]).abs() < NEAR) {
                to[axis] = b[axis];
            }
        }
        let line = floorplan::nearest(p, beside);
        if geom::dist2(line, p) < NEAR {
            to = line;
        }
        if let Ok(new) = self.shape().with_corner(c, to) {
            self.take(Ok(new));
        }
    }

    /// Whether corner `c` is in the middle of a straight wall.
    fn is_straight(&self, c: usize) -> bool {
        let n = self.own.len();
        let [cos, sin] = floorplan::turn(&self.own, (c + n - 1) % n);
        cos > 0.0 && sin.abs() < 1e-6
    }

    /// How many walls an arc is made of that begins `by` metres before a corner:
    /// as long as a piece of the wall, or half a metre.
    fn arc(&self, k: usize, by: f64) -> usize {
        let [cos, sin] = floorplan::turn(&self.own, k);
        let angle = sin.atan2(cos).abs();
        let round = by / (angle / 2.0).tan().max(1e-3) * angle;
        let piece = self.wall.known().map_or(0.5, |s| s[0].max(s[1]).max(0.2));
        ((round / piece).floor() as usize).clamp(2, 8)
    }

    /// Moves the stairs sideways to a wall that is nearer than `reach`: a strip
    /// of floor between them would be too narrow to fill.
    fn snug_to_wall(&mut self, reach: f64) {
        let whole = self.whole();
        let Some((low, high)) = whole.flight_outer() else { return };
        let axis = usize::from(self.flight.turns % 2);
        let (o, along) = (whole.outline(), 1 - axis);
        // Only walls the stairs run beside.
        let beside = (0..o.len())
            .map(|k| (o[k], o[(k + 1) % o.len()]))
            .filter(|(a, c)| (a[axis] - c[axis]).abs() < 1e-6 && a[along].min(c[along]) < high[along] - 0.01 && a[along].max(c[along]) > low[along] + 0.01);
        let edges = beside.flat_map(|(p, _)| [p[axis] - low[axis], p[axis] - high[axis]]);
        let mut moves: Vec<f64> = edges.filter(|by| by.abs() <= reach).collect();
        moves.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
        let fits = |by: &f64| {
            let mut p = whole.clone();
            p.flight.iter_mut().for_each(|f| f.at[axis] += by);
            p.flight_fits()
        };
        if let Some(by) = moves.into_iter().find(fits) {
            self.flight.at[axis] += by;
        }
    }

    pub(super) fn corners(&self) -> Corners {
        self.shape().outline()
    }

    /// From the scene to the room's own frame, flat.
    fn back(&self, at: [f64; 3], p: [f64; 2]) -> [f64; 2] {
        geom::rotate([p[0] - at[0], p[1] - at[1]], -self.heading)
    }

    pub(super) fn stairs_at(&self) -> [f64; 2] {
        self.flight.at
    }

    pub(super) fn doorways(&self) -> &[Doorway] {
        &self.plan.doorways
    }

    fn material(&self, part: Part) -> &Material {
        match part {
            Part::Wall => &self.wall,
            Part::Floor => &self.floor,
            Part::Ceiling => &self.ceiling,
            Part::Step => &self.step,
            Part::Leaf => &self.leaf,
            Part::Pane => &self.pane,
        }
    }

    /// From the room's own frame to the scene.
    fn place(&self, at: [f64; 3], p: [f64; 3]) -> [f64; 3] {
        let [x, y] = geom::rotate([p[0], p[1]], self.heading);
        [at[0] + x, at[1] + y, at[2] + p[2] + self.up]
    }

    /// The edges of every piece, and the arrow of the way in.
    fn outline(&self, at: [f64; 3], b: &Built) -> Vec<Line> {
        let mut lines = Vec::new();
        for p in &b.pieces {
            let h = self.material(p.part).size.map(|x| x / 2.0);
            let color = match p.part {
                Part::Wall => Color32::from_rgb(120, 200, 235),
                Part::Floor | Part::Step => Color32::from_rgb(130, 205, 120),
                Part::Ceiling => Color32::from_rgb(176, 148, 236),
                Part::Leaf => Color32::from_rgb(240, 150, 110),
                Part::Pane => WINDOW,
            };
            let corner = |k: usize| {
                let s = |bit: usize| if k >> bit & 1 == 1 { 1.0 } else { -1.0 };
                let [x, y] = geom::rotate([s(0) * h[0], s(1) * h[1]], p.heading);
                self.place(at, [p.middle[0] + x, p.middle[1] + y, p.middle[2] + s(2) * h[2]]).map(|x| x as f32)
            };
            for k in 0..8 {
                for bit in (0..3).filter(|b| k >> b & 1 == 0) {
                    lines.push(Line { from: corner(k), to: corner(k | 1 << bit), color, on_top: false });
                }
            }
        }
        let mut arrow = |a: [f64; 3], c: [f64; 3]| {
            lines.push(Line { from: self.place(at, a).map(|x| x as f32), to: self.place(at, c).map(|x| x as f32), color: AMBER, on_top: true })
        };
        arrow([0.0, -1.2, 0.05], [0.0, 0.0, 0.05]);
        arrow([-0.2, -0.3, 0.05], [0.0, 0.0, 0.05]);
        arrow([0.2, -0.3, 0.05], [0.0, 0.0, 0.05]);
        lines
    }
}

const WINDOW: Color32 = Color32::from_rgb(225, 240, 255);

impl EditorApp {
    pub(super) fn open_site(&mut self) {
        self.site.open = true;
        self.site_here();
    }

    /// The front of it goes where the middle of the view is, facing the viewer.
    fn site_here(&mut self) {
        let Some(ci) = self.cur else { return };
        let Some(pos) = self.cur_doc().map(|d| d.data.position) else { return };
        if self.settings.plan_view {
            // On the plan: the middle of what is seen, on the place's ground.
            self.site.at = Some((ci, [geom::snap(self.view.center[0], 0.01), geom::snap(self.view.center[1], 0.01), 0.0]));
            self.site.heading = 0.0;
            return;
        }
        let rect = self.view3d.rect();
        let Some(hit) = self.stand(&self.view3d.ray(rect.center()), pos) else {
            return self.say_error("Look at the ground or a floor first");
        };
        self.site.at = Some((ci, hit.map(|x| geom::snap(f64::from(x), 0.01))));
        self.site.heading = geom::wrap_heading((f64::from(self.view3d.camera.heading) / 15.0).round() * 15.0);
    }

    pub(super) fn site_at(&self) -> Option<[f64; 3]> {
        self.site.at.filter(|a| self.site.open && Some(a.0) == self.cur).map(|a| a.1)
    }

    /// What still fits into the property.
    pub(super) fn site_room(&self) -> usize {
        crate::package::v2::MAX_PROPS.saturating_sub(self.cur_props().len())
    }

    pub(super) fn site_lines(&self) -> Vec<Line> {
        let (Some(at), Ok(b)) = (self.site_at(), self.site.built(self.site_room())) else { return Vec::new() };
        self.site.outline(at, &b)
    }

    pub(super) fn site_window(&mut self, ctx: &egui::Context) {
        if !self.site.open || self.cur.is_none() {
            return;
        }
        let most = self.site_room();
        let there = self.site_at().is_some();
        let mut open = true;
        let (mut here, mut build) = (false, false);
        let mut plain = false;
        let own = self.own_in_library();
        let lib = &Choice { lib: &self.lib, own: &own };
        let (s, models) = (&mut self.site, &mut self.models);
        egui::Window::new("Build a room")
            .id(egui::Id::unique("build a room"))
            .default_pos([270.0, 290.0])
            .default_width(330.0)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut s.stairs, false, "Room or corridor");
                    ui.selectable_value(&mut s.stairs, true, "Stairs");
                });
                let metres = |v: &mut f64, ui: &mut Ui, name: &str, low: f64, high: f64| {
                    ui.add(egui::DragValue::new(v).speed(0.05).range(low..=high).fixed_decimals(2).suffix(" m").prefix(name));
                };
                // What is below the list must stay on a small screen too.
                let tall = (ui.ctx().content_rect().height() - 330.0).clamp(150.0, 640.0);
                egui::ScrollArea::vertical().id_salt("room parts").max_height(tall).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let own = !s.stairs && s.kind == Outline::Own;
                        if !s.stairs && !own {
                            metres(&mut s.plan.width, ui, "wide ", 0.5, 100.0);
                        }
                        if !own {
                            metres(&mut s.plan.depth, ui, if s.stairs { "long " } else { "deep " }, 0.5, 100.0);
                        }
                        metres(&mut s.plan.height, ui, "high ", 0.5, 30.0);
                        if !s.stairs {
                            ui.add(egui::DragValue::new(&mut s.plan.storeys).speed(0.05).range(1..=MOST_STOREYS).prefix("storeys "))
                                .on_hover_text("The same room on top of itself. The floor of one storey is the ceiling of the one below");
                        }
                    });
                    if s.stairs {
                        metres(&mut s.rise, ui, "a step at most ", 0.05, 1.0);
                        material(ui, "Steps", &mut s.step, lib, models);
                    } else {
                        ui.horizontal(|ui| {
                            let was = s.corners();
                            ui.selectable_value(&mut s.kind, Outline::Rectangle, "Rectangle");
                            ui.selectable_value(&mut s.kind, Outline::Corner, "Without a corner")
                                .on_hover_text("An L shape: the corner at the back on the right");
                            let own = ui.selectable_label(s.kind == Outline::Own, "Own shape");
                            if own.on_hover_text("Walls of any length and direction. Starts from the shape that is there").clicked() && s.kind != Outline::Own {
                                (s.kind, s.own) = (Outline::Own, was);
                                s.refused.clear();
                            }
                        });
                        if s.kind == Outline::Corner {
                            ui.horizontal(|ui| {
                                metres(&mut s.cut[0], ui, "corner ", 0.1, 99.0);
                                metres(&mut s.cut[1], ui, "x ", 0.1, 99.0);
                            });
                        }
                        if s.kind == Outline::Own {
                            own_shape(ui, s, &metres);
                        }
                        if s.wall.model.is_empty() && s.floor.model.is_empty() {
                            plain = ui
                                .button("Make plain pieces")
                                .on_hover_text(
                                    "A wall, a floor, steps, a door and a window, made by this program for this project. The game does not have them: \
                                 they are for planning and for pictures here. For the game choose models of the game",
                                )
                                .clicked();
                        }
                        material(ui, "Walls", &mut s.wall, lib, models);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut s.plan.turned, "Turn the walls round").on_hover_text("When the bare side looks into the room");
                            ui.checkbox(&mut s.plan.corners, "Closed corners")
                                .on_hover_text("The walls reach round the corners outside. It takes a few more objects");
                        });
                        let walls = s.corners().len();
                        s.plan.without.retain(|k| *k < walls);
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Walls there").on_hover_text(
                            "Leave one out where another room has a wall already: the floor then reaches under it. 1 is the front, then to the right and round",
                        );
                            for k in 0..walls {
                                let on = !s.plan.without.contains(&k);
                                if ui.selectable_label(on, format!("{}", k + 1)).clicked() {
                                    if on {
                                        s.plan.without.push(k)
                                    } else {
                                        s.plan.without.retain(|x| *x != k)
                                    }
                                }
                            }
                        });
                        material(ui, "Floor", &mut s.floor, lib, models);
                        material(ui, "Ceiling", &mut s.ceiling, lib, models);
                        if s.plan.storeys > 1 {
                            ui.checkbox(&mut s.climbs, "Stairs between the storeys")
                                .on_hover_text("At the same place in each, with an opening in the floor above. They are dragged on the Plan");
                            if s.climbs {
                                material(ui, "Steps", &mut s.step, lib, models);
                                if s.step.known() != s.set_for {
                                    s.set_for = s.step.known();
                                    s.snug_to_wall(1.0);
                                }
                                ui.horizontal(|ui| {
                                    metres(&mut s.flight.length, ui, "long ", 0.5, 100.0);
                                    metres(&mut s.flight.rise, ui, "a step at most ", 0.05, 1.0);
                                    let tip = "Half of the stairs comes back on the right of the other half";
                                    if ui.checkbox(&mut s.flight.landing, "Landing").on_hover_text(tip).changed() {
                                        s.set_for = None;
                                    }
                                    if ui.small_button("Turn the stairs").clicked() {
                                        s.flight.turns = (s.flight.turns + 1) % 4;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    metres(&mut s.flight.at[0], ui, "begin at ", -100.0, 100.0);
                                    metres(&mut s.flight.at[1], ui, "x ", -100.0, 100.0);
                                });
                            }
                        }
                        let storeys = s.plan.storeys;
                        let mut remove = None;
                        for (n, d) in s.plan.doorways.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                let mut wall = d.wall + 1;
                                let word = if d.is_window() { "window in wall " } else { "doorway in wall " };
                                ui.add(egui::DragValue::new(&mut wall).range(1..=walls).prefix(word))
                                    .on_hover_text("1 is the front wall, then to the right and round");
                                d.wall = wall.clamp(1, walls) - 1;
                                metres(&mut d.at, ui, "at ", -50.0, 50.0);
                                metres(&mut d.width, ui, "", 0.3, 50.0);
                                metres(&mut d.height, ui, "x ", 0.3, 30.0);
                                if ui.small_button("x").on_hover_text("Remove this opening").clicked() {
                                    remove = Some(n);
                                }
                            });
                            if !d.is_window() && storeys < 2 {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                ui.add_space(20.0);
                                if d.is_window() {
                                    metres(&mut d.sill, ui, "over the floor ", 0.05, 29.0);
                                }
                                if storeys > 1 {
                                    let mut on = d.storey.map_or(0, |s| s + 1);
                                    let drag = egui::DragValue::new(&mut on).speed(0.05).range(0..=storeys).prefix("storey ");
                                    ui.add(drag.custom_formatter(|n, _| if n < 1.0 { "all".into() } else { format!("{n}") }))
                                        .on_hover_text("1 is on the ground; 0 is all of them");
                                    d.storey = on.checked_sub(1);
                                }
                            });
                        }
                        if let Some(n) = remove {
                            s.plan.doorways.remove(n);
                        }
                        if s.plan.doorways.iter().any(|d| !d.is_window()) {
                            material(ui, "Door", &mut s.leaf, lib, models);
                            if !s.leaf.model.is_empty() {
                                ui.checkbox(&mut s.plan.right, "Hinge on the right")
                                    .on_hover_text("For who comes in. Where two fit into a doorway, a pair hangs there");
                            }
                        }
                        if s.plan.doorways.iter().any(Doorway::is_window) {
                            material(ui, "Window", &mut s.pane, lib, models);
                        }
                        ui.horizontal(|ui| {
                            let more = s.plan.doorways.len() < MOST_OPENINGS;
                            let door = ui.add_enabled(more, egui::Button::new("Add a doorway")).clicked();
                            let window = ui.add_enabled(more, egui::Button::new("Add a window")).clicked();
                            if door || window {
                                let new = if door { s.new_door() } else { s.new_window() };
                                s.add_opening(new);
                            }
                        });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    here = ui.button("Put it here").on_hover_text("Its front goes where the middle of the view is, facing you").clicked();
                    ui.add(egui::DragValue::new(&mut s.heading).speed(1.0).max_decimals(0).suffix("°").prefix("turned "));
                    ui.add(egui::DragValue::new(&mut s.up).speed(0.05).range(-50.0..=200.0).fixed_decimals(2).suffix(" m").prefix("up "))
                        .on_hover_text("Over what was clicked. For another storey of another shape: the height of the one below");
                });
                match s.built(most) {
                    Err(why) => {
                        ui.add(egui::Label::new(egui::RichText::new(why).color(RED)).wrap());
                    }
                    Ok(b) => {
                        let mut notes = b.notes;
                        for (what, part) in [("floor", Part::Floor), ("wall", Part::Wall), ("step", Part::Step), ("door", Part::Leaf), ("window", Part::Pane)] {
                            if s.material(part).open && b.pieces.iter().any(|p| p.part == part) {
                                notes.push(format!("The {what} piece is not solid: one goes through it"));
                            }
                        }
                        egui::ScrollArea::vertical().id_salt("room notes").max_height(84.0).show(ui, |ui| {
                            for n in &notes {
                                ui.add(egui::Label::new(egui::RichText::new(n).color(AMBER).small()).wrap());
                            }
                        });
                        let text = format!("Build it: {} objects", b.pieces.len());
                        build = ui.add_enabled(there, egui::Button::new(text)).on_disabled_hover_text("Look at the ground and press \"Put it here\"").clicked();
                    }
                }
                ui.label(
                    egui::RichText::new(
                        "The mod cannot scale objects: pieces overlap to fit. Whether such a floor carries the player was not tried in the game.",
                    )
                    .color(WEAK)
                    .small(),
                );
            });
        self.site.open = open;
        if here {
            self.site_here();
        }
        if plain {
            self.plain_pieces();
        }
        if build {
            self.build_site();
        }
    }

    /// Makes the program's own pieces and chooses them where nothing is chosen.
    fn plain_pieces(&mut self) {
        use crate::basics::{DOOR, FLOOR, STEP, WALL, WINDOW};
        let made = crate::basics::make(&mut self.bring.shelf);
        self.own_models_changed();
        if let Err(e) = made {
            return self.say_error(format!("The pieces could not be made: {e}"));
        }
        let s = &mut self.site;
        for (m, name) in [(&mut s.wall, WALL), (&mut s.floor, FLOOR), (&mut s.step, STEP), (&mut s.leaf, DOOR), (&mut s.pane, WINDOW)] {
            if let Some(o) = self.bring.shelf.find(name).filter(|_| m.model.is_empty()) {
                *m = Material { model: name.into(), size: o.size.map(|x| geom::snap(f64::from(x), 0.001)), ..Default::default() };
            }
        }
        self.say("Plain pieces are in models\\ now. The game does not have them");
    }

    fn build_site(&mut self) {
        let (Some(at), Ok(b)) = (self.site_at(), self.site.built(self.site_room())) else { return };
        let s = &self.site;
        let new: Vec<Prop> = b
            .pieces
            .iter()
            .map(|p| {
                let m = s.material(p.part);
                let heading = geom::wrap_heading(geom::snap(p.heading + s.heading, 0.01));
                let shape = match self.models.shape(&m.model) {
                    Some(shape) => shape,
                    None => crate::propmodels::Shape::standing(m.size.map(|x| x as f32)),
                };
                let middle = s.place(at, p.middle).map(|x| x as f32);
                let offset = scene3d::offset_from_center(middle, shape.shift(heading as f32)).map(|x| geom::snap(x, 0.001));
                let label = match p.part {
                    Part::Wall => "Wall",
                    Part::Floor => "Floor",
                    Part::Ceiling => "Ceiling",
                    Part::Step => "Step",
                    Part::Leaf => "Door",
                    Part::Pane => "Window",
                };
                let mut prop = Prop::new(&m.model, label, offset);
                prop.heading = heading;
                prop.swing = p.hinge.map(|far| {
                    let s = crate::swing::Swing::of(&shape, far);
                    crate::swing::Swing { angle: if p.left { s.angle } else { -s.angle }, ..s }
                });
                prop
            })
            .collect();
        // The size the user gave holds from now on, wherever the piece is drawn.
        let s = &self.site;
        let parts = [&s.wall, &s.floor, &s.ceiling, &s.step, &s.leaf, &s.pane];
        let given: Vec<(String, Size)> = parts.iter().filter(|m| !m.measured).filter_map(|m| Some((m.model.clone(), m.known()?))).collect();
        let new_sizes = given.iter().filter(|(model, size)| self.lib.set_size(model, *size)).count();
        if let Some(Err(e)) = (new_sizes > 0).then(|| self.save_user_library()) {
            self.say_error(e);
        }
        self.say(format!("Built from {} objects; they are chosen, to be moved together", new.len()));
        self.add_chosen(new);
        self.site.open = false;
    }
}

const MOST_OPENINGS: usize = 24;
/// A step in a wall that is shorter than this when it is let go of goes away.
const STRAIGHT: f64 = 0.2;

/// The numbers and buttons of a room of one's own shape.
fn own_shape(ui: &mut Ui, s: &mut Site, metres: &impl Fn(&mut f64, &mut Ui, &str, f64, f64)) {
    let walls = s.own.len();
    s.wall_now = s.wall_now.min(walls - 1);
    ui.horizontal(|ui| {
        let mut wall = s.wall_now + 1;
        ui.add(egui::DragValue::new(&mut wall).speed(0.1).range(1..=walls).prefix("wall "));
        s.wall_now = wall.clamp(1, walls) - 1;
        metres(&mut s.by, ui, "by ", 0.05, 50.0);
        let (k, by) = (s.wall_now, s.by);
        if ui.small_button("Out").on_hover_text("Moves the wall out of the room").clicked() {
            s.take(s.shape().pushed(k, by).map(|p| p.straightened(STRAIGHT)));
        }
        if ui.small_button("In").on_hover_text("Moves the wall into the room").clicked() {
            s.take(s.shape().pushed(k, -by).map(|p| p.straightened(STRAIGHT)));
        }
        if ui.small_button("Bay").on_hover_text("The middle of the wall goes out").clicked() {
            s.take(s.shape().with_bay(k, by));
        }
        if ui.small_button("Niche").on_hover_text("The middle of the wall goes in").clicked() {
            s.take(s.shape().with_bay(k, -by));
        }
    });
    ui.horizontal(|ui| {
        let (k, by) = (s.wall_now.min(s.own.len() - 1), s.by);
        let next = (k + 1) % s.own.len() + 1;
        if ui.small_button("New corner").on_hover_text("In the middle of the wall; drag it on the Plan").clicked() {
            s.take(s.shape().split(k));
        }
        if ui.small_button("Cut the corner").on_hover_text(format!("The one between walls {} and {next}", k + 1)).clicked() {
            s.take(s.shape().rounded(k, by, 1));
        }
        if ui.small_button("Round the corner").on_hover_text(format!("The one between walls {} and {next}, with walls as long as a piece", k + 1)).clicked() {
            s.take(s.shape().rounded(k, by, s.arc(k, by)));
        }
    });
    let walls = s.own.len();
    let text =
        format!("{walls} walls, {:.1} m² of floor. On the Plan walls and corners are dragged; a double click on a wall makes a bay.", floorplan::area(&s.own));
    ui.add(egui::Label::new(egui::RichText::new(text).color(WEAK).small()).wrap());
    if !s.refused.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(&s.refused).color(AMBER).small()).wrap());
    }
}

/// So near a corner goes into line with the ones beside it.
const NEAR: f64 = 0.12;

/// How near the pointer must be to a doorway or a wall on the plan, points.
const GRAB: f32 = 9.0;

fn away(pointer: Pos2, a: Pos2, b: Pos2) -> f32 {
    let t = ((pointer - a).dot(b - a) / (b - a).length_sq().max(1e-6)).clamp(0.0, 1.0);
    pointer.distance(a + (b - a) * t)
}

/// "Build a room" on the plan: the room's outline, its walls as they would
/// stand, and its doorways, which the pointer moves from wall to wall.
impl Site {
    fn flat(&self, at: [f64; 3], p: [f64; 2]) -> [f64; 2] {
        let q = self.place(at, [p[0], p[1], 0.0]);
        [q[0], q[1]]
    }

    /// The doorway under the pointer.
    fn doorway_at(&self, at: [f64; 3], pointer: Pos2, to: &impl Fn([f64; 2]) -> Pos2) -> Option<usize> {
        let shape = self.shape();
        shape.doorways.iter().position(|d| {
            let Some([a, b]) = shape.edges(d) else { return false };
            away(pointer, to(self.flat(at, a)), to(self.flat(at, b))) <= GRAB
        })
    }

    /// The wall under the pointer, when walls can be moved.
    fn wall_at(&self, at: [f64; 3], pointer: Pos2, to: &impl Fn([f64; 2]) -> Pos2) -> Option<usize> {
        if self.stairs || self.kind != Outline::Own {
            return None;
        }
        let o: Vec<Pos2> = self.own.iter().map(|p| to(self.flat(at, *p))).collect();
        let all = (0..o.len()).map(|k| (k, away(pointer, o[k], o[(k + 1) % o.len()])));
        all.filter(|w| w.1 <= GRAB).min_by(|a, b| a.1.total_cmp(&b.1)).map(|w| w.0)
    }

    /// The corner under the pointer, when corners can be moved.
    fn corner_at(&self, at: [f64; 3], pointer: Pos2, to: &impl Fn([f64; 2]) -> Pos2) -> Option<usize> {
        if self.stairs || self.kind != Outline::Own {
            return None;
        }
        let all = self.own.iter().enumerate().map(|(k, p)| (k, to(self.flat(at, *p)).distance(pointer)));
        all.filter(|c| c.1 <= GRAB).min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0)
    }

    /// A doorway the chosen door fits into.
    fn new_door(&self) -> Doorway {
        let [w, h] = self.leaf.known().map_or([1.0, 2.1], |s| [s[0].max(s[1]) + 0.02, s[2] + 0.02]);
        Doorway::door(0, 0.0, w.max(0.3), h.clamp(0.3, self.plan.height))
    }

    /// A window the chosen piece fits into, on whole rows of the wall's pieces
    /// where they are low enough.
    fn new_window(&self) -> Doorway {
        let [w, h] = self.pane.known().map_or([1.2, 1.2], |s| [s[0].max(s[1]), s[2]]);
        let row = self.wall.known().map_or(f64::MAX, |s| s[2]);
        let sill = if row <= 1.2 { row * (0.8 / row).round().max(1.0) } else { 0.9 };
        let h = h.clamp(0.3, self.plan.height.max(0.35) - 0.05);
        Doorway::window(0, 0.0, w.max(0.3), h, sill.min(self.plan.height - h).max(0.05))
    }

    /// Puts an opening where there is room for it: into a wall without one
    /// first, else beside the others. Nowhere: it overlaps, and that is said.
    fn add_opening(&mut self, new: Doorway) {
        let shape = self.shape();
        let o = shape.outline();
        let walls = (0..o.len()).filter(|w| !shape.without.contains(w));
        let free = |wall: usize| {
            let room = (geom::dist2(o[wall], o[(wall + 1) % o.len()]) - new.width) / 2.0;
            let steps = (room / 0.1).floor() as i32;
            let places = (0..=steps).flat_map(|n| [f64::from(n) * 0.1, f64::from(-n) * 0.1]);
            (room >= 0.0).then_some(places).into_iter().flatten().find(|at| {
                let d = Doorway { wall, at: *at, ..new };
                // With a hand's breadth of wall between them.
                shape.doorways.iter().all(|e| e.wall != wall || (e.at - d.at).abs() >= (e.width + d.width) / 2.0 + 0.2)
            })
        };
        let taken = |w: usize| shape.doorways.iter().filter(|d| d.wall == w).count();
        let best = walls.filter_map(|w| free(w).map(|at| (taken(w), w, at))).min_by_key(|b| (b.0, b.1));
        let (wall, at) = best.map_or((0, 0.0), |b| (b.1, geom::snap(b.2, 0.05)));
        self.plan.doorways.push(Doorway { wall, at, ..new });
    }

    /// Takes the drag of a doorway or of the room. `true`: the pointer is the room's.
    pub(super) fn drag(
        &mut self,
        at: [f64; 3],
        resp: &egui::Response,
        pressed: Option<Pos2>,
        to: &impl Fn([f64; 2]) -> Pos2,
        from: &impl Fn(Pos2) -> [f64; 2],
    ) -> bool {
        if resp.double_clicked() {
            let wall = resp.interact_pointer_pos().filter(|p| self.doorway_at(at, *p, to).is_none()).and_then(|p| self.wall_at(at, p, to));
            if let Some(k) = wall {
                self.wall_now = k;
                self.take(self.shape().with_bay(k, self.by));
                return true;
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.moving = pressed.and_then(|p| {
                if let Some(c) = self.corner_at(at, p, to) {
                    // The buttons are for the corner where a wall ends.
                    self.wall_now = (c + self.own.len() - 1) % self.own.len();
                    return Some(Grab::Corner(c, self.is_straight(c)));
                }
                if let Some(n) = self.doorway_at(at, p, to).filter(|_| !self.stairs) {
                    return Some(Grab::Doorway(n));
                }
                if let Some(k) = self.wall_at(at, p, to) {
                    self.wall_now = k;
                    return Some(Grab::Wall(k));
                }
                let w = from(p);
                let q = self.back(at, w);
                let on = |(low, high): floorplan::Rect| (0..2).all(|a| low[a] <= q[a] && q[a] <= high[a]);
                if !self.stairs && self.whole().flight_stands().is_some_and(on) {
                    return Some(Grab::Flight([q[0] - self.flight.at[0], q[1] - self.flight.at[1]]));
                }
                self.holds(self.back(at, w)).then(|| Grab::Room([w[0] - at[0], w[1] - at[1]]))
            });
        }
        let Some(what) = self.moving else { return false };
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged_by(egui::PointerButton::Primary)) {
            let w = from(p);
            match what {
                Grab::Doorway(n) => {
                    if let Some(d) = self.shape().moved(n, self.back(at, w)) {
                        self.plan.doorways[n] = d;
                    }
                }
                Grab::Wall(k) => {
                    let out = geom::snap(floorplan::out_of(&self.own, k, self.back(at, w)), 0.05);
                    self.pull(k, out);
                }
                Grab::Corner(c, _) => self.bend(c, self.back(at, w)),
                Grab::Flight(by) => {
                    let q = self.back(at, w);
                    self.flight.at = [geom::snap(q[0] - by[0], 0.05), geom::snap(q[1] - by[1], 0.05)];
                    self.snug_to_wall(0.3);
                }
                Grab::Room(by) => {
                    if let Some((_, to)) = &mut self.at {
                        (to[0], to[1]) = (geom::snap(w[0] - by[0], 0.05), geom::snap(w[1] - by[1], 0.05));
                    }
                }
            }
        }
        if resp.drag_stopped() {
            match what {
                Grab::Wall(_) => self.take(Ok(self.shape().straightened(STRAIGHT))),
                // Let go of in line with the ones beside it, it is none any more.
                Grab::Corner(c, false) if self.is_straight(c) => self.take(self.shape().joined(c)),
                _ => {}
            }
            self.moving = None;
        }
        true
    }

    /// Whether a point of the room's own frame is in it.
    fn holds(&self, p: [f64; 2]) -> bool {
        if self.stairs {
            return p[0].abs() <= self.plan.width / 2.0 && (0.0..=self.plan.depth).contains(&p[1]);
        }
        floorplan::holds(&self.corners(), p)
    }

    pub(super) fn draw(&self, at: [f64; 3], most: usize, painter: &egui::Painter, pointer: Option<Pos2>, to: &impl Fn([f64; 2]) -> Pos2) {
        let blue = Color32::from_rgb(120, 200, 235);
        if let Ok(b) = self.built(most) {
            // One storey is enough: the others are right over it.
            let low = |p: &&builder::Piece| self.stairs || p.middle[2] < self.plan.height;
            for p in b.pieces.iter().filter(low).filter(|p| !matches!(p.part, Part::Floor | Part::Ceiling)) {
                let size = self.material(p.part).size;
                let c = geom::rect_corners(self.flat(at, [p.middle[0], p.middle[1]]), [size[0], size[1]], p.heading + self.heading);
                let color = match p.part {
                    Part::Leaf => Color32::from_rgb(240, 150, 110),
                    Part::Pane => WINDOW,
                    Part::Step => Color32::from_rgb(130, 205, 120),
                    _ => blue,
                };
                painter.add(Shape::convex_polygon(c.iter().map(|x| to(*x)).collect(), color.gamma_multiply(0.18), Stroke::new(1.0, color.gamma_multiply(0.7))));
            }
        }
        if self.stairs {
            return;
        }
        let shape = self.shape();
        let outline: Vec<Pos2> = shape.outline().iter().map(|p| to(self.flat(at, *p))).collect();
        for (k, a) in outline.iter().enumerate() {
            // The number the list of doorways goes by, inside the room.
            let b = outline[(k + 1) % outline.len()];
            if shape.without.contains(&k) {
                painter.extend(Shape::dashed_line(&[*a, b], Stroke::new(1.5, blue), 6.0, 5.0));
            } else {
                painter.line_segment([*a, b], Stroke::new(1.5, blue));
            }
            let along = (b - *a).normalized();
            painter.text(
                *a + (b - *a) * 0.5 + Vec2::new(along.y, -along.x) * 12.0,
                Align2::CENTER_CENTER,
                (k + 1).to_string(),
                FontId::proportional(11.0),
                blue,
            );
        }
        let corner = match self.moving {
            Some(Grab::Corner(c, _)) => Some(c),
            Some(_) => None,
            None => pointer.and_then(|p| self.corner_at(at, p, to)),
        };
        if self.kind == Outline::Own {
            for (c, p) in outline.iter().enumerate() {
                let on = corner == Some(c);
                painter.circle_filled(*p, if on { 6.0 } else { 3.0 }, if on { Color32::WHITE } else { blue });
            }
        }
        let under = match self.moving {
            Some(Grab::Doorway(n)) => Some(n),
            Some(_) => None,
            None => pointer.filter(|_| corner.is_none()).and_then(|p| self.doorway_at(at, p, to)),
        };
        let wall = match self.moving {
            Some(Grab::Wall(k)) => Some(k),
            None if under.is_none() && corner.is_none() => pointer.and_then(|p| self.wall_at(at, p, to)),
            _ => None,
        };
        if let Some(k) = wall.filter(|k| *k < outline.len()) {
            let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
            painter.line_segment([a, b], Stroke::new(4.0, Color32::WHITE));
            let long = geom::dist2(self.own[k], self.own[(k + 1) % self.own.len()]);
            painter.text(a + (b - a) * 0.5 + Vec2::new(0.0, -16.0), Align2::CENTER_BOTTOM, format!("{long:.2} m"), FontId::proportional(12.0), Color32::WHITE);
        }
        // How long the walls beside a corner are.
        for k in corner.into_iter().flat_map(|c| [(c + outline.len() - 1) % outline.len(), c]) {
            let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
            let long = geom::dist2(self.own[k], self.own[(k + 1) % self.own.len()]);
            painter.text(a + (b - a) * 0.5 + Vec2::new(0.0, -16.0), Align2::CENTER_BOTTOM, format!("{long:.2} m"), FontId::proportional(12.0), Color32::WHITE);
        }
        for (n, d) in shape.doorways.iter().enumerate() {
            let Some(e) = shape.edges(d) else { continue };
            let [a, b] = e.map(|p| to(self.flat(at, p)));
            let on = under == Some(n);
            let color = if d.is_window() { Color32::from_rgb(150, 190, 255) } else { AMBER };
            painter.line_segment([a, b], Stroke::new(if on { 7.0 } else { 5.0 }, if on { Color32::WHITE } else { color }));
            painter.circle_filled(a, 3.5, color);
            painter.circle_filled(b, 3.5, color);
        }
        // The ways in, from outside.
        for [a, b] in shape.doorways.iter().filter(|d| !d.is_window()).filter_map(|d| shape.edges(d)) {
            let long = geom::dist2(a, b).max(1e-6);
            let out = [(b[1] - a[1]) / long, (a[0] - b[0]) / long];
            let from = |far: f64| to(self.flat(at, [(a[0] + b[0]) / 2.0 + out[0] * far, (a[1] + b[1]) / 2.0 + out[1] * far]));
            painter.arrow(from(1.4), from(0.3) - from(1.4), Stroke::new(2.0, AMBER));
        }
    }
}

/// What a piece can be: the project's own models, then the library.
struct Choice<'a> {
    lib: &'a Library,
    own: &'a [LibProp],
}

impl Choice<'_> {
    fn find(&self, model: &str) -> Option<&LibProp> {
        self.own.iter().find(|p| p.model.eq_ignore_ascii_case(model)).or_else(|| self.lib.find(model))
    }

    fn all(&self) -> impl Iterator<Item = &LibProp> {
        self.own.iter().chain(self.lib.all().map(|(p, _)| p))
    }

    /// Measured, where it is; else what is known of it.
    fn size(&self, models: &PropModels, model: &str) -> Size {
        let own = self.own.iter().find(|p| p.model.eq_ignore_ascii_case(model)).filter(|_| models.shape(model).is_none());
        let size = match own {
            Some(p) => [p.size[0], p.size[1], p.high.unwrap_or(1.0)],
            None => scene3d::prop_shape(self.lib, models, model).size.map(f64::from),
        };
        size.map(|x| geom::snap(x, 0.001))
    }
}

/// The choice of one model and its size.
fn material(ui: &mut Ui, what: &str, m: &mut Material, lib: &Choice, models: &mut PropModels) {
    let name = |p: &LibProp| if p.label.is_empty() { p.model.clone() } else { p.label.clone() };
    ui.horizontal(|ui| {
        ui.add_sized([46.0, 18.0], egui::Label::new(what));
        let now = lib.find(&m.model).map_or("none".to_owned(), name);
        let list = egui::ComboBox::from_id_salt(("material", what))
            .width(230.0)
            .selected_text(now)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut m.find).hint_text("Search").desired_width(200.0));
                let needle = m.find.trim().to_lowercase();
                let mut take = None;
                if ui.selectable_label(m.model.is_empty(), "none").clicked() {
                    take = Some(String::new());
                }
                let fits = |p: &LibProp| needle.is_empty() || p.model.to_lowercase().contains(&needle) || p.label.to_lowercase().contains(&needle);
                for p in lib.all().filter(|p| fits(p)).take(200) {
                    if ui.selectable_label(m.model == p.model, name(p)).on_hover_text(&p.model).clicked() {
                        take = Some(p.model.clone());
                    }
                }
                if let Some(model) = take {
                    let size = lib.size(models, &model);
                    *m = Material { model, size, find: std::mem::take(&mut m.find), ..Default::default() };
                    ui.close();
                }
            });
        ui.ctx().accesskit_node_builder(list.response.id, |n| n.set_label(what));
    });
    if m.model.is_empty() {
        return;
    }
    models.want_shape(&m.model);
    if let Some(shape) = models.shape(&m.model) {
        // To the millimetre: what is stored is rounded, and rows must add up.
        m.size = shape.size.map(|x| geom::snap(f64::from(x), 0.001));
        m.measured = true;
    }
    m.open = models.get(&m.model).is_some_and(|x| x.collision.is_none());
    ui.horizontal(|ui| {
        ui.add_space(54.0);
        if m.measured {
            ui.label(egui::RichText::new(format!("a piece is {:.2} x {:.2} m, {:.2} m high", m.size[0], m.size[1], m.size[2])).color(WEAK).small());
        } else {
            for (k, name) in ["", "x ", "high "].into_iter().enumerate() {
                ui.add(egui::DragValue::new(&mut m.size[k]).speed(0.01).range(0.01..=100.0).fixed_decimals(2).suffix(" m").prefix(name))
                    .on_hover_text("The size of a piece. Its model was not found, so it is for you to say");
            }
        }
    });
}

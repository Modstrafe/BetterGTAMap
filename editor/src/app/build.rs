//! "Build a room": walls, floor, ceiling or stairs of the user's own size, put
//! together from models of the library. What would come is drawn in the 3D view
//! while the numbers change.

use super::*;
use crate::builder::{self, Built, Doorway, Form, Part, Plan, Size};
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
    /// The whole room, held this far from its front.
    Room([f64; 2]),
}

pub(super) struct Site {
    pub open: bool,
    stairs: bool,
    corner: bool,
    cut: [f64; 2],
    plan: Plan,
    wall: Material,
    floor: Material,
    ceiling: Material,
    step: Material,
    leaf: Material,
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
            doorways: vec![Doorway { wall: 0, at: 0.0, width: 1.0, height: 2.1 }],
            wall: None,
            floor: None,
            ceiling: None,
            turned: false,
            without: Vec::new(),
            leaf: None,
            right: false,
        };
        Site {
            open: false,
            stairs: false,
            corner: false,
            cut: [1.5, 2.0],
            plan,
            wall: Default::default(),
            floor: Default::default(),
            ceiling: Default::default(),
            step: Default::default(),
            leaf: Default::default(),
            moving: None,
            rise: 0.18,
            at: None,
            heading: 0.0,
            up: 0.0,
        }
    }
}

impl Site {
    fn built(&self, most: usize) -> Result<Built, String> {
        let size = |m: &Material| (!m.model.is_empty()).then_some(m.size);
        if self.stairs {
            let Some(s) = size(&self.step) else { return Err("Choose a piece for the steps".into()) };
            return builder::stairs(s, self.plan.height, self.plan.depth, self.rise, most);
        }
        let parts = Plan { wall: size(&self.wall), floor: size(&self.floor), ceiling: size(&self.ceiling), leaf: size(&self.leaf), ..self.shape() };
        parts.build(most)
    }

    /// The room without what it is made of.
    fn shape(&self) -> Plan {
        Plan { form: if self.corner { Form::Corner(self.cut) } else { Form::Rectangle }, ..self.plan.clone() }
    }

    /// From the scene to the room's own frame, flat.
    fn back(&self, at: [f64; 3], p: [f64; 2]) -> [f64; 2] {
        geom::rotate([p[0] - at[0], p[1] - at[1]], -self.heading)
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
        let (s, lib, models) = (&mut self.site, &self.lib, &mut self.models);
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
                ui.horizontal(|ui| {
                    if !s.stairs {
                        metres(&mut s.plan.width, ui, "wide ", 0.5, 100.0);
                    }
                    metres(&mut s.plan.depth, ui, if s.stairs { "long " } else { "deep " }, 0.5, 100.0);
                    metres(&mut s.plan.height, ui, "high ", 0.5, 30.0);
                });
                if s.stairs {
                    metres(&mut s.rise, ui, "a step at most ", 0.05, 1.0);
                    material(ui, "Steps", &mut s.step, lib, models);
                } else {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut s.corner, "Leave out a corner").on_hover_text("An L shape: the corner at the back on the right");
                        if s.corner {
                            metres(&mut s.cut[0], ui, "", 0.1, 99.0);
                            metres(&mut s.cut[1], ui, "x ", 0.1, 99.0);
                        }
                    });
                    material(ui, "Walls", &mut s.wall, lib, models);
                    ui.checkbox(&mut s.plan.turned, "Turn the walls round").on_hover_text("When the bare side looks into the room");
                    let walls = if s.corner { 6 } else { 4 };
                    s.plan.without.retain(|k| *k < walls);
                    ui.horizontal(|ui| {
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
                    let mut remove = None;
                    for (n, d) in s.plan.doorways.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let mut wall = d.wall + 1;
                            ui.add(egui::DragValue::new(&mut wall).range(1..=walls).prefix("doorway in wall "))
                                .on_hover_text("1 is the front wall, then to the right and round");
                            d.wall = wall.clamp(1, walls) - 1;
                            metres(&mut d.at, ui, "at ", -50.0, 50.0);
                            metres(&mut d.width, ui, "", 0.3, 50.0);
                            metres(&mut d.height, ui, "x ", 0.5, 30.0);
                            if ui.small_button("x").on_hover_text("Remove this doorway").clicked() {
                                remove = Some(n);
                            }
                        });
                    }
                    if let Some(n) = remove {
                        s.plan.doorways.remove(n);
                    }
                    if !s.plan.doorways.is_empty() {
                        material(ui, "Door", &mut s.leaf, lib, models);
                        if !s.leaf.model.is_empty() {
                            ui.checkbox(&mut s.plan.right, "Hinge on the right")
                                .on_hover_text("For who comes in. Where two fit into a doorway, a pair hangs there");
                        }
                    }
                    if ui.add_enabled(s.plan.doorways.len() < 8, egui::Button::new("Add a doorway")).clicked() {
                        let wall = (0..walls).find(|w| !s.plan.without.contains(w) && s.plan.doorways.iter().all(|d| d.wall != *w)).unwrap_or(0);
                        s.plan.doorways.push(Doorway { wall, at: 0.0, width: 1.0, height: 2.1 });
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    here = ui.button("Put it here").on_hover_text("Its front goes where the middle of the view is, facing you").clicked();
                    ui.add(egui::DragValue::new(&mut s.heading).speed(1.0).max_decimals(0).suffix("°").prefix("turned "));
                    ui.add(egui::DragValue::new(&mut s.up).speed(0.05).range(-50.0..=200.0).fixed_decimals(2).suffix(" m").prefix("up "))
                        .on_hover_text("For another storey: the height of the one below");
                });
                match s.built(most) {
                    Err(why) => {
                        ui.add(egui::Label::new(egui::RichText::new(why).color(RED)).wrap());
                    }
                    Ok(b) => {
                        let mut notes = b.notes;
                        for (what, part) in [("floor", Part::Floor), ("wall", Part::Wall), ("step", Part::Step), ("door", Part::Leaf)] {
                            if s.material(part).open && b.pieces.iter().any(|p| p.part == part) {
                                notes.push(format!("The {what} piece is not solid: the player goes through it"));
                            }
                        }
                        for n in &notes {
                            ui.add(egui::Label::new(egui::RichText::new(n).color(AMBER).small()).wrap());
                        }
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
        if build {
            self.build_site();
        }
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
        self.say(format!("Built from {} objects; they are chosen, to be moved together", new.len()));
        self.add_chosen(new);
        self.site.open = false;
    }
}

/// How near the pointer must be to a doorway on the plan, points.
const GRAB: f32 = 9.0;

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
            let (a, b) = (to(self.flat(at, a)), to(self.flat(at, b)));
            let t = ((pointer - a).dot(b - a) / (b - a).length_sq().max(1e-6)).clamp(0.0, 1.0);
            pointer.distance(a + (b - a) * t) <= GRAB
        })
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
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.moving = pressed.and_then(|p| {
                if let Some(n) = self.doorway_at(at, p, to).filter(|_| !self.stairs) {
                    return Some(Grab::Doorway(n));
                }
                let w = from(p);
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
                Grab::Room(by) => {
                    if let Some((_, to)) = &mut self.at {
                        (to[0], to[1]) = (geom::snap(w[0] - by[0], 0.05), geom::snap(w[1] - by[1], 0.05));
                    }
                }
            }
        }
        if resp.drag_stopped() {
            self.moving = None;
        }
        true
    }

    /// Whether a point of the room's own frame is in it.
    fn holds(&self, p: [f64; 2]) -> bool {
        let (w, d) = (self.plan.width / 2.0, self.plan.depth);
        let cut = !self.stairs && self.corner && p[0] > w - self.cut[0] && p[1] > d - self.cut[1];
        p[0].abs() <= w && (0.0..=d).contains(&p[1]) && !cut
    }

    pub(super) fn draw(&self, at: [f64; 3], most: usize, painter: &egui::Painter, pointer: Option<Pos2>, to: &impl Fn([f64; 2]) -> Pos2) {
        let blue = Color32::from_rgb(120, 200, 235);
        if let Ok(b) = self.built(most) {
            for p in b.pieces.iter().filter(|p| matches!(p.part, Part::Wall | Part::Step | Part::Leaf)) {
                let size = self.material(p.part).size;
                let c = geom::rect_corners(self.flat(at, [p.middle[0], p.middle[1]]), [size[0], size[1]], p.heading + self.heading);
                let color = if p.part == Part::Leaf { Color32::from_rgb(240, 150, 110) } else { blue };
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
        let under = match self.moving {
            Some(Grab::Doorway(n)) => Some(n),
            Some(Grab::Room(_)) => None,
            None => pointer.and_then(|p| self.doorway_at(at, p, to)),
        };
        for (n, d) in shape.doorways.iter().enumerate() {
            let Some(e) = shape.edges(d) else { continue };
            let [a, b] = e.map(|p| to(self.flat(at, p)));
            let on = under == Some(n);
            painter.line_segment([a, b], Stroke::new(if on { 7.0 } else { 5.0 }, if on { Color32::WHITE } else { AMBER }));
            painter.circle_filled(a, 3.5, AMBER);
            painter.circle_filled(b, 3.5, AMBER);
        }
        // The ways in, from outside.
        for [a, b] in shape.doorways.iter().filter_map(|d| shape.edges(d)) {
            let long = geom::dist2(a, b).max(1e-6);
            let out = [(b[1] - a[1]) / long, (a[0] - b[0]) / long];
            let from = |far: f64| to(self.flat(at, [(a[0] + b[0]) / 2.0 + out[0] * far, (a[1] + b[1]) / 2.0 + out[1] * far]));
            painter.arrow(from(1.4), from(0.3) - from(1.4), Stroke::new(2.0, AMBER));
        }
    }
}

/// The choice of one model and its size.
fn material(ui: &mut Ui, what: &str, m: &mut Material, lib: &Library, models: &mut PropModels) {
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
                for (p, _) in lib.all().filter(|(p, _)| fits(p)).take(200) {
                    if ui.selectable_label(m.model == p.model, name(p)).on_hover_text(&p.model).clicked() {
                        take = Some(p.model.clone());
                    }
                }
                if let Some(model) = take {
                    let size = scene3d::prop_shape(lib, models, &model).size.map(|x| geom::snap(f64::from(x), 0.001));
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
        m.size = shape.size.map(f64::from);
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

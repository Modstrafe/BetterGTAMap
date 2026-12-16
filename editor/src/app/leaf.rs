//! Doors of one's own: the part of a prop's properties that makes it one, and
//! how it turns, drawn in the view and on the plan.

use super::*;
use crate::propmodels::Shape as Of;
use crate::swing::{self, Swing};
use vodka_view3d::Line;

const TURNS: Color32 = Color32::from_rgb(240, 150, 110);

/// What of a door is drawn flat on its floor: the way of the free edge, and
/// where the object is once it is open. Metres from the place's position.
pub(super) struct Drawn {
    pub hinge: [f64; 2],
    pub arcs: Vec<Vec<[f64; 2]>>,
    pub open: Vec<[[f64; 2]; 4]>,
}

pub(super) fn drawn(p: &Prop, s: &Swing, shape: &Of) -> Drawn {
    let mut d = Drawn { hinge: s.arc(p.offset, p.heading, 0.0)[0], arcs: Vec::new(), open: Vec::new() };
    for open in s.openings() {
        d.arcs.push(s.arc(p.offset, p.heading, open));
        let (at, heading) = s.pose(p.offset, p.heading, open);
        let [x, y] = geom::rotate([f64::from(shape.middle[0]), f64::from(shape.middle[1])], heading);
        d.open.push(geom::rect_corners([at[0] + x, at[1] + y], [f64::from(shape.size[0]), f64::from(shape.size[1])], heading));
    }
    d
}

/// The doors of a place in the scene; of one that is chosen also how near the
/// player must come.
pub(super) fn overlay(props: &[Prop], chosen: &[usize], shape: impl Fn(&str) -> Of) -> Vec<Line> {
    let mut lines = Vec::new();
    for (i, p) in props.iter().enumerate() {
        let Some(s) = &p.swing else { continue };
        let shape = shape(&p.model);
        let d = drawn(p, s, &shape);
        let on = chosen.contains(&i);
        let low = scene3d::prop_origin(p.offset)[2] + shape.middle[2] - shape.size[2] / 2.0 + 0.03;
        let high = low + shape.size[2];
        let mut add = |a: [f64; 2], b: [f64; 2], za: f32, zb: f32| {
            lines.push(Line { from: [a[0] as f32, a[1] as f32, za], to: [b[0] as f32, b[1] as f32, zb], color: TURNS, on_top: on });
        };
        add(d.hinge, d.hinge, low, high);
        for arc in &d.arcs {
            // From the hinge out, along the way of the edge, and back to it.
            for w in arc.windows(2) {
                add(w[0], w[1], low, low);
            }
            add(arc[arc.len() - 1], d.hinge, low, low);
        }
        if !on {
            continue;
        }
        for c in &d.open {
            for k in 0..4 {
                let n = (k + 1) % 4;
                add(c[k], c[n], low, low);
                add(c[k], c[n], high, high);
                add(c[k], c[k], low, high);
            }
        }
        let middle = [0, 1].map(|k| (d.hinge[k] + d.arcs[0][1][k]) / 2.0);
        let round = |k: usize| {
            let (sin, cos) = (k as f64 * std::f64::consts::TAU / 48.0).sin_cos();
            [middle[0] + s.radius * cos, middle[1] + s.radius * sin]
        };
        // Broken, so that it is not taken for a wall or an entrance.
        for k in (0..48).step_by(2) {
            add(round(k), round(k + 1), low, low);
        }
    }
    lines
}

/// The same on the plan; `to` is from metres to the screen.
pub(super) fn plan(painter: &egui::Painter, p: &Prop, s: &Swing, shape: &Of, on: bool, to: impl Fn([f64; 2]) -> Pos2) {
    let d = drawn(p, s, shape);
    let thin = Stroke::new(if on { 2.0 } else { 1.0 }, TURNS);
    for (arc, open) in d.arcs.iter().zip(&d.open) {
        painter.add(Shape::line(arc[1..].iter().map(|p| to(*p)).collect(), thin));
        painter.add(Shape::convex_polygon(open.iter().map(|p| to(*p)).collect(), Color32::from_rgba_premultiplied(60, 38, 28, 110), thin));
    }
    painter.circle_filled(to(d.hinge), if on { 4.0 } else { 3.0 }, TURNS);
}

/// The fields of a door in the properties of a prop. `shape` is its model's,
/// `known`: measured, not the library's guess.
pub(super) fn fields(ui: &mut Ui, prop: &mut Prop, shape: &Of, known: bool) {
    if let Some(v) = prop.extra.get("swing") {
        let why = Swing::parse(v).err().unwrap_or_default();
        ui.add(egui::Label::new(egui::RichText::new(format!("The file says it is a door, but {why}")).color(RED)).wrap());
        if ui.button("Forget that").on_hover_text("Takes the part that cannot be read out of the file").clicked() {
            prop.extra.shift_remove("swing");
        }
        return;
    }
    let mut is = prop.swing.is_some();
    let fits = swing::WIDTH.contains(&f64::from(shape.size[0].max(shape.size[1])));
    let tick = ui.add_enabled(is || fits, egui::Checkbox::new(&mut is, "Opens like a door"));
    if tick
        .on_hover_text("The mod turns the object about its hinge when the player comes near, and back when they leave. Not yet seen in the game.")
        .on_disabled_hover_text("Only an object 0.3 to 10 m wide can be a door")
        .changed()
    {
        prop.swing = is.then(|| Swing::of(shape, false));
    }
    let Some(s) = &mut prop.swing else { return };
    let end = s.end_of(shape);
    ui.horizontal_wrapped(|ui| {
        ui.label("Hinge");
        for (far, name) in [(false, "one end"), (true, "other end")] {
            if ui.selectable_label(end == Some(far), name).on_hover_text("The upright edge it turns about: the thick line in the view").clicked()
                && end != Some(far)
            {
                if end.is_some() {
                    s.turn_round();
                } else {
                    let new = Swing::of(shape, far);
                    (s.hinge, s.edge) = (new.hinge, new.edge);
                }
            }
        }
    });
    if end.is_none() {
        let text = if known { "The hinge is at no end of this model" } else { "The hinge is at no end of this model, as far as its size is known" };
        ui.add(egui::Label::new(egui::RichText::new(format!("{text}; choose one to move it there")).color(AMBER).small()).wrap());
    }
    ui.horizontal_wrapped(|ui| {
        let mut far = s.angle.abs();
        if ui.add(egui::DragValue::new(&mut far).range(swing::ANGLE).speed(1.0).max_decimals(0).suffix("°").prefix("opens ")).changed() {
            s.angle = far.copysign(s.angle);
        }
        ui.add(egui::DragValue::new(&mut s.radius).range(swing::RADIUS).speed(0.05).fixed_decimals(1).suffix(" m").prefix("from "))
            .on_hover_text("How near the player comes to the middle of the closed door: the broken ring in the view");
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut s.both, "Away from the player").on_hover_text("Opens to either side, so that it never turns against who comes");
        if !s.both && ui.button("To the other side").clicked() {
            s.angle = -s.angle;
        }
    });
    if s.radius < s.width() {
        ui.add(
            egui::Label::new(egui::RichText::new("It opens only once the player stands where it turns: let it open from farther away").color(AMBER).small())
                .wrap(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_door_is_drawn_where_the_mod_turns_it() {
        let shape = Of { size: [1.0, 0.1, 2.0], middle: [0.5, 0.0, 1.0] };
        let mut p = Prop::new("door", "", [3.0, 4.0, -1.0]);
        p.swing = Some(Swing { both: false, ..Swing::of(&shape, false) });
        let d = drawn(&p, p.swing.as_ref().unwrap(), &shape);
        assert_eq!(d.hinge, [3.0, 4.0]);
        // Closed to the east, open to the north.
        let end = d.arcs[0].last().unwrap();
        assert!(geom::dist2(*end, [3.0, 5.0]) < 1e-9);
        let middle = [0, 1].map(|k| d.open[0].iter().map(|c| c[k]).sum::<f64>() / 4.0);
        assert!(geom::dist2(middle, [3.0, 4.5]) < 1e-6, "{middle:?}");
        // Alone only its way, chosen also the open door and the ring.
        let few = overlay(std::slice::from_ref(&p), &[], |_| shape).len();
        let all = overlay(std::slice::from_ref(&p), &[0], |_| shape);
        assert_eq!(all.len(), few + 12 + 24);
        assert!(all.iter().all(|l| l.from[2] >= 0.0 && l.to[2] <= 2.1), "from the floor to its top");
        p.swing = None;
        assert!(overlay(&[p], &[0], |_| shape).is_empty());
    }
}

//! Doors of one's own: an object with a hinge, which the mod turns open while
//! the player is near. Never a door of the game.
//!
//! What may be written, and every limit, is the same here and in
//! `mods/shop/src/leaf.h`. The object's offset and heading are the closed door;
//! the hinge and the free edge are metres from the model's origin, along its
//! own axes.

use crate::geom;
use crate::model::num;
use crate::propmodels::Shape;
use serde_json::{Map, Value};

pub const WIDTH: std::ops::RangeInclusive<f64> = 0.3..=10.0;
pub const ANGLE: std::ops::RangeInclusive<f64> = 10.0..=170.0;
pub const RADIUS: std::ops::RangeInclusive<f64> = 0.5..=15.0;
const REACH: f64 = 20.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Swing {
    pub hinge: [f64; 2],
    pub edge: [f64; 2],
    /// How far it opens, degrees against the clock seen from above; below 0
    /// the other way.
    pub angle: f64,
    /// How near the player comes to the middle of the closed door.
    pub radius: f64,
    /// Away from whoever comes; the sign of `angle` then says nothing.
    pub both: bool,
    /// Fields this version does not know.
    pub extra: Map<String, Value>,
}

/// The two ends of the long side of a model, in its own frame.
pub fn ends(shape: &Shape) -> [[f64; 2]; 2] {
    let k = usize::from(shape.size[1] > shape.size[0]);
    [-0.5, 0.5].map(|s| {
        let mut p = [f64::from(shape.middle[0]), f64::from(shape.middle[1])];
        p[k] += s * f64::from(shape.size[k]);
        p.map(|x| geom::snap(x, 0.001))
    })
}

impl Swing {
    /// A door as wide as the model, hinged at the one end of it or the other.
    pub fn of(shape: &Shape, far: bool) -> Swing {
        let [a, b] = ends(shape);
        let (hinge, edge) = if far { (b, a) } else { (a, b) };
        let width = geom::dist2(a, b);
        // Wide gates are opened from farther away: they need room to turn.
        let radius = geom::snap((width + 0.8).clamp(2.0, *RADIUS.end()), 0.1);
        Swing { hinge, edge, angle: 90.0, radius, both: true, extra: Map::new() }
    }

    pub fn width(&self) -> f64 {
        geom::dist2(self.hinge, self.edge)
    }

    /// Which end of the model the hinge is at; `None`: at neither, so it is of
    /// another model or written by hand.
    pub fn end_of(&self, shape: &Shape) -> Option<bool> {
        let [a, b] = ends(shape);
        let near = |p: [f64; 2], q: [f64; 2]| geom::dist2(p, q) < 0.05;
        if near(self.hinge, a) && near(self.edge, b) {
            Some(false)
        } else if near(self.hinge, b) && near(self.edge, a) {
            Some(true)
        } else {
            None
        }
    }

    /// The other end becomes the hinge; it goes on opening to the same side.
    pub fn turn_round(&mut self) {
        std::mem::swap(&mut self.hinge, &mut self.edge);
        self.angle = -self.angle;
    }

    /// Where the object is when it is `open` degrees open.
    pub fn pose(&self, offset: [f64; 3], heading: f64, open: f64) -> ([f64; 3], f64) {
        let (was, is) = (geom::rotate(self.hinge, heading), geom::rotate(self.hinge, heading + open));
        ([offset[0] + was[0] - is[0], offset[1] + was[1] - is[1], offset[2]], heading + open)
    }

    /// The ways it can stand open.
    pub fn openings(&self) -> Vec<f64> {
        if self.both {
            vec![self.angle.abs(), -self.angle.abs()]
        } else {
            vec![self.angle]
        }
    }

    /// The path of the free edge from closed to `open`, metres from where the
    /// offset counts; the hinge is the first point.
    pub fn arc(&self, offset: [f64; 3], heading: f64, open: f64) -> Vec<[f64; 2]> {
        let at = |p: [f64; 2], turn: f64| {
            let q = geom::rotate([p[0] - self.hinge[0], p[1] - self.hinge[1]], heading + turn);
            let h = geom::rotate(self.hinge, heading);
            [offset[0] + h[0] + q[0], offset[1] + h[1] + q[1]]
        };
        let n = (open.abs() / 7.5).ceil().max(1.0) as usize;
        std::iter::once(at(self.hinge, 0.0)).chain((0..=n).map(|k| at(self.edge, open * k as f64 / n as f64))).collect()
    }

    /// Why the mod would not take it.
    pub fn problem(&self) -> Option<String> {
        if self.hinge.iter().chain(&self.edge).any(|x| !x.is_finite() || x.abs() > REACH) {
            return Some("the hinge or the edge is more than 20 m from the model's origin".into());
        }
        if !WIDTH.contains(&self.width()) {
            return Some(format!("a door is {} to {} m wide", WIDTH.start(), WIDTH.end()));
        }
        if !ANGLE.contains(&self.angle.abs()) {
            return Some(format!("a door opens {} to {} degrees", ANGLE.start(), ANGLE.end()));
        }
        if !RADIUS.contains(&self.radius) {
            return Some(format!("a door opens from {} to {} m away", RADIUS.start(), RADIUS.end()));
        }
        None
    }

    pub fn parse(v: &Value) -> Result<Swing, String> {
        let Some(m) = v.as_object() else { return Err("it is not a JSON object".into()) };
        let point = |key: &str| -> Option<[f64; 2]> {
            let a = v.get(key)?.as_array().filter(|a| a.len() == 2)?;
            Some([a[0].as_f64()?, a[1].as_f64()?])
        };
        let number = |key: &str, normal: f64| match v.get(key) {
            None | Some(Value::Null) => Ok(normal),
            Some(x) => x.as_f64().ok_or_else(|| format!("its \"{key}\" is not a number")),
        };
        let (Some(hinge), Some(edge)) = (point("hinge"), point("edge")) else { return Err("its \"hinge\" and \"edge\" are not [x, y]".into()) };
        let both = match v.get("both") {
            None | Some(Value::Null) => false,
            Some(x) => x.as_bool().ok_or("its \"both\" is neither true nor false")?,
        };
        let mut extra = m.clone();
        for known in ["hinge", "edge", "angle", "radius", "both"] {
            extra.shift_remove(known);
        }
        let s = Swing { hinge, edge, angle: number("angle", 90.0)?, radius: number("radius", 2.0)?, both, extra };
        match s.problem() {
            Some(why) => Err(why),
            None => Ok(s),
        }
    }

    pub fn to_json(&self) -> Value {
        let point = |p: [f64; 2]| Value::Array(p.iter().map(|x| num(*x)).collect());
        let mut m = Map::new();
        m.insert("hinge".into(), point(self.hinge));
        m.insert("edge".into(), point(self.edge));
        m.insert("angle".into(), num(self.angle));
        m.insert("radius".into(), num(self.radius));
        m.insert("both".into(), self.both.into());
        for (k, x) in &self.extra {
            m.entry(k.clone()).or_insert_with(|| x.clone());
        }
        Value::Object(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shape(size: [f32; 3], middle: [f32; 3]) -> Shape {
        Shape { size, middle }
    }

    /// A point of the model, for an object at `offset` turned by `heading`.
    fn world(p: [f64; 2], (offset, heading): ([f64; 3], f64)) -> [f64; 2] {
        let q = geom::rotate(p, heading);
        [offset[0] + q[0], offset[1] + q[1]]
    }

    #[test]
    fn a_model_is_hinged_at_an_end_of_its_long_side() {
        // Its origin in a lower corner, as many doors are made.
        let door = shape([1.0, 0.08, 2.1], [0.5, 0.0, 1.05]);
        assert_eq!(ends(&door), [[0.0, 0.0], [1.0, 0.0]]);
        let s = Swing::of(&door, false);
        assert!(s.problem().is_none() && s.both && s.radius == 2.0 && s.end_of(&door) == Some(false));
        let mut other = Swing::of(&door, true);
        assert_eq!((other.hinge, other.edge, other.end_of(&door)), ([1.0, 0.0], [0.0, 0.0], Some(true)));
        other.turn_round();
        assert_eq!((other.hinge, other.angle), ([0.0, 0.0], -90.0));
        // A deep one, and a gate.
        assert_eq!(ends(&shape([0.1, 2.0, 2.0], [0.0; 3])), [[0.0, -1.0], [0.0, 1.0]]);
        assert_eq!(Swing::of(&shape([5.0, 0.2, 2.0], [0.0; 3]), false).radius, 5.8);
        // Of another model.
        assert_eq!(s.end_of(&shape([0.7, 0.08, 2.1], [0.0; 3])), None);
    }

    /// The same numbers as `test_pose` in tests/unit/leaf_tests.cpp.
    #[test]
    fn the_hinge_stays_and_the_edge_goes_round_it() {
        let s = Swing { hinge: [-0.4, 0.1], edge: [0.6, 0.1], angle: 90.0, radius: 2.0, both: false, extra: Map::new() };
        for heading in [0.0, 90.0, 217.0] {
            let closed = ([10.0, 20.0, 3.0], heading);
            for open in [0.0, 30.0, 90.0, -90.0] {
                let p = s.pose(closed.0, closed.1, open);
                assert!(geom::dist2(world(s.hinge, p), world(s.hinge, closed)) < 1e-9 && p.0[2] == 3.0);
                let arc = s.arc(closed.0, closed.1, open);
                assert!(geom::dist2(arc[0], world(s.hinge, closed)) < 1e-9 && geom::dist2(arc[1], world(s.edge, closed)) < 1e-9);
                assert!(geom::dist2(*arc.last().unwrap(), world(s.edge, p)) < 1e-9);
            }
        }
        let e = world(s.edge, s.pose([0.0; 3], 0.0, 90.0));
        assert!(geom::dist2(e, [-0.4, 1.1]) < 1e-9, "{e:?}");
        assert_eq!(s.openings(), [90.0]);
        assert_eq!(Swing { both: true, angle: -80.0, ..s }.openings(), [80.0, -80.0]);
    }

    /// The same cases as `test_reading` in tests/unit/leaf_tests.cpp.
    #[test]
    fn what_the_mod_would_refuse_is_refused_here() {
        let s = Swing::parse(&json!({ "hinge": [-0.5, 0], "edge": [0.5, 0] })).unwrap();
        assert_eq!((s.angle, s.radius, s.both, s.width()), (90.0, 2.0, false, 1.0));
        let full = json!({ "hinge": [0, 0], "edge": [0, 1.2], "angle": -75, "radius": 3.5, "both": true, "sound": "creak" });
        assert_eq!(Swing::parse(&full).unwrap().to_json(), full);
        for bad in [
            json!(7),
            json!({}),
            json!({ "hinge": [0, 0] }),
            json!({ "hinge": [0, 0], "edge": [0.1, 0] }),
            json!({ "hinge": [0, 0, 0], "edge": [1, 0] }),
            json!({ "hinge": [0, "x"], "edge": [1, 0] }),
            json!({ "hinge": [0, 0], "edge": [1, 0], "angle": 5 }),
            json!({ "hinge": [0, 0], "edge": [1, 0], "angle": 200 }),
            json!({ "hinge": [0, 0], "edge": [1, 0], "radius": 0 }),
            json!({ "hinge": [0, 0], "edge": [1, 0], "both": 1 }),
            json!({ "hinge": [30, 0], "edge": [31, 0] }),
        ] {
            assert!(Swing::parse(&bad).is_err(), "{bad}");
        }
    }
}

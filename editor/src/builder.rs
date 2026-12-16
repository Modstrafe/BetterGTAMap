//! Rooms and stairs of the user's own size, put together from pieces: any model
//! of the library may be the wall, the floor, the ceiling or the step.
//!
//! The mod cannot scale or cut an object. A stretch that is not a whole number
//! of pieces long is therefore filled with one more, and they overlap evenly.
//! What a piece cannot do is said in words, never made to look right.
//!
//! Everything here is in the room's own frame, metres: x right, y into the
//! room, z up from its floor; the front wall is on y = 0, its middle at x = 0.

use crate::geom;

/// More overlap than this of a piece's length is worth telling.
const MUCH: f64 = 0.35;
/// A higher step than this is not walked up in most games; unknown for this one.
pub const HIGH_STEP: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Wall,
    Floor,
    Ceiling,
    Step,
    /// Hangs in a doorway.
    Leaf,
}

/// What is built. A corridor is a narrow rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Rectangle,
    /// Without the corner at the back on the right, `[width, depth]` of it.
    Corner([f64; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doorway {
    /// Which wall, counted from the front one to the right and round.
    pub wall: usize,
    /// From the middle of that wall, to the right for who looks at it from
    /// outside the front; along the wall's way round for the others.
    pub at: f64,
    pub width: f64,
    pub height: f64,
}

/// The size of a piece as its model stands: `[width, depth, height]`.
pub type Size = [f64; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub form: Form,
    /// Between the walls.
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub doorways: Vec<Doorway>,
    pub wall: Option<Size>,
    pub floor: Option<Size>,
    pub ceiling: Option<Size>,
    /// The other face of the walls looks into the room.
    pub turned: bool,
    /// Walls that are left out, because another room has one there. The floor
    /// and the ceiling then reach under that wall.
    pub without: Vec<usize>,
    /// What hangs in the doorways; a pair of it where two fit.
    pub leaf: Option<Size>,
    /// Hinged on the right of who comes in; of a pair both sides are.
    pub right: bool,
}

/// One piece: where its middle is, and its heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub part: Part,
    pub middle: [f64; 3],
    pub heading: f64,
    /// Of a door: which end of its long side has the hinge, the one along its
    /// own axis (`true`) or against it.
    pub hinge: Option<bool>,
    /// Of a door: whether it opens against the clock to go into the room.
    pub left: bool,
}

impl Piece {
    fn plain(part: Part, middle: [f64; 3], heading: f64) -> Piece {
        Piece { part, middle, heading, hinge: None, left: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Built {
    pub pieces: Vec<Piece>,
    /// What is not as one would expect.
    pub notes: Vec<String>,
}

/// Where pieces of `piece` metres begin to fill `length`, evenly. `None`: one
/// is too long already.
fn spread(length: f64, piece: f64) -> Option<Vec<f64>> {
    if piece > length + 1e-6 || piece <= 0.0 {
        return None;
    }
    let n = ((length / piece) - 1e-6).ceil().max(1.0);
    let step = if n > 1.0 { (length - piece) / (n - 1.0) } else { 0.0 };
    Some((0..n as usize).map(|k| k as f64 * step).collect())
}

/// A stretch that may be one piece too short: it then reaches past an end
/// that is free. The start of each piece, and by how much it sticks out.
fn fill(length: f64, piece: f64, free: [bool; 2]) -> Option<(Vec<f64>, f64)> {
    if let Some(s) = spread(length, piece) {
        return Some((s, 0.0));
    }
    let over = piece - length;
    let start = match free {
        [true, true] => -over / 2.0,
        [false, true] => 0.0,
        [true, false] => -over,
        _ => return None,
    };
    Some((vec![start], over))
}

impl Plan {
    /// The corners between the walls, against the clock, from the front left.
    pub fn outline(&self) -> Vec<[f64; 2]> {
        let (w, d) = (self.width / 2.0, self.depth);
        match self.form {
            Form::Rectangle => vec![[-w, 0.0], [w, 0.0], [w, d], [-w, d]],
            Form::Corner([cw, cd]) => vec![[-w, 0.0], [w, 0.0], [w, d - cd], [w - cw, d - cd], [w - cw, d], [-w, d]],
        }
    }

    /// The floor as rectangles `(low, high)` that do not overlap, but for the
    /// strip under the wall of the other room where two meet.
    fn areas(&self) -> Vec<([f64; 2], [f64; 2])> {
        let (w, d) = (self.width / 2.0, self.depth);
        let thick = self.wall.map_or(0.0, |s| s[0].min(s[1]));
        let more = |walls: &[usize]| if walls.iter().any(|k| self.without.contains(k)) { thick } else { 0.0 };
        match self.form {
            Form::Rectangle => vec![([-w - more(&[3]), -more(&[0])], [w + more(&[1]), d + more(&[2])])],
            Form::Corner([cw, cd]) => vec![
                ([-w - more(&[5]), -more(&[0])], [w + more(&[1]), d - cd + more(&[2])]),
                ([-w - more(&[5]), d - cd], [w - cw + more(&[3]), d + more(&[4])]),
            ],
        }
    }

    fn check(&self) -> Result<(), String> {
        let sound = |x: f64, low: f64, high: f64| x.is_finite() && (low..=high).contains(&x);
        if !sound(self.width, 0.5, 100.0) || !sound(self.depth, 0.5, 100.0) || !sound(self.height, 0.5, 30.0) {
            return Err("A room is 0.5 to 100 m wide and deep, and 0.5 to 30 m high".into());
        }
        if let Form::Corner([cw, cd]) = self.form {
            if !sound(cw, 0.1, self.width - 0.1) || !sound(cd, 0.1, self.depth - 0.1) {
                return Err("The corner that is left out must be smaller than the room".into());
            }
        }
        if [self.wall, self.floor, self.ceiling, self.leaf].iter().flatten().flatten().any(|x| !sound(*x, 0.005, 100.0)) {
            return Err("The size of a piece is not known".into());
        }
        if self.wall.is_none() && self.floor.is_none() && self.ceiling.is_none() {
            return Err("Choose a piece for the walls, the floor or the ceiling".into());
        }
        let o = self.outline();
        for (n, d) in self.doorways.iter().enumerate() {
            let Some(a) = o.get(d.wall) else { return Err(format!("Doorway {}: the room has no wall {}", n + 1, d.wall + 1)) };
            let b = o[(d.wall + 1) % o.len()];
            let long = geom::dist2(*a, b);
            if self.without.contains(&d.wall) {
                return Err(format!("Doorway {} is in wall {}, which is left out", n + 1, d.wall + 1));
            }
            if !sound(d.width, 0.3, long) || d.at.abs() + d.width / 2.0 > long / 2.0 + 1e-6 {
                return Err(format!("Doorway {} does not fit in its wall of {long:.2} m", n + 1));
            }
            if !sound(d.height, 0.5, self.height) {
                return Err(format!("Doorway {} is higher than the room", n + 1));
            }
            let close = |e: &Doorway| e.wall == d.wall && (e.at - d.at).abs() < (e.width + d.width) / 2.0;
            if self.doorways[..n].iter().any(close) {
                return Err(format!("Doorway {} overlaps another one", n + 1));
            }
        }
        Ok(())
    }

    /// Puts the room together, at most `most` pieces.
    pub fn build(&self, most: usize) -> Result<Built, String> {
        self.check()?;
        let mut b = Built::default();
        if let Some(size) = self.wall {
            let n = self.outline().len();
            if (0..n).all(|k| self.without.contains(&k)) {
                return Err("Every wall is left out".into());
            }
            self.walls(size, &mut b, most)?;
        }
        for (part, size) in [(Part::Floor, self.floor), (Part::Ceiling, self.ceiling)] {
            let Some(size) = size else { continue };
            let z = if part == Part::Floor { -size[2] / 2.0 } else { self.height + size[2] / 2.0 };
            for (low, high) in self.areas() {
                let name = if part == Part::Floor { "floor" } else { "ceiling" };
                let (w, d) = (high[0] - low[0], high[1] - low[1]);
                // Along or across, whichever fits with fewer pieces.
                let ways = [(size[0], size[1], 0.0), (size[1], size[0], 90.0)];
                let fit = ways.iter().filter_map(|(pw, pd, turn)| Some((spread(w, *pw)?, spread(d, *pd)?, *pw, *pd, *turn)));
                let Some((xs, ys, pw, pd, turn)) = fit.min_by_key(|f| f.0.len() * f.1.len()) else {
                    return Err(format!(
                        "The {name} piece ({:.2} x {:.2} m) is bigger than the part of the {name} it must fill ({w:.2} x {d:.2} m)",
                        size[0], size[1]
                    ));
                };
                if b.pieces.len() + xs.len() * ys.len() > most {
                    return Err(too_many(most));
                }
                overlap(&mut b.notes, name, &[(&xs, pw), (&ys, pd)]);
                for y in &ys {
                    b.pieces.extend(xs.iter().map(|x| Piece::plain(part, [low[0] + x + pw / 2.0, low[1] + y + pd / 2.0, z], turn)));
                }
            }
        }
        if let Some(size) = self.leaf {
            self.leaves(size, &mut b, most)?;
        }
        let mut told = std::collections::HashSet::new();
        b.notes.retain(|n| told.insert(n.clone()));
        if self.wall.is_some() && self.floor.is_none() {
            b.notes.push("No floor: the player stands on what is there already".into());
        }
        Ok(b)
    }

    /// A door, or a pair, in every doorway: closed, in the middle of the wall.
    fn leaves(&self, size: Size, b: &mut Built, most: usize) -> Result<(), String> {
        let across = size[1] > size[0];
        let (long, thick) = if across { (size[1], size[0]) } else { (size[0], size[1]) };
        // Without walls of its own it hangs where their inner face would be.
        let deep = self.wall.map_or(0.0, |w| w[0].min(w[1]));
        let o = self.outline();
        for (n, d) in self.doorways.iter().enumerate() {
            if long > d.width + 0.005 {
                return Err(format!("The door is {long:.2} m wide, doorway {} only {:.2} m", n + 1, d.width));
            }
            let pair = 2.0 * long <= d.width + 0.005;
            let count = if pair { 2 } else { 1 };
            if b.pieces.len() + count > most {
                return Err(too_many(most));
            }
            let left = d.width - count as f64 * long;
            if left > 0.1 {
                b.notes.push(format!("Doorway {}: {left:.2} m stay open beside the door; make it {:.2} m wide", n + 1, count as f64 * long + 0.02));
            }
            if size[2] > d.height + 0.05 {
                b.notes.push(format!("Doorway {}: the door is {:.2} m higher than the opening", n + 1, size[2] - d.height));
            } else if d.height - size[2] > 0.1 {
                b.notes.push(format!("Doorway {}: {:.2} m stay open over the door", n + 1, d.height - size[2]));
            }
            let (a, c) = (o[d.wall], o[(d.wall + 1) % o.len()]);
            let length = geom::dist2(a, c);
            let dir = [(c[0] - a[0]) / length, (c[1] - a[1]) / length];
            let heading = geom::wrap_heading(dir[1].atan2(dir[0]).to_degrees() - if across { 90.0 } else { 0.0 });
            for k in 0..count {
                // Along the wall; whoever comes in has its beginning on the left.
                let end = if pair { k == 1 } else { self.right };
                let aside = if pair { (k as f64 - 0.5) * (d.width - long - 0.01).max(long) } else { 0.0 };
                let t = length / 2.0 + d.at + aside;
                let out = deep / 2.0;
                let middle = [a[0] + dir[0] * t + dir[1] * out, a[1] + dir[1] * t - dir[0] * out, size[2] / 2.0];
                // The room is on the left of the wall's way: a door hinged at
                // the beginning goes in against the clock.
                b.pieces.push(Piece { hinge: Some(end), left: !end, ..Piece::plain(Part::Leaf, middle, heading) });
            }
            if deep > 0.0 && thick > deep + 0.05 {
                b.notes.push(format!("The door is thicker than the wall ({thick:.2} m)"));
            }
        }
        if self.doorways.is_empty() {
            b.notes.push("No doorway: the door hangs nowhere".into());
        }
        Ok(())
    }

    /// The doorway `n` as it would be at the point of the wall nearest to
    /// `p`, or `None` when it fits into no wall there.
    pub fn moved(&self, n: usize, p: [f64; 2]) -> Option<Doorway> {
        let d = *self.doorways.get(n)?;
        let o = self.outline();
        let mut best: Option<(f64, Doorway)> = None;
        for wall in 0..o.len() {
            let (a, c) = (o[wall], o[(wall + 1) % o.len()]);
            let length = geom::dist2(a, c);
            let room = (length - d.width) / 2.0;
            if room < -1e-9 {
                continue;
            }
            let dir = [(c[0] - a[0]) / length, (c[1] - a[1]) / length];
            let t = ((p[0] - a[0]) * dir[0] + (p[1] - a[1]) * dir[1]).clamp(0.0, length);
            let far = geom::dist2(p, [a[0] + dir[0] * t, a[1] + dir[1] * t]);
            // To 5 cm, but never past the corner.
            let at = geom::snap(t - length / 2.0, 0.05).clamp(-room.max(0.0), room.max(0.0));
            let new = Doorway { wall, at, ..d };
            if self.without.contains(&wall) {
                continue;
            }
            let free = self.doorways.iter().enumerate().all(|(k, e)| k == n || e.wall != wall || (e.at - at).abs() >= (e.width + d.width) / 2.0 - 1e-9);
            if free && best.as_ref().is_none_or(|b| far < b.0) {
                best = Some((far, new));
            }
        }
        best.map(|b| b.1)
    }

    /// The two edges of a doorway on the outline.
    pub fn edges(&self, d: &Doorway) -> Option<[[f64; 2]; 2]> {
        let o = self.outline();
        let (a, c) = (*o.get(d.wall)?, o[(d.wall + 1) % o.len()]);
        let length = geom::dist2(a, c);
        Some([-0.5, 0.5].map(|s| {
            let t = (length / 2.0 + d.at + s * d.width) / length;
            [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t]
        }))
    }

    fn walls(&self, size: Size, b: &mut Built, most: usize) -> Result<(), String> {
        // The long side goes along the wall.
        let across = size[1] > size[0];
        let (long, thick) = if across { (size[1], size[0]) } else { (size[0], size[1]) };
        let o = self.outline();
        let n = o.len();
        let way = |k: usize| {
            let (a, c) = (o[k % n], o[(k + 1) % n]);
            let l = geom::dist2(a, c);
            ([(c[0] - a[0]) / l, (c[1] - a[1]) / l], l)
        };
        let there = |k: usize| !self.without.contains(&(k % n));
        for k in (0..n).filter(|k| there(*k)) {
            let (dir, length) = way(k);
            let turns_left = |a: [f64; 2], c: [f64; 2]| a[0] * c[1] - a[1] * c[0] > 0.0;
            // Past a corner that turns left there is only the outside, or the
            // other room when the wall after it is left out.
            let outer = [turns_left(way(k + n - 1).0, dir), turns_left(dir, way(k + 1).0)];
            let beside = [there(k + n - 1), there(k + 1)];
            let free = [outer[0] && beside[0], outer[1] && beside[1]];
            let mut doors: Vec<&Doorway> = self.doorways.iter().filter(|d| d.wall == k).collect();
            doors.sort_by(|a, c| a.at.total_cmp(&c.at));
            // Stretches: from, to, from what height, and which ends are free.
            let mut stretches = Vec::new();
            let mut from = (0.0, free[0]);
            for d in doors {
                let (left, right) = (length / 2.0 + d.at - d.width / 2.0, length / 2.0 + d.at + d.width / 2.0);
                for (open, gap) in [(outer[0] || !beside[0], left), (outer[1] || !beside[1], length - right)] {
                    if !open && gap < thick - 1e-6 {
                        b.notes.push(format!(
                            "The doorway in wall {} is narrower by {:.2} m: the wall round the inner corner stands in it",
                            k + 1,
                            thick - gap
                        ));
                    }
                }
                stretches.push((from.0, left, 0.0, [from.1, false]));
                stretches.push((left, right, d.height, [true, true]));
                from = (right, false);
            }
            stretches.push((from.0, length, 0.0, [from.1, free[1]]));
            for (a, c, low, ends) in stretches {
                if c - a < 0.01 || self.height - low < 0.01 {
                    continue;
                }
                // At an inner corner the other wall is as thick as this and fills it.
                let inner = (a == 0.0 && !outer[0] && beside[0]) || (c == length && !outer[1] && beside[1]);
                if low == 0.0 && inner && c - a <= thick + 1e-6 {
                    continue;
                }
                let over_door = low > 0.0;
                let name = if over_door { format!("wall {} over the doorway", k + 1) } else { format!("wall {}", k + 1) };
                let Some(rows) = spread(self.height - low, size[2]) else {
                    if over_door {
                        b.notes.push(format!("Open over the doorway of wall {}: a piece is {:.2} m high, {:.2} m are left", k + 1, size[2], self.height - low));
                        continue;
                    }
                    return Err(format!("The wall piece is {:.2} m high, the room only {:.2} m", size[2], self.height));
                };
                let Some((mut starts, over)) = fill(c - a, long, ends) else {
                    return Err(format!("{name}: {:.2} m between two edges, a piece is {long:.2} m long", c - a));
                };
                if over_door && over > 0.0 {
                    // Beside the doorway is wall; past a corner that turns right is the room.
                    let low = if free[0] { f64::MIN } else { -a };
                    let high = if free[1] { f64::MAX } else { length - long - a };
                    if low > high {
                        b.notes.push(format!("Open over the doorway of wall {}: a piece is longer than the wall", k + 1));
                        continue;
                    }
                    starts[0] = starts[0].clamp(low, high);
                }
                if over > 0.01 {
                    b.notes.push(format!(
                        "{name}: a piece is {over:.2} m longer than the stretch and sticks out{}",
                        if over_door { " over the walls beside it" } else { " past the corner" }
                    ));
                }
                overlap(&mut b.notes, &name, &[(&starts, long), (&rows, size[2])]);
                if b.pieces.len() + starts.len() * rows.len() > most {
                    return Err(too_many(most));
                }
                // Its inner face is on the outline; left of the way round is in.
                let heading = dir[1].atan2(dir[0]).to_degrees() - if across { 90.0 } else { 0.0 } + if self.turned { 180.0 } else { 0.0 };
                for z in &rows {
                    for s in &starts {
                        let t = a + s + long / 2.0;
                        let middle = [o[k][0] + dir[0] * t + dir[1] * thick / 2.0, o[k][1] + dir[1] * t - dir[0] * thick / 2.0, low + z + size[2] / 2.0];
                        b.pieces.push(Piece::plain(Part::Wall, middle, geom::wrap_heading(heading)));
                    }
                }
            }
        }
        Ok(())
    }
}

fn too_many(most: usize) -> String {
    format!("It would take more than the {most} objects that still fit in the property; use bigger pieces or a smaller room")
}

fn overlap(notes: &mut Vec<String>, name: &str, ways: &[(&Vec<f64>, f64)]) {
    let most = ways.iter().filter(|(s, _)| s.len() > 1).map(|(s, p)| 1.0 - (s[1] - s[0]) / p).fold(0.0, f64::max);
    if most > MUCH {
        notes.push(format!("{name}: the pieces overlap by {:.0} %; surfaces in one place may flicker", most * 100.0));
    }
}

/// Straight stairs up into the room's y: from the ground to `height`, over
/// `length` metres, of the piece `size` on as many steps as `rise` asks for.
pub fn stairs(size: Size, height: f64, length: f64, rise: f64, most: usize) -> Result<Built, String> {
    let sound = |x: f64, low: f64, high: f64| x.is_finite() && (low..=high).contains(&x);
    if !sound(height, 0.1, 30.0) || !sound(length, 0.1, 100.0) || !sound(rise, 0.05, 1.0) || size.iter().any(|x| !sound(*x, 0.005, 100.0)) {
        return Err("Stairs are 0.1 to 30 m high and up to 100 m long, with steps of 0.05 to 1 m".into());
    }
    let n = (height / rise - 1e-6).ceil().max(1.0);
    if n as usize > most {
        return Err(too_many(most));
    }
    let (up, on) = (height / n, length / n);
    let mut b = Built::default();
    if up > HIGH_STEP {
        b.notes.push(format!("Steps of {up:.2} m may be too high to walk up"));
    }
    if size[1] + 1e-6 < on {
        b.notes.push(format!("A step is {on:.2} m deep and the piece only {:.2} m: there are gaps", size[1]));
    }
    if size[2] + 1e-6 < up {
        b.notes.push(format!("The piece is {:.2} m high and a step {up:.2} m: one sees through between them", size[2]));
    }
    b.pieces = (1..=n as usize)
        .map(|k| {
            // The front edges are where the steps begin; the top is the step.
            let middle = [0.0, (k - 1) as f64 * on + size[1] / 2.0, k as f64 * up - size[2] / 2.0];
            Piece::plain(Part::Step, middle, 0.0)
        })
        .collect();
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Plan {
        Plan {
            form: Form::Rectangle,
            width: 4.0,
            depth: 6.0,
            height: 3.0,
            doorways: vec![],
            wall: Some([2.0, 0.2, 3.0]),
            floor: Some([2.0, 2.0, 0.1]),
            ceiling: None,
            turned: false,
            without: vec![],
            leaf: None,
            right: false,
        }
    }

    #[test]
    fn two_rooms_share_a_wall() {
        // The other one is on the right of wall 2, without its wall 4.
        let a = Plan { doorways: vec![Doorway { wall: 1, at: 0.0, width: 1.0, height: 3.0 }], ..plan() };
        let b = Plan { without: vec![3], ..plan() };
        let (one, two) = (a.build(256).unwrap(), b.build(256).unwrap());
        assert_eq!(two.pieces.iter().filter(|p| p.part == Part::Wall).count(), 2 + 3 + 2);
        // The other room begins where the shared wall ends.
        let by = 4.0 + 0.2;
        let floor = |x: f64, y: f64| {
            let on = |r: &Built, x: f64| r.pieces.iter().any(|p| p.part == Part::Floor && covers(p, [2.0, 2.0, 0.1], [x, y, -0.05]));
            on(&one, x) || on(&two, x - by)
        };
        let wall = |x: f64, y: f64| {
            let on = |r: &Built, x: f64| r.pieces.iter().any(|p| p.part == Part::Wall && covers(p, [2.0, 0.2, 3.0], [x, y, 1.0]));
            on(&one, x) || on(&two, x - by)
        };
        for k in 0..=80 {
            let x = -1.95 + k as f64 * (by + 3.9) / 80.0;
            assert!(floor(x, 3.0), "no floor at {x}");
            assert!(!wall(x, 3.0), "the way through is closed at {x}");
        }
        assert!(wall(2.1, 1.0) && wall(2.1, 5.0), "the shared wall is there");
        // What makes no sense.
        let no = |p: Plan| p.build(256).unwrap_err();
        assert!(no(Plan { without: vec![1], ..a.clone() }).contains("left out"));
        assert!(no(Plan { without: vec![0, 1, 2, 3], ..plan() }).contains("Every wall"));
        assert_ne!(Plan { without: vec![1], ..a }.moved(0, [2.2, 3.0]).unwrap().wall, 1);
        // An L without the wall at its inner corner: the one beside it is whole.
        let l = Plan { form: Form::Corner([2.0, 2.0]), width: 6.0, depth: 6.0, without: vec![3], ..plan() };
        let b = l.build(256).unwrap();
        assert!(b.pieces.iter().any(|p| p.part == Part::Wall && covers(p, [2.0, 0.2, 3.0], [1.1, 4.1, 1.0])), "wall 3 ends before the corner");
    }

    #[test]
    fn a_door_hangs_in_the_doorway_and_opens_into_the_room() {
        for size in [[0.98, 0.06, 2.1], [0.06, 0.98, 2.1]] {
            for (wall, right) in [(0, false), (1, true), (2, false), (3, true)] {
                let p =
                    Plan { doorways: vec![Doorway { wall, at: 0.3, width: 1.0, height: 2.1 }], wall: Some([0.5, 0.2, 0.7]), leaf: Some(size), right, ..plan() };
                let b = p.build(256).unwrap();
                let l: Vec<_> = b.pieces.iter().filter(|x| x.part == Part::Leaf).collect();
                assert_eq!(l.len(), 1);
                assert!(b.notes.iter().all(|n| !n.starts_with("Doorway")), "{:?}", b.notes);
                // In the middle of the opening and of the wall, on the floor.
                let [e, f] = p.edges(&p.doorways[0]).unwrap();
                let middle = [(e[0] + f[0]) / 2.0, (e[1] + f[1]) / 2.0];
                assert!((geom::dist2([l[0].middle[0], l[0].middle[1]], middle) - 0.1).abs() < 1e-9 && l[0].middle[2] == 1.05);
                // Turned about its hinge as it says, the edge is in the room.
                let shape = crate::propmodels::Shape::standing(size.map(|x| x as f32));
                let s = crate::swing::Swing::of(&shape, l[0].hinge.unwrap());
                let offset = [l[0].middle[0], l[0].middle[1], 0.0];
                let inside = |q: [f64; 2]| q[0].abs() < 2.0 && q[1] > 0.0 && q[1] < 6.0;
                let arc = s.arc(offset, l[0].heading, if l[0].left { 90.0 } else { -90.0 });
                assert!(inside(*arc.last().unwrap()), "wall {wall} {arc:?}");
                // On the right of who comes in: the wall's way goes to the right.
                let (near, far) = if right { (f, e) } else { (e, f) };
                assert!(geom::dist2(arc[0], near) < 0.2 && geom::dist2(arc[0], far) > 0.8);
            }
        }
    }

    #[test]
    fn doors_that_are_a_pair_or_do_not_fit() {
        let door = |width: f64, height: f64, leaf: Size| Plan {
            doorways: vec![Doorway { wall: 0, at: 0.0, width, height }],
            leaf: Some(leaf),
            wall: Some([1.0, 0.2, 1.0]),
            ..plan()
        };
        let p = door(2.0, 2.1, [0.99, 0.05, 2.1]);
        let b = p.build(256).unwrap();
        let l: Vec<_> = b.pieces.iter().filter(|x| x.part == Part::Leaf).collect();
        assert_eq!(l.iter().map(|x| (x.hinge, x.left)).collect::<Vec<_>>(), [(Some(false), true), (Some(true), false)]);
        assert!(l[0].middle[0] < 0.0 && l[1].middle[0] - l[0].middle[0] >= 0.99 - 1e-9);
        assert!(door(0.9, 2.1, [1.0, 0.05, 2.1]).build(256).unwrap_err().contains("only 0.90 m"));
        let notes = door(1.5, 2.6, [1.0, 0.05, 2.0]).build(256).unwrap().notes;
        assert!(notes.iter().any(|n| n.contains("0.50 m stay open beside")) && notes.iter().any(|n| n.contains("0.60 m stay open over")), "{notes:?}");
    }

    #[test]
    fn a_doorway_goes_to_the_wall_one_drags_it_to() {
        let mut p = plan();
        p.doorways = vec![Doorway { wall: 0, at: 0.0, width: 1.0, height: 2.1 }, Doorway { wall: 1, at: 0.0, width: 1.0, height: 2.1 }];
        let at = |q| p.moved(0, q).map(|d| (d.wall, d.at));
        assert_eq!(at([0.52, -0.4]), Some((0, 0.5)));
        assert_eq!(at([1.9, -0.4]), Some((0, 1.5)), "not past the corner");
        assert_eq!(at([2.2, 5.0]), Some((1, 2.0)));
        assert_eq!(at([-3.0, 3.0]), Some((3, 0.0)));
        // Where another one is, it goes elsewhere.
        assert_ne!(at([2.2, 3.1]).unwrap().0, 1);
        let e = p.edges(&p.doorways[1]).unwrap();
        assert_eq!(e, [[2.0, 2.5], [2.0, 3.5]]);
    }

    /// Is the point `p` within a piece?
    fn covers(p: &Piece, size: Size, at: [f64; 3]) -> bool {
        let l = geom::rotate([at[0] - p.middle[0], at[1] - p.middle[1]], -p.heading);
        l[0].abs() <= size[0] / 2.0 + 1e-6 && l[1].abs() <= size[1] / 2.0 + 1e-6 && (at[2] - p.middle[2]).abs() <= size[2] / 2.0 + 1e-6
    }

    /// Every place along the walls is closed but for the doorways, the floor is
    /// whole, and no piece reaches into the room.
    fn closed(p: &Plan, b: &Built) {
        let o = p.outline();
        let wall = p.wall.unwrap();
        let thin = wall[0].min(wall[1]);
        let walls: Vec<_> = b.pieces.iter().filter(|x| x.part == Part::Wall).collect();
        for k in 0..o.len() {
            let (a, c) = (o[k], o[(k + 1) % o.len()]);
            let l = geom::dist2(a, c);
            let dir = [(c[0] - a[0]) / l, (c[1] - a[1]) / l];
            let at = |t: f64, out: f64, z: f64| [a[0] + dir[0] * t + dir[1] * out, a[1] + dir[1] * t - dir[0] * out, z];
            for step in 0..=40 {
                let t = (l * step as f64 / 40.0).clamp(0.01, l - 0.01);
                for z in [0.05, p.height / 2.0, p.height - 0.05] {
                    let open = p.doorways.iter().any(|d| d.wall == k && (t - l / 2.0 - d.at).abs() < d.width / 2.0 - 0.01 && z < d.height);
                    let hit = walls.iter().any(|w| covers(w, wall, at(t, thin / 2.0, z)));
                    assert_eq!(hit, !open, "wall {k} at {t:.2}, {z:.2}");
                    let inside = at(t.clamp(0.1, l - 0.1), -0.05, z);
                    assert!(!walls.iter().any(|w| covers(w, wall, inside)), "wall {k} reaches in at {t:.2}");
                }
            }
        }
        for (low, high) in p.areas() {
            for i in 0..=20 {
                for j in 0..=20 {
                    let at = [low[0] + (high[0] - low[0]) * i as f64 / 20.0, low[1] + (high[1] - low[1]) * j as f64 / 20.0, -0.01];
                    assert!(b.pieces.iter().any(|x| x.part == Part::Floor && covers(x, p.floor.unwrap(), at)), "no floor at {at:?}");
                }
            }
        }
    }

    #[test]
    fn a_room_of_whole_pieces() {
        let b = plan().build(256).unwrap();
        assert_eq!(b.pieces.iter().filter(|p| p.part == Part::Wall).count(), 2 + 3 + 2 + 3);
        assert_eq!(b.pieces.iter().filter(|p| p.part == Part::Floor).count(), 6);
        assert!(b.notes.is_empty(), "{:?}", b.notes);
        closed(&plan(), &b);
    }

    #[test]
    fn sizes_that_are_no_multiple_are_closed_too() {
        let mut p = Plan { width: 3.3, depth: 5.1, height: 4.0, ..plan() };
        closed(&p, &p.build(256).unwrap());
        // A piece that is deep instead of wide.
        p.wall = Some([0.2, 2.0, 1.5]);
        closed(&p, &p.build(256).unwrap());
        p.turned = true;
        closed(&p, &p.build(256).unwrap());
    }

    #[test]
    fn a_corner_left_out_and_doorways() {
        let mut p =
            Plan { form: Form::Corner([2.0, 2.5]), width: 5.0, depth: 6.5, height: 3.2, wall: Some([1.0, 0.15, 1.1]), floor: Some([1.0, 1.0, 0.1]), ..plan() };
        p.doorways = vec![
            Doorway { wall: 0, at: 0.5, width: 1.1, height: 2.1 },
            Doorway { wall: 5, at: -1.0, width: 1.0, height: 2.0 },
            Doorway { wall: 5, at: 1.5, width: 1.0, height: 2.0 },
        ];
        closed(&p, &p.build(256).unwrap());
    }

    #[test]
    fn a_piece_too_long_reaches_out_of_the_room_and_never_into_it() {
        let mut p = plan();
        p.doorways = vec![Doorway { wall: 0, at: 0.0, width: 1.0, height: 3.0 }];
        let b = p.build(256).unwrap();
        assert!(b.notes.iter().any(|n| n.contains("sticks out past the corner")), "{:?}", b.notes);
        closed(&p, &b);
        // Between two doorways there is nowhere to go.
        p.doorways = vec![Doorway { wall: 0, at: -1.0, width: 1.0, height: 2.0 }, Doorway { wall: 0, at: 1.0, width: 1.0, height: 2.0 }];
        assert!(p.build(256).unwrap_err().contains("between two edges"));
    }

    #[test]
    fn what_is_over_a_doorway_stays_out_of_the_room_at_an_inner_corner() {
        // Wall 3 ends at no outer corner on its right.
        let mut p = Plan { form: Form::Corner([2.0, 2.0]), width: 6.0, depth: 6.0, wall: Some([2.0, 0.2, 0.5]), floor: Some([2.0, 2.0, 0.1]), ..plan() };
        p.doorways = vec![Doorway { wall: 3, at: -0.3, width: 1.0, height: 2.0 }];
        let b = p.build(256).unwrap();
        assert!(!b.notes.iter().any(|n| n.contains("narrower")), "{:?}", b.notes);
        closed(&p, &b);
        p.doorways[0].at = -0.5;
        assert!(p.build(256).unwrap().notes.iter().any(|n| n.contains("narrower by 0.20 m")));
    }

    #[test]
    fn what_does_not_go_is_said() {
        let no = |change: &dyn Fn(&mut Plan), part: &str| {
            let mut p = plan();
            change(&mut p);
            let why = p.build(256).unwrap_err();
            assert!(why.contains(part), "{why}");
        };
        no(&|p| p.width = f64::NAN, "0.5 to 100");
        no(&|p| p.height = 2.0, "The wall piece is 3.00 m high");
        no(&|p| p.floor = Some([9.0, 9.0, 0.1]), "bigger than");
        no(&|p| p.form = Form::Corner([4.0, 1.0]), "smaller than the room");
        no(&|p| (p.wall, p.floor) = (None, None), "Choose a piece");
        no(&|p| p.doorways = vec![Doorway { wall: 0, at: 1.8, width: 1.0, height: 2.0 }], "does not fit");
        no(&|p| p.doorways = vec![Doorway { wall: 4, at: 0.0, width: 1.0, height: 2.0 }], "no wall 5");
        no(&|p| p.floor = Some([0.1, 0.1, 0.1]), "more than the 256");
        // Nothing over a doorway is a note: the way in is still there.
        let mut p = plan();
        p.doorways = vec![Doorway { wall: 1, at: 1.0, width: 1.0, height: 2.1 }];
        assert!(p.build(256).unwrap().notes.iter().any(|n| n.starts_with("Open over the doorway of wall 2")));
    }

    #[test]
    fn stairs_end_at_the_height_asked_for() {
        let b = stairs([1.2, 0.4, 0.3], 3.0, 4.5, 0.2, 100).unwrap();
        assert_eq!(b.pieces.len(), 15);
        let top = |p: &Piece| p.middle[2] + 0.15;
        assert!((top(&b.pieces[0]) - 0.2).abs() < 1e-9 && (top(&b.pieces[14]) - 3.0).abs() < 1e-9);
        assert!((b.pieces[14].middle[1] - 0.2 - 4.2).abs() < 1e-9 && b.notes.is_empty());
        let b = stairs([1.2, 0.2, 0.1], 3.0, 4.0, 0.5, 100).unwrap();
        assert_eq!(b.notes.len(), 3);
        assert!(stairs([1.0; 3], 3.0, 4.0, 0.05, 20).is_err() && stairs([1.0; 3], f64::INFINITY, 4.0, 0.2, 20).is_err());
    }
}

//! Rooms and stairs of the user's own size, put together from pieces: any model
//! of the library may be the wall, the floor, the ceiling or the step.
//!
//! The mod cannot scale or cut an object. A stretch that is not a whole number
//! of pieces long is therefore filled with one more, and they overlap evenly.
//! What a piece cannot do is said in words, never made to look right.
//!
//! Everything here is in the room's own frame, metres: x right, y into the
//! room, z up from its floor; the front wall is on y = 0, its middle at x = 0.

use crate::floorplan::{self, Corners, Rect};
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
    /// Stands in a window.
    Pane,
}

/// What is built. A corridor is a narrow rectangle.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    Rectangle,
    /// Without the corner at the back on the right, `[width, depth]` of it.
    Corner([f64; 2]),
    /// Any corners, see `floorplan`. Width and depth of the plan do not count
    /// then.
    Own(Corners),
}

/// An opening in a wall: a doorway, or a window when it begins above the floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doorway {
    /// Which wall, counted from the front one to the right and round.
    pub wall: usize,
    /// From the middle of that wall, to the right for who looks at it from
    /// outside the front; along the wall's way round for the others.
    pub at: f64,
    pub width: f64,
    pub height: f64,
    /// How high over the floor it begins; a doorway at 0.
    pub sill: f64,
    /// The only storey that has it, from 0; none: every one.
    pub storey: Option<usize>,
}

impl Doorway {
    /// On the ground.
    pub fn door(wall: usize, at: f64, width: f64, height: f64) -> Doorway {
        Doorway { wall, at, width, height, sill: 0.0, storey: Some(0) }
    }

    /// On every storey.
    pub fn window(wall: usize, at: f64, width: f64, height: f64, sill: f64) -> Doorway {
        Doorway { wall, at, width, height, sill, storey: None }
    }

    pub fn is_window(&self) -> bool {
        self.sill > 0.0
    }

    fn word(&self) -> &'static str {
        if self.is_window() {
            "window"
        } else {
            "doorway"
        }
    }

    /// For the beginning of a sentence: "Window 2".
    fn called(&self, n: usize) -> String {
        format!("{} {}", if self.is_window() { "Window" } else { "Doorway" }, n + 1)
    }

    fn is_on(&self, storey: usize) -> bool {
        self.storey.is_none_or(|s| s == storey)
    }

    fn overlaps(&self, e: &Doorway) -> bool {
        let together = e.storey.is_none() || self.storey.is_none() || e.storey == self.storey;
        together && e.wall == self.wall && (e.at - self.at).abs() < (e.width + self.width) / 2.0 - 1e-9
    }
}

/// Stairs from every storey to the one above, at the same place in each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// The middle of the front edge of the first step.
    pub at: [f64; 2],
    /// Quarter turns against the clock; 0 goes up into the room.
    pub turns: u8,
    pub length: f64,
    /// A step is at most this high.
    pub rise: f64,
    /// Half of it comes back beside the other half, on the right of who goes
    /// up, with a landing as deep as a step is wide between them.
    pub landing: bool,
}

/// A flight with a piece for its steps: what it takes from the room.
struct Climb {
    stands: Rect,
    /// What must be open in the floor above.
    opens: Vec<Rect>,
    /// The floor one steps on from, and off to.
    before: Rect,
    after: Rect,
    built: Built,
}

/// Over a step there must be this much air, or the floor above is left open.
const HEAD: f64 = 2.0;
/// Between the stairs and the edge of the opening over them.
const BESIDE: f64 = 0.05;
/// A strip of floor beside that opening may be too narrow for a piece, which
/// then reaches this far out through the wall at most.
const PAST: f64 = 0.6;
/// A strip narrower than this may also stay open.
const SLIVER: f64 = 0.5;
/// So much floor is needed to step on and off.
const LANDING: f64 = 0.6;
pub const MOST_STOREYS: usize = 10;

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
    /// The walls reach round the outer corners, where a notch as deep as they
    /// are thick is left otherwise.
    pub corners: bool,
    /// Walls that are left out, because another room has one there. The floor
    /// and the ceiling then reach under that wall.
    pub without: Vec<usize>,
    /// What hangs in the doorways; a pair of it where two fit.
    pub leaf: Option<Size>,
    /// Hinged on the right of who comes in; of a pair both sides are.
    pub right: bool,
    /// What stands in the windows.
    pub pane: Option<Size>,
    /// The same rooms on top of each other, each `height` above the last. The
    /// floor of one is the ceiling of the one below.
    pub storeys: usize,
    pub flight: Option<Flight>,
    pub step: Option<Size>,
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

/// Pieces side by side over a rectangle: its low corner, where they begin in x
/// and y, the size they take there, and their heading.
struct Laid {
    low: [f64; 2],
    xs: Vec<f64>,
    ys: Vec<f64>,
    size: [f64; 2],
    heading: f64,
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
    pub fn outline(&self) -> Corners {
        let (w, d) = (self.width / 2.0, self.depth);
        match &self.form {
            Form::Rectangle => vec![[-w, 0.0], [w, 0.0], [w, d], [-w, d]],
            Form::Corner([cw, cd]) => vec![[-w, 0.0], [w, 0.0], [w, d - cd], [w - cw, d - cd], [w - cw, d], [-w, d]],
            Form::Own(o) => o.clone(),
        }
    }

    /// What the floor must fill: the outline, and the strip under the wall of
    /// the other room where two meet.
    fn ground(&self) -> Corners {
        let thick = self.wall.map_or(0.0, |s| s[0].min(s[1]));
        let mut o = self.outline();
        for k in self.without.iter().filter(|k| thick > 0.0 && **k < o.len()).copied().collect::<Vec<_>>() {
            let wider = floorplan::push(&o, k, thick);
            if floorplan::check(&wider).is_ok() {
                o = wider;
            }
        }
        o
    }

    /// The flight of one storey, where its numbers make sense.
    fn climb(&self) -> Option<Result<Climb, String>> {
        let (f, step) = self.flight.as_ref().filter(|_| self.storeys > 1).zip(self.step)?;
        Some(f.climb(step, self.height, self.floor.map_or(0.0, |s| s[2])))
    }

    /// The footprint of the stairs between the storeys.
    pub fn flight_stands(&self) -> Option<Rect> {
        Some(self.climb()?.ok()?.stands)
    }

    /// The stairs together with what is open over them.
    pub fn flight_outer(&self) -> Option<Rect> {
        let c = self.climb()?.ok()?;
        Some(c.opens.iter().fold(c.stands, |a, b| ([0, 1].map(|k| a.0[k].min(b.0[k])), [0, 1].map(|k| a.1[k].max(b.1[k])))))
    }

    /// Whether the stairs and their opening are within the walls.
    pub fn flight_fits(&self) -> bool {
        let o = self.outline();
        self.climb().is_none_or(|c| c.is_ok_and(|c| c.opens.iter().chain([&c.stands]).all(|r| floorplan::holds_all(&o, *r))))
    }

    /// The plan with another outline. `to` names the walls an opening of an old
    /// wall may go to; it stays as near as it can to where it was.
    fn reshaped(&self, new: Corners, to: impl Fn(usize) -> Vec<usize>) -> Result<Plan, String> {
        floorplan::check(&new)?;
        let old = self.outline();
        let mut p = Plan { form: Form::Own(new.clone()), doorways: Vec::new(), without: Vec::new(), ..self.clone() };
        for (n, d) in self.doorways.iter().enumerate() {
            let (a, c) = (old[d.wall % old.len()], old[(d.wall + 1) % old.len()]);
            let t = 0.5 + d.at / geom::dist2(a, c);
            let was = [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t];
            let seats = to(d.wall).into_iter().filter_map(|wall| {
                let (a, c) = (new[wall], new[(wall + 1) % new.len()]);
                let long = geom::dist2(a, c);
                let dir = [(c[0] - a[0]) / long, (c[1] - a[1]) / long];
                let free = (long - d.width) / 2.0;
                let along = (was[0] - a[0]) * dir[0] + (was[1] - a[1]) * dir[1] - long / 2.0;
                // How far it must go along the wall.
                (free >= -1e-9).then(|| (along.clamp(-free.max(0.0), free.max(0.0)), along)).map(|(at, along)| ((at - along).abs(), Doorway { wall, at, ..*d }))
            });
            let seat = seats.min_by(|a, b| a.0.total_cmp(&b.0)).map(|s| s.1);
            match seat.filter(|s| !p.doorways.iter().any(|e| s.overlaps(e))) {
                Some(s) => p.doorways.push(s),
                None => return Err(format!("{} is in the way", d.called(n))),
            }
        }
        for w in self.without.iter().flat_map(|w| to(*w)) {
            if !p.without.contains(&w) {
                p.without.push(w);
            }
        }
        Ok(p)
    }

    fn has_wall(&self, k: usize) -> Result<Corners, String> {
        let o = self.outline();
        if k < o.len() {
            Ok(o)
        } else {
            Err(format!("The room has no wall {}", k + 1))
        }
    }

    /// Wall `k` this much farther out, or in when negative.
    pub fn pushed(&self, k: usize, out: f64) -> Result<Plan, String> {
        self.reshaped(floorplan::push(&self.has_wall(k)?, k, out), |w| vec![w])
    }

    /// The middle third of wall `k` stands out, or in when negative.
    pub fn with_bay(&self, k: usize, out: f64) -> Result<Plan, String> {
        let left_out = self.without.contains(&k);
        self.reshaped(floorplan::bay(&self.has_wall(k)?, k, out), |w| match w.cmp(&k) {
            std::cmp::Ordering::Less => vec![w],
            std::cmp::Ordering::Equal if left_out => (k..k + 5).collect(),
            std::cmp::Ordering::Equal => vec![k + 2, k, k + 4],
            std::cmp::Ordering::Greater => vec![w + 4],
        })
    }

    /// Corner `c` somewhere else.
    pub fn with_corner(&self, c: usize, at: [f64; 2]) -> Result<Plan, String> {
        let mut o = self.has_wall(c)?;
        o[c] = at;
        self.reshaped(o, |w| vec![w])
    }

    /// A new corner in the middle of wall `k`.
    pub fn split(&self, k: usize) -> Result<Plan, String> {
        self.reshaped(floorplan::split(&self.has_wall(k)?, k), |w| match w.cmp(&k) {
            std::cmp::Ordering::Less => vec![w],
            std::cmp::Ordering::Equal => vec![k, k + 1],
            std::cmp::Ordering::Greater => vec![w + 1],
        })
    }

    /// Without corner `c`.
    pub fn joined(&self, c: usize) -> Result<Plan, String> {
        let (new, now) = floorplan::joined(&self.has_wall(c)?, c);
        self.reshaped(new, |w| vec![now[w]])
    }

    /// The corner at the end of wall `k` cut off, or round.
    pub fn rounded(&self, k: usize, by: f64, parts: usize) -> Result<Plan, String> {
        let o = self.has_wall(k)?;
        let c = (k + 1) % o.len();
        self.reshaped(floorplan::rounded(&o, c, by, parts)?, |w| vec![if c == 0 || w < c { w } else { w + parts }])
    }

    /// Without steps in a wall that are shorter than `short`.
    pub fn straightened(&self, short: f64) -> Plan {
        let (new, kept) = floorplan::straighten(&self.outline(), short);
        self.reshaped(new, |w| vec![kept[w]]).unwrap_or_else(|_| self.clone())
    }

    fn check(&self) -> Result<(), String> {
        let sound = |x: f64, low: f64, high: f64| x.is_finite() && (low..=high).contains(&x);
        let own = matches!(self.form, Form::Own(_));
        if !own && (!sound(self.width, 0.5, 100.0) || !sound(self.depth, 0.5, 100.0)) || !sound(self.height, 0.5, 30.0) {
            return Err("A room is 0.5 to 100 m wide and deep, and 0.5 to 30 m high".into());
        }
        if let Form::Own(o) = &self.form {
            floorplan::check(o)?;
        }
        if !(1..=MOST_STOREYS).contains(&self.storeys) {
            return Err(format!("A building has 1 to {MOST_STOREYS} storeys"));
        }
        if self.storeys > 1 && self.floor.is_none() {
            return Err("Choose a piece for the floor: the storeys above stand on it".into());
        }
        if let Form::Corner([cw, cd]) = self.form {
            if !sound(cw, 0.1, self.width - 0.1) || !sound(cd, 0.1, self.depth - 0.1) {
                return Err("The corner that is left out must be smaller than the room".into());
            }
        }
        if [self.wall, self.floor, self.ceiling, self.leaf, self.pane, self.step].iter().flatten().flatten().any(|x| !sound(*x, 0.005, 100.0)) {
            return Err("The size of a piece is not known".into());
        }
        if self.wall.is_none() && self.floor.is_none() && self.ceiling.is_none() {
            return Err("Choose a piece for the walls, the floor or the ceiling".into());
        }
        let o = self.outline();
        for (n, d) in self.doorways.iter().enumerate() {
            let name = d.called(n);
            let Some(a) = o.get(d.wall) else { return Err(format!("{name}: the room has no wall {}", d.wall + 1)) };
            let long = geom::dist2(*a, o[(d.wall + 1) % o.len()]);
            if self.without.contains(&d.wall) {
                return Err(format!("{name} is in wall {}, which is left out", d.wall + 1));
            }
            if !sound(d.width, 0.3, long) || !d.at.is_finite() || d.at.abs() + d.width / 2.0 > long / 2.0 + 1e-6 {
                return Err(format!("{name} does not fit in its wall of {long:.2} m"));
            }
            if !sound(d.sill, 0.0, self.height) || !sound(d.height, 0.3, self.height - d.sill + 1e-6) {
                return Err(format!("{name} is higher than the room"));
            }
            if self.doorways[..n].iter().any(|e| d.overlaps(e)) {
                return Err(format!("{name} overlaps another one"));
            }
        }
        if let (Some(f), true) = (&self.flight, self.storeys > 1) {
            if self.step.is_none() {
                return Err("Choose a piece for the steps".into());
            }
            if f.at.iter().any(|x| !x.is_finite()) || !sound(f.length, 0.5, 100.0) || !sound(f.rise, 0.05, 1.0) {
                return Err("Stairs are 0.5 to 100 m long, with steps of 0.05 to 1 m".into());
            }
            if let Some(Err(why)) = self.climb() {
                return Err(why);
            }
            if !self.flight_fits() {
                return Err("The stairs do not fit into the room: move, turn or shorten them".into());
            }
        }
        Ok(())
    }

    /// Puts the room together, or the storeys of them, at most `most` pieces.
    pub fn build(&self, most: usize) -> Result<Built, String> {
        self.check()?;
        let mut b = Built::default();
        for storey in 0..self.storeys {
            let top = storey + 1 == self.storeys;
            let one =
                Plan { ceiling: self.ceiling.filter(|_| top), doorways: self.doorways.iter().filter(|d| d.is_on(storey)).copied().collect(), ..self.clone() };
            let from = b.pieces.len();
            one.storey(storey, &mut b, most)?;
            if let Some(c) = self.climb().filter(|_| !top) {
                let flight = c?.built;
                if b.pieces.len() + flight.pieces.len() > most {
                    return Err(too_many(most));
                }
                b.notes.extend(flight.notes);
                b.pieces.extend(flight.pieces);
            }
            b.pieces[from..].iter_mut().for_each(|p| p.middle[2] += storey as f64 * self.height);
        }
        self.remarks(&mut b.notes);
        let mut told = std::collections::HashSet::new();
        b.notes.retain(|n| told.insert(n.clone()));
        Ok(b)
    }

    /// What is missing or of no use in the whole of it.
    fn remarks(&self, notes: &mut Vec<String>) {
        if self.wall.is_some() && self.floor.is_none() {
            notes.push("No floor: the player stands on what is there already".into());
        }
        if self.leaf.is_some() && self.doorways.iter().all(Doorway::is_window) {
            notes.push("No doorway: the door hangs nowhere".into());
        }
        if self.pane.is_some() && !self.doorways.iter().any(Doorway::is_window) {
            notes.push("No window: the piece for windows stands nowhere".into());
        }
        if self.doorways.iter().any(|d| d.storey.is_some_and(|s| s >= self.storeys)) {
            notes.push("An opening is on a storey that is not there".into());
        }
        if self.storeys < 2 {
            return;
        }
        let Some(Ok(c)) = self.climb() else {
            return notes.push("No stairs: nobody gets to the storeys above".into());
        };
        let o = self.outline();
        for (r, what) in [(c.before, "before the first step"), (c.after, "after the last step")] {
            if !floorplan::holds_all(&o, r) {
                notes.push(format!("There is less than {LANDING} m of floor {what}"));
            }
        }
    }

    /// One storey, as if it stood on the ground.
    fn storey(&self, storey: usize, b: &mut Built, most: usize) -> Result<(), String> {
        if let Some(size) = self.wall {
            let n = self.outline().len();
            if (0..n).all(|k| self.without.contains(&k)) {
                return Err("Every wall is left out".into());
            }
            self.walls(size, b, most)?;
        }
        let open = self.climb().filter(|_| storey > 0).and_then(Result::ok).map(|c| c.opens).unwrap_or_default();
        if let Some(size) = self.floor {
            self.lay(Part::Floor, size, &open, b, most)?;
        }
        if let Some(size) = self.ceiling {
            self.lay(Part::Ceiling, size, &[], b, most)?;
        }
        if let Some(size) = self.leaf {
            self.leaves(size, b, most)?;
        }
        if let Some(size) = self.pane {
            self.panes(size, b, most)?;
        }
        Ok(())
    }

    /// The floor or the ceiling, but for what stays open.
    fn lay(&self, part: Part, size: Size, open: &[Rect], b: &mut Built, most: usize) -> Result<(), String> {
        let ground = self.ground();
        let z = if part == Part::Floor { -size[2] / 2.0 } else { self.height + size[2] / 2.0 };
        let name = if part == Part::Floor { "floor" } else { "ceiling" };
        if floorplan::slanted(&ground) {
            return self.lay_slanted(part, size, (&ground, open), (name, z), b, most);
        }
        // Along or across, whichever fits with fewer pieces.
        let fit = |(low, high): Rect| {
            let ways = [([size[0], size[1]], 0.0), ([size[1], size[0]], 90.0)];
            let fits = ways.iter().filter_map(|(size, heading)| {
                let (xs, ys) = (spread(high[0] - low[0], size[0])?, spread(high[1] - low[1], size[1])?);
                Some(Laid { low, xs, ys, size: *size, heading: *heading })
            });
            fits.min_by_key(|l| l.xs.len() * l.ys.len())
        };
        // Cut into strips either way; a piece too big for a strip may reach
        // over the floor beside it.
        // Beside the stairs the piece may reach out through the wall instead.
        let wider = |(low, high): Rect| {
            let ways = [[size[0], size[1]], [size[1], size[0]]].into_iter().flat_map(|s| (0..4).map(move |k| (s, k)));
            let all = ways.filter_map(|(s, k)| {
                let past = [(s[0] - high[0] + low[0]).max(0.0), (s[1] - high[1] + low[1]).max(0.0)];
                let (mut l, mut h) = (low, high);
                for a in 0..2 {
                    if k >> a & 1 == 1 {
                        l[a] -= past[a];
                    } else {
                        h[a] += past[a];
                    }
                }
                let free = open.iter().all(|o| (0..2).any(|a| h[a] <= o.0[a] + 1e-6 || o.1[a] <= l[a] + 1e-6));
                let far = past[0].max(past[1]);
                (!open.is_empty() && free && far <= PAST).then_some((far, (l, h)))
            });
            all.min_by(|a, b| a.0.total_cmp(&b.0)).and_then(|(far, r)| Some((far, fit(r)?)))
        };
        let cut = |axis: usize| {
            let one = |r: Rect| fit(r).or_else(|| (0..2).find_map(|a| fit(floorplan::grown(&ground, open, r, a)))).ok_or(r);
            let mut left = Vec::new();
            let mut laid = Vec::new();
            for r in floorplan::areas(&ground, open, axis) {
                match one(r) {
                    Ok(l) => laid.push((0.0, l)),
                    Err(r) if wider(r).is_some() => laid.extend(wider(r)),
                    Err(r) if !open.is_empty() && (r.1[0] - r.0[0]).min(r.1[1] - r.0[1]) < SLIVER => left.push(r),
                    Err(r) => return Err(r),
                }
            }
            Ok((laid, left))
        };
        let count = |all: &[(f64, Laid)]| all.iter().map(|(_, l)| l.xs.len() * l.ys.len()).sum::<usize>();
        let laid = match (cut(0), cut(1)) {
            (Ok(a), Ok(c)) => Ok(if (c.1.len(), count(&c.0)) < (a.1.len(), count(&a.0)) { c } else { a }),
            (Ok(a), _) | (_, Ok(a)) => Ok(a),
            (Err(r), _) => Err(r),
        };
        let (laid, left) = laid.map_err(|(low, high)| {
            let (w, d) = (high[0] - low[0], high[1] - low[1]);
            format!("The {name} piece ({:.2} x {:.2} m) is bigger than the part of the {name} it must fill ({w:.2} x {d:.2} m)", size[0], size[1])
        })?;
        if b.pieces.len() + count(&laid) > most {
            return Err(too_many(most));
        }
        for (low, high) in left {
            b.notes.push(format!("{:.2} x {:.2} m of the {name} beside the stairs stay open: no piece is that small", high[0] - low[0], high[1] - low[1]));
        }
        for (past, l) in laid {
            if past > 0.01 {
                b.notes.push(format!("The {name} beside the stairs reaches {past:.2} m out through the wall: a piece is that much too long"));
            }
            overlap(&mut b.notes, name, &[(&l.xs, l.size[0]), (&l.ys, l.size[1])]);
            for y in &l.ys {
                let middle = |x: &f64| [l.low[0] + x + l.size[0] / 2.0, l.low[1] + y + l.size[1] / 2.0, z];
                b.pieces.extend(l.xs.iter().map(|x| Piece::plain(part, middle(x), l.heading)));
            }
        }
        Ok(())
    }

    /// Under walls that are not all along x or y: rows of pieces, each as long
    /// as the floor is anywhere in it. They reach out under slanted walls.
    fn lay_slanted(&self, part: Part, size: Size, floor: (&[[f64; 2]], &[Rect]), (name, z): (&str, f64), b: &mut Built, most: usize) -> Result<(), String> {
        let ways = [([size[0], size[1]], 0.0), ([size[1], size[0]], 90.0)];
        let all = (0..2).flat_map(|axis| ways.map(|(s, heading)| (axis, s, heading)));
        let all = all.filter_map(|(axis, s, heading)| Some((rows(floor, s, axis)?, s, heading)));
        // The one that stays within the walls best, then with the fewest pieces.
        let rank = |r: &Rows| (r.open > 0.01, (r.out / 0.2).ceil() as usize, r.low.len());
        let Some((r, s, heading)) = all.min_by_key(|(r, ..)| rank(r)) else {
            return Err(format!("The {name} piece ({:.2} x {:.2} m) is too big to lie beside the stairs", size[0], size[1]));
        };
        if b.pieces.len() + r.low.len() > most {
            return Err(too_many(most));
        }
        let out = r.out - self.wall.map_or(0.0, |w| w[0].min(w[1]));
        if out > 0.05 {
            b.notes.push(format!("The {name} reaches up to {out:.2} m out under the walls: its pieces cannot be cut to a slanted one"));
        }
        if r.open > 0.01 {
            b.notes.push(format!("Up to {:.2} m of the {name} beside the stairs stay open: no piece is that small", r.open));
        }
        if r.over > MUCH {
            b.notes.push(format!("{name}: the pieces overlap by {:.0} %; surfaces in one place may flicker", r.over * 100.0));
        }
        b.pieces.extend(r.low.iter().map(|l| Piece::plain(part, [l[0] + s[0] / 2.0, l[1] + s[1] / 2.0, z], heading)));
        Ok(())
    }

    /// As many pieces as fit beside and over each other in every window, in
    /// the middle of the wall.
    fn panes(&self, size: Size, b: &mut Built, most: usize) -> Result<(), String> {
        let across = size[1] > size[0];
        let long = size[0].max(size[1]);
        let deep = self.wall.map_or(0.0, |w| w[0].min(w[1]));
        let o = self.outline();
        for (n, d) in self.doorways.iter().enumerate().filter(|(_, d)| d.is_window()) {
            let name = d.called(n);
            if long > d.width + 0.05 || size[2] > d.height + 0.05 {
                return Err(format!("{name} is only {:.2} x {:.2} m, the piece for it {long:.2} x {:.2} m", d.width, d.height, size[2]));
            }
            let (count, rows) = (((d.width + 0.05) / long).floor(), ((d.height + 0.05) / size[2]).floor());
            if b.pieces.len() as f64 + count * rows > most as f64 {
                return Err(too_many(most));
            }
            let (beside, over) = ((d.width - count * long).max(0.0), (d.height - rows * size[2]).max(0.0));
            if beside > 0.1 || over > 0.1 {
                b.notes.push(format!("{name}: {beside:.2} m stay open beside its piece and {over:.2} m over it"));
            }
            let (a, c) = (o[d.wall], o[(d.wall + 1) % o.len()]);
            let length = geom::dist2(a, c);
            let dir = [(c[0] - a[0]) / length, (c[1] - a[1]) / length];
            let heading = geom::wrap_heading(dir[1].atan2(dir[0]).to_degrees() - if across { 90.0 } else { 0.0 });
            for row in 0..rows as usize {
                for k in 0..count as usize {
                    let t = length / 2.0 + d.at + (k as f64 + 0.5 - count / 2.0) * long;
                    let z = d.sill + (row as f64 + 0.5) * size[2];
                    let middle = [a[0] + dir[0] * t + dir[1] * deep / 2.0, a[1] + dir[1] * t - dir[0] * deep / 2.0, z];
                    b.pieces.push(Piece::plain(Part::Pane, middle, heading));
                }
            }
        }
        Ok(())
    }

    /// A door, or a pair, in every doorway: closed, in the middle of the wall.
    fn leaves(&self, size: Size, b: &mut Built, most: usize) -> Result<(), String> {
        let across = size[1] > size[0];
        let (long, thick) = if across { (size[1], size[0]) } else { (size[0], size[1]) };
        // Without walls of its own it hangs where their inner face would be.
        let deep = self.wall.map_or(0.0, |w| w[0].min(w[1]));
        let o = self.outline();
        for (n, d) in self.doorways.iter().enumerate().filter(|(_, d)| !d.is_window()) {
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
            let free = self.doorways.iter().enumerate().all(|(k, e)| k == n || !new.overlaps(e));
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
            // How the way turns at either end: cosine and sine.
            let turns = [floorplan::turn(&o, (k + n - 1) % n), floorplan::turn(&o, k)];
            // Past a corner that turns left there is only the outside, or the
            // other room when the wall after it is left out.
            let outer = turns.map(|t| t[1] > 1e-6);
            let square = turns.map(|t| t[0].abs() < 1e-6);
            let beside = [there(k + n - 1), there(k + 1)];
            let free = [outer[0] && beside[0], outer[1] && beside[1]];
            let mut doors: Vec<&Doorway> = self.doorways.iter().filter(|d| d.wall == k).collect();
            doors.sort_by(|a, c| a.at.total_cmp(&c.at));
            // Stretches: from, to, from and to what height, and which ends are free.
            let mut stretches = Vec::new();
            let mut from = (0.0, free[0]);
            // Round an outer corner, unless an opening goes right up to it.
            let clear = |w: usize, end: f64| {
                let long = way(w).1;
                self.doorways.iter().filter(|d| d.wall == w % n).all(|d| long / 2.0 - end * d.at - d.width / 2.0 > 0.01)
            };
            if self.corners && free[0] && turns[0][0] > 1e-6 && clear(k, -1.0) && clear(k + n - 1, 1.0) {
                from.0 = -thick * turns[0][1] / (1.0 + turns[0][0]);
            }
            let round = match turns[1] {
                _ if !self.corners || !free[1] || !clear(k, 1.0) => 0.0,
                // Both walls go on to where their outer faces meet.
                [cos, sin] if cos > 1e-6 && clear(k + 1, -1.0) => thick * sin / (1.0 + cos),
                [cos, _] if cos > 1e-6 => 0.0,
                // One of them does, but not out of the other's outer face.
                [_, sin] => thick / sin,
            };
            for d in &doors {
                let (left, right) = (length / 2.0 + d.at - d.width / 2.0, length / 2.0 + d.at + d.width / 2.0);
                for (end, gap) in [left, length - right].into_iter().enumerate() {
                    // So far the wall round an inner corner reaches along this one.
                    let reach = -thick * turns[end][1];
                    if beside[end] && gap < reach - 1e-6 {
                        b.notes.push(format!(
                            "The {} in wall {} is narrower by {:.2} m: the wall round the inner corner stands in it",
                            d.word(),
                            k + 1,
                            reach - gap
                        ));
                    }
                }
                stretches.push((from.0, left, [0.0, self.height], [from.1, false], ""));
                stretches.push((left, right, [0.0, d.sill], [true, true], d.word()));
                stretches.push((left, right, [d.sill + d.height, self.height], [true, true], d.word()));
                from = (right, false);
            }
            stretches.push((from.0, length + round, [0.0, self.height], [from.1, free[1]], ""));
            for (a, c, [low, high], ends, opening) in stretches {
                if c - a < 0.01 || high - low < 0.01 {
                    continue;
                }
                // At an inner corner the other wall is as thick as this and fills it.
                let inner = (a == 0.0 && !outer[0] && square[0] && beside[0]) || (c == length && !outer[1] && square[1] && beside[1]);
                let (over, beside) = (low > 0.0, opening.is_empty());
                if beside && inner && c - a <= thick + 1e-6 {
                    continue;
                }
                let name = match (beside, over) {
                    (true, _) => format!("wall {}", k + 1),
                    (_, true) => format!("wall {} over the {opening}", k + 1),
                    _ => format!("wall {} under the {opening}", k + 1),
                };
                let rows = match spread(high - low, size[2]) {
                    Some(rows) => rows,
                    None if beside => return Err(format!("The wall piece is {:.2} m high, the room only {:.2} m", size[2], self.height)),
                    None if over => {
                        b.notes.push(format!("Open over the {opening} of wall {}: a piece is {:.2} m high, {:.2} m are left", k + 1, size[2], high - low));
                        continue;
                    }
                    None => {
                        // Its top is what counts; the rest goes into the ground or the wall below.
                        let deep = size[2] - high;
                        b.notes.push(format!("{name}: the piece is {:.2} m high and reaches {deep:.2} m under the floor", size[2]));
                        vec![-deep]
                    }
                };
                let Some((mut starts, past)) = fill(c - a, long, ends) else {
                    return Err(format!("{name}: {:.2} m between two edges, a piece is {long:.2} m long", c - a));
                };
                if !beside && past > 0.0 {
                    // Beside the opening is wall; past a corner that turns right is the room.
                    let least = if free[0] { f64::MIN } else { -a };
                    let most = if free[1] { f64::MAX } else { length - long - a };
                    if least > most {
                        b.notes.push(format!("Open: {name}, a piece is longer than the wall"));
                        continue;
                    }
                    // Nor may it stand in another opening of this wall.
                    let (bottom, top) = (low + rows[0], low + rows[rows.len() - 1] + size[2]);
                    let stands = |start: f64| {
                        doors.iter().any(|d| {
                            let (left, right) = (length / 2.0 + d.at - d.width / 2.0, length / 2.0 + d.at + d.width / 2.0);
                            let here = (left - a).abs() < 1e-9;
                            let beside = a + start < right - 0.01 && left < a + start + long - 0.01;
                            !here && beside && bottom < d.sill + d.height - 0.01 && d.sill < top - 0.01
                        })
                    };
                    let ways = [-past / 2.0, -past, 0.0].map(|s| s.clamp(least, most));
                    let Some(start) = ways.into_iter().find(|s| !stands(*s)) else {
                        b.notes.push(format!("Open: {name}, a piece would stand in the next opening"));
                        continue;
                    };
                    starts = vec![start];
                }
                if past > 0.01 {
                    b.notes.push(format!(
                        "{name}: a piece is {past:.2} m longer than the stretch and sticks out{}",
                        if beside { " past the corner" } else { " over the walls beside it" }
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

/// Pieces in rows under slanted walls.
struct Rows {
    /// The low corner of each.
    low: Vec<[f64; 2]>,
    /// How far they reach out of the room at most.
    out: f64,
    /// The widest strip beside the stairs no piece fits in.
    open: f64,
    /// The largest part of a piece another one covers.
    over: f64,
}

/// Rows along `axis` of pieces that take `size` in x and y. `None`: one does
/// not fit beside a hole.
fn rows((o, holes): (&[[f64; 2]], &[Rect]), size: [f64; 2], axis: usize) -> Option<Rows> {
    let other = 1 - axis;
    let (long, wide) = (size[axis], size[other]);
    let corner = |along: f64, across: f64| if axis == 0 { [along, across] } else { [across, along] };
    let free = |l: &[f64; 2]| !holes.iter().any(|h| (0..2).all(|a| l[a] < h.1[a] - 1e-6 && h.0[a] + 1e-6 < l[a] + size[a]));
    let out = |l: &[f64; 2]| {
        let all = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(|k| floorplan::outside(o, [l[0] + k[0] * size[0], l[1] + k[1] * size[1]]));
        all.into_iter().fold(0.0, f64::max)
    };
    let mut r = Rows { low: Vec::new(), out: 0.0, open: 0.0, over: 0.0 };
    let mut cuts: Vec<f64> = floorplan::lines(o, axis).into_iter().chain(holes.iter().flat_map(|h| [h.0[other], h.1[other]])).collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    for c in cuts.windows(2) {
        let high = c[1] - c[0];
        let starts = spread(high, wide);
        if let Some(s) = starts.as_ref().filter(|s| s.len() > 1) {
            r.over = r.over.max(1.0 - (s[1] - s[0]) / wide);
        }
        // Where a strip is too narrow for a piece, it goes over an edge of it.
        let across: &[f64] = if starts.is_none() { &[0.0, 1.0, 0.5] } else { &[0.0] };
        for start in starts.unwrap_or_else(|| vec![0.0]) {
            let low = c[0] + start;
            let strip = [low, c[1].min(low + wide)];
            let mut spans: Vec<(f64, f64)> = floorplan::spans(o, strip, axis);
            // Without the holes, which are there from one cut to the next.
            for h in holes.iter().filter(|h| h.0[other] < strip[1] - 1e-6 && strip[0] + 1e-6 < h.1[other]) {
                let beside = |(a, c): (f64, f64)| [(a, c.min(h.0[axis])), (a.max(h.1[axis]), c)].into_iter().filter(|s| s.1 - s.0 > 1e-6);
                spans = spans.into_iter().flat_map(beside).collect();
            }
            for (a, c) in spans {
                let over = c - a - long;
                let along: Vec<Vec<f64>> = spread(c - a, long).map_or_else(|| [0.0, over, over / 2.0].map(|s| vec![s]).into(), |s| vec![s]);
                let places = across.iter().flat_map(|k| along.iter().map(move |s| (low - k * (wide - high), s)));
                let laid = places.map(|(y, s)| s.iter().map(|x| corner(a + x, y)).collect::<Vec<_>>()).filter(|l| l.iter().all(free));
                let far = laid.map(|l| (l.iter().map(out).fold(0.0, f64::max), l));
                let Some((far, l)) = far.min_by(|a, b| a.0.total_cmp(&b.0)) else {
                    let gap = (c - a).min(high);
                    if gap > SLIVER {
                        return None;
                    }
                    r.open = r.open.max(gap);
                    continue;
                };
                r.out = r.out.max(far);
                if l.len() > 1 {
                    r.over = r.over.max(1.0 - geom::dist2(l[0], l[1]) / long);
                }
                r.low.extend(l);
            }
        }
    }
    Some(r)
}

fn too_many(most: usize) -> String {
    format!("It would take more than the {most} objects that still fit in the property; use bigger pieces or a smaller room, or leave the corners open")
}

fn overlap(notes: &mut Vec<String>, name: &str, ways: &[(&Vec<f64>, f64)]) {
    let most = ways.iter().filter(|(s, _)| s.len() > 1).map(|(s, p)| 1.0 - (s[1] - s[0]) / p).fold(0.0, f64::max);
    if most > MUCH {
        notes.push(format!("{name}: the pieces overlap by {:.0} %; surfaces in one place may flicker", most * 100.0));
    }
}

impl Flight {
    /// From the frame of the flight to the room's.
    fn turned(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [x, y] = [[x, y], [-y, x], [-x, -y], [y, -x]][usize::from(self.turns % 4)];
        [self.at[0] + x, self.at[1] + y]
    }

    fn rect(&self, [left, right]: [f64; 2], [from, to]: [f64; 2]) -> Rect {
        let (a, c) = (self.turned([left, from]), self.turned([right, to]));
        ([a[0].min(c[0]), a[1].min(c[1])], [a[0].max(c[0]), a[1].max(c[1])])
    }

    /// The flight up to `height`, under a floor that is `slab` thick.
    fn climb(&self, step: Size, height: f64, slab: f64) -> Result<Climb, String> {
        let [wide, deep, _] = step;
        let n = steps(height, self.rise);
        let up = height / n as f64;
        // Would one knock one's head on the floor above, standing this high?
        let low = |level: usize| level as f64 * up > height - slab - HEAD + 1e-9;
        let half = wide / 2.0;
        let inner = (half - 0.05).max(0.01);
        let before = self.rect([-inner, inner], [-LANDING, 0.0]);
        let first = |levels: std::ops::RangeInclusive<usize>| levels.clone().position(low);
        let mut built;
        let (stands, opens, after);
        if !self.landing {
            built = stairs(step, height, self.length, self.rise, usize::MAX)?;
            let on = self.length / n as f64;
            stands = self.rect([-half, half], [0.0, self.length]);
            let from = first(1..=n).unwrap_or(n - 1) as f64 * on;
            opens = vec![self.rect([-half - BESIDE, half + BESIDE], [from, self.length])];
            after = self.rect([-inner, inner], [self.length, self.length + LANDING]);
        } else {
            // So many steps to the landing, which is one itself, and after it.
            let there = n / 2;
            let back = n.saturating_sub(there + 1);
            let run = self.length - wide;
            if there < 1 || back < 1 || run < 0.3 {
                return Err(format!("Stairs with a landing must be longer than {:.2} m and have three steps", wide + 0.3));
            }
            let on = run / there as f64;
            // The notes are those of a straight one with steps like these.
            built = stairs(step, height, on * n as f64, self.rise, usize::MAX)?;
            built.pieces.truncate(there);
            let level = (there + 1) as f64 * up;
            for y in spread(wide, deep).unwrap_or_else(|| vec![0.0]) {
                for x in [0.0, wide] {
                    built.pieces.push(Piece::plain(Part::Step, [x, run + y + deep / 2.0, level - step[2] / 2.0], 0.0));
                }
            }
            for k in 0..back {
                let top = level + (k + 1) as f64 * up;
                built.pieces.push(Piece::plain(Part::Step, [wide, run - k as f64 * on - deep / 2.0, top - step[2] / 2.0], 180.0));
            }
            let end = run - back as f64 * on;
            stands = self.rect([-half, half + wide], [0.0, self.length]);
            let mut open = Vec::new();
            if let Some(k) = first(1..=there) {
                open.push(self.rect([-half - BESIDE, half + BESIDE], [k as f64 * on, run]));
            }
            if low(there + 1) {
                open.push(self.rect([-half - BESIDE, half + wide + BESIDE], [run, self.length]));
            }
            let k = first(there + 2..=n).unwrap_or(back - 1);
            open.push(self.rect([half - BESIDE, half + wide + BESIDE], [end, run - k as f64 * on]));
            opens = open;
            after = self.rect([wide - inner, wide + inner], [end - LANDING, end]);
        }
        for p in &mut built.pieces {
            let [x, y] = self.turned([p.middle[0], p.middle[1]]);
            (p.middle[0], p.middle[1]) = (x, y);
            p.heading = geom::wrap_heading(p.heading + 90.0 * f64::from(self.turns % 4));
        }
        Ok(Climb { stands, opens, before, after, built })
    }
}

fn steps(height: f64, rise: f64) -> usize {
    (height / rise - 1e-6).ceil().max(1.0) as usize
}

/// Straight stairs up into the room's y: from the ground to `height`, over
/// `length` metres, of the piece `size` on as many steps as `rise` asks for.
pub fn stairs(size: Size, height: f64, length: f64, rise: f64, most: usize) -> Result<Built, String> {
    let sound = |x: f64, low: f64, high: f64| x.is_finite() && (low..=high).contains(&x);
    if !sound(height, 0.1, 30.0) || !sound(length, 0.1, 100.0) || !sound(rise, 0.05, 1.0) || size.iter().any(|x| !sound(*x, 0.005, 100.0)) {
        return Err("Stairs are 0.1 to 30 m high and up to 100 m long, with steps of 0.05 to 1 m".into());
    }
    let n = steps(height, rise);
    if n > most {
        return Err(too_many(most));
    }
    let (up, on) = (height / n as f64, length / n as f64);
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
    b.pieces = (1..=n)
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
            corners: false,
            without: vec![],
            leaf: None,
            right: false,
            pane: None,
            storeys: 1,
            flight: None,
            step: None,
        }
    }

    #[test]
    fn two_rooms_share_a_wall() {
        // The other one is on the right of wall 2, without its wall 4.
        let a = Plan { doorways: vec![Doorway::door(1, 0.0, 1.0, 3.0)], ..plan() };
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
                let p = Plan { doorways: vec![Doorway::door(wall, 0.3, 1.0, 2.1)], wall: Some([0.5, 0.2, 0.7]), leaf: Some(size), right, ..plan() };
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
            doorways: vec![Doorway::door(0, 0.0, width, height)],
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
        p.doorways = vec![Doorway::door(0, 0.0, 1.0, 2.1), Doorway::door(1, 0.0, 1.0, 2.1)];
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
                    let open =
                        p.doorways.iter().any(|d| d.wall == k && (t - l / 2.0 - d.at).abs() < d.width / 2.0 - 0.01 && z > d.sill && z < d.sill + d.height);
                    let hit = walls.iter().any(|w| covers(w, wall, at(t, thin / 2.0, z)));
                    assert_eq!(hit, !open, "wall {k} at {t:.2}, {z:.2}");
                    let inside = at(t.clamp(0.1, l - 0.1), -0.05, z);
                    assert!(!walls.iter().any(|w| covers(w, wall, inside)), "wall {k} reaches in at {t:.2}");
                }
            }
        }
        let ground = p.ground();
        if floorplan::slanted(&ground) {
            for (i, j) in (0..150).flat_map(|i| (0..150).map(move |j| (i, j))) {
                let at = [-11.97 + i as f64 * 0.16, -11.96 + j as f64 * 0.16, -0.01];
                let on = floorplan::holds(&ground, [at[0], at[1]]);
                assert!(!on || b.pieces.iter().any(|x| x.part == Part::Floor && covers(x, p.floor.unwrap(), at)), "no floor at {at:?}");
            }
            return;
        }
        for (low, high) in floorplan::areas(&ground, &[], 0) {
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
        p.doorways = vec![Doorway::door(0, 0.5, 1.1, 2.1), Doorway::door(5, -1.0, 1.0, 2.0), Doorway::door(5, 1.5, 1.0, 2.0)];
        closed(&p, &p.build(256).unwrap());
    }

    #[test]
    fn a_piece_too_long_reaches_out_of_the_room_and_never_into_it() {
        let mut p = plan();
        p.doorways = vec![Doorway::door(0, 0.0, 1.0, 3.0)];
        let b = p.build(256).unwrap();
        assert!(b.notes.iter().any(|n| n.contains("sticks out past the corner")), "{:?}", b.notes);
        closed(&p, &b);
        // Between two doorways there is nowhere to go.
        p.doorways = vec![Doorway::door(0, -1.0, 1.0, 2.0), Doorway::door(0, 1.0, 1.0, 2.0)];
        assert!(p.build(256).unwrap_err().contains("between two edges"));
    }

    #[test]
    fn what_is_over_a_doorway_stays_out_of_the_room_at_an_inner_corner() {
        // Wall 3 ends at no outer corner on its right.
        let mut p = Plan { form: Form::Corner([2.0, 2.0]), width: 6.0, depth: 6.0, wall: Some([2.0, 0.2, 0.5]), floor: Some([2.0, 2.0, 0.1]), ..plan() };
        p.doorways = vec![Doorway::door(3, -0.3, 1.0, 2.0)];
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
        no(&|p| p.doorways = vec![Doorway::door(0, 1.8, 1.0, 2.0)], "does not fit");
        no(&|p| p.doorways = vec![Doorway::door(4, 0.0, 1.0, 2.0)], "no wall 5");
        no(&|p| p.floor = Some([0.1, 0.1, 0.1]), "more than the 256");
        // Nothing over a doorway is a note: the way in is still there.
        let mut p = plan();
        p.doorways = vec![Doorway::door(1, 1.0, 1.0, 2.1)];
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

    #[test]
    fn windows_have_wall_under_and_over_them() {
        let mut p = Plan { width: 6.0, wall: Some([0.5, 0.2, 0.5]), pane: Some([0.75, 0.05, 1.0]), leaf: Some([0.98, 0.05, 2.0]), ..plan() };
        p.doorways = vec![Doorway::window(0, -0.25, 1.5, 1.0, 1.0), Doorway::door(0, 2.0, 1.0, 2.0), Doorway::window(1, -1.0, 1.5, 1.0, 1.0)];
        let b = p.build(600).unwrap();
        assert!(b.notes.is_empty(), "{:?}", b.notes);
        closed(&p, &b);
        // Two panes fill each window, and only the doorway has a door.
        let panes: Vec<_> = b.pieces.iter().filter(|x| x.part == Part::Pane).collect();
        assert_eq!((panes.len(), b.pieces.iter().filter(|x| x.part == Part::Leaf).count()), (4, 1));
        for (x, y) in [(-0.95, -0.1), (-0.25, -0.1), (0.45, -0.1), (3.1, 1.3), (3.1, 2.7)] {
            assert!(panes.iter().any(|q| covers(q, [0.75, 0.05, 1.0], [x, y, 1.5])), "no pane at {x}, {y}");
        }
        assert!(panes.iter().all(|q| q.middle[2] == 1.5));
        let no = |change: &dyn Fn(&mut Plan), part: &str| {
            let mut q = p.clone();
            change(&mut q);
            let why = q.build(600).unwrap_err();
            assert!(why.contains(part), "{why}");
        };
        no(&|q| q.pane = Some([1.8, 0.05, 1.0]), "Window 1 is only 1.50");
        no(&|q| q.doorways[0].sill = 2.5, "Window 1 is higher than the room");
        no(&|q| q.doorways[0].sill = f64::NAN, "higher than the room");
        no(&|q| q.doorways[0].at = 1.0, "overlaps");
        // On different storeys two may have the same place.
        let mut q = Plan { storeys: 2, ..p.clone() };
        q.doorways[0] = Doorway { storey: Some(1), at: 2.0, ..q.doorways[0] };
        q.build(2000).unwrap();
        // A pane that is too small leaves a gap, which is said.
        let b = Plan { pane: Some([1.2, 0.05, 1.0]), ..p }.build(600).unwrap();
        assert!(b.notes.iter().any(|n| n.contains("0.30 m stay open beside its piece")), "{:?}", b.notes);
    }

    #[test]
    fn a_wall_piece_as_high_as_the_room_is_sunk_under_a_window() {
        let wall: Size = [2.0, 0.2, 3.0];
        let mut p = Plan { doorways: vec![Doorway::window(1, 0.0, 2.0, 2.0, 1.0)], ..plan() };
        let b = p.build(256).unwrap();
        assert!(b.notes.iter().any(|n| n.contains("wall 2 under the window") && n.contains("2.00 m under the floor")), "{:?}", b.notes);
        closed(&p, &b);
        // Longer than the window and next to a doorway, it goes to the other side.
        p.doorways = vec![Doorway::window(1, -1.0, 1.0, 2.0, 1.0), Doorway::door(1, 0.0, 1.0, 3.0)];
        closed(&p, &p.build(256).unwrap());
        // Between two doorways there is none, and it closes neither.
        p.doorways.push(Doorway::door(1, -2.0, 1.0, 3.0));
        let b = p.build(256).unwrap();
        assert!(b.notes.iter().any(|n| n.contains("next opening")), "{:?}", b.notes);
        for y in [0.6, 1.0, 1.4, 2.6, 3.0, 3.4] {
            assert!(!b.pieces.iter().any(|x| x.part == Part::Wall && covers(x, wall, [2.1, y, 0.5])), "a doorway is closed at {y}");
        }
    }

    #[test]
    fn rooms_of_any_shape_are_closed() {
        // A bay at the back, a niche on the right, a porch at the front.
        let mut o = floorplan::bay(&floorplan::bay(&floorplan::bay(&plan().outline(), 2, 1.5), 1, -1.0), 0, 1.0);
        for turn in 0..2 {
            let p = Plan { form: Form::Own(o.clone()), wall: Some([0.5, 0.2, 1.0]), floor: Some([1.0, 1.0, 0.1]), ..plan() };
            let b = p.build(1000).unwrap();
            closed(&p, &b);
            for x in b.pieces.iter().filter(|x| x.part == Part::Floor) {
                for c in geom::rect_corners([x.middle[0], x.middle[1]], [0.99, 0.99], x.heading) {
                    assert!(floorplan::holds(&o, c), "turn {turn}: floor outside at {c:?}");
                }
            }
            let open = Plan { doorways: vec![Doorway::door(2, 0.0, 0.9, 2.0), Doorway::window(7, 0.0, 0.5, 1.0, 1.0)], ..p };
            closed(&open, &open.build(1000).unwrap());
            o = o.iter().map(|q| [-q[1], q[0]]).collect();
        }
        let bad = Plan { form: Form::Own(vec![[0.0, 0.0], [3.0, 0.0], [0.0, 1.0], [-1.0, 1.0]]), ..plan() };
        assert!(bad.build(256).unwrap_err().contains("sharper than 45"));
    }

    #[test]
    fn one_walks_up_through_all_storeys() {
        let (step, wall, floor, ceiling): (Size, Size, Size, Size) = ([1.0, 0.4, 0.3], [0.5, 0.2, 0.5], [0.5, 0.5, 0.2], [1.0, 1.0, 0.1]);
        for (turns, at) in [(0, [-1.8, 0.8]), (1, [2.2, 2.0]), (2, [1.8, 5.2]), (3, [-2.2, 4.0])] {
            let flight = Flight { at, turns, length: 4.0, rise: 0.2, landing: false };
            let p = Plan {
                width: 6.0,
                storeys: 3,
                flight: Some(flight),
                step: Some(step),
                wall: Some(wall),
                floor: Some(floor),
                ceiling: Some(ceiling),
                doorways: vec![Doorway::door(0, 2.0, 1.0, 2.0), Doorway::window(0, 0.0, 1.0, 1.0, 1.0)],
                ..plan()
            };
            let b = p.build(5000).unwrap();
            assert!(b.notes.iter().all(|n| n.contains("overlap")), "{:?}", b.notes);
            let size = |x: &Piece| match x.part {
                Part::Wall => wall,
                Part::Floor => floor,
                Part::Ceiling => ceiling,
                _ => step,
            };
            let there = |at: [f64; 3]| b.pieces.iter().any(|x| covers(x, size(x), at));
            for storey in 0..2 {
                let z = storey as f64 * 3.0;
                for k in 0..80 {
                    let along = k as f64 * 0.05 + 0.025;
                    let foot = z + ((along / (4.0 / 15.0)).floor() + 1.0) * 0.2;
                    for side in [-0.45, 0.0, 0.45] {
                        let [x, y] = flight.turned([side, along]);
                        assert!(there([x, y, foot - 0.01]), "turn {turns}, storey {storey}: no step at {along:.2}");
                        for head in 1..20 {
                            assert!(!there([x, y, foot + head as f64 * 0.1]), "turn {turns}, storey {storey}: the head knocks at {along:.2}");
                        }
                    }
                }
                // Off the last step there is floor, and beside the opening too.
                for q in [[0.0, 4.2], [0.7, 3.0], [-0.7, 3.0]] {
                    let [x, y] = flight.turned(q);
                    assert!(there([x, y, z + 2.95]), "turn {turns}: no floor at {q:?}");
                }
            }
            // The doorway is below only, the window everywhere, one ceiling on top.
            assert!(!there([2.0, -0.1, 1.0]) && there([2.0, -0.1, 4.0]) && there([2.0, -0.1, 7.0]));
            assert!((0..3).all(|s| !there([0.0, -0.1, 1.5 + 3.0 * s as f64])));
            assert_eq!(b.pieces.iter().filter(|x| x.part == Part::Ceiling).count(), 36);
        }
    }

    #[test]
    fn storeys_that_cannot_be_are_refused() {
        let p = Plan { storeys: 2, floor: Some([0.5, 0.5, 0.2]), ..plan() };
        assert!(p.build(2000).unwrap().notes.iter().any(|n| n.starts_with("No stairs")));
        let with = Plan { flight: Some(Flight { at: [0.0, 0.8], turns: 0, length: 4.0, rise: 0.2, landing: false }), step: Some([1.0, 0.4, 0.3]), ..p };
        with.build(2000).unwrap();
        let no = |change: &dyn Fn(&mut Plan), part: &str| {
            let mut q = with.clone();
            change(&mut q);
            let why = q.build(2000).unwrap_err();
            assert!(why.contains(part), "{why}");
        };
        no(&|q| q.floor = None, "storeys above stand on it");
        no(&|q| q.storeys = 0, "1 to 10");
        no(&|q| q.storeys = 11, "1 to 10");
        no(&|q| q.step = None, "piece for the steps");
        no(&|q| q.flight.as_mut().unwrap().length = 5.5, "do not fit into the room");
        no(&|q| q.flight.as_mut().unwrap().at = [f64::NAN, 0.0], "Stairs are");
        no(&|q| q.flight.as_mut().unwrap().at[0] = 1.6, "do not fit into the room");
        assert!(with.build(150).unwrap_err().contains("more than the 150"));
        // Floor pieces of a metre have no place behind the stairs, but through the wall.
        let big = Plan { floor: Some([1.0, 1.0, 0.2]), flight: Some(Flight { at: [-1.45, 1.4], ..with.flight.unwrap() }), ..with.clone() };
        let b = big.build(2000).unwrap();
        assert!(b.notes.iter().any(|n| n.contains("0.40 m out through the wall")), "{:?}", b.notes);
        let floor = |x: f64, y: f64| b.pieces.iter().any(|p| p.part == Part::Floor && covers(p, [1.0, 1.0, 0.2], [x, y, 2.9]));
        assert!((0..40).all(|k| floor(-1.975 + k as f64 * 0.1, 5.7)) && !floor(-1.45, 5.0));
        // Too little room to step off is told, not refused.
        let tight = Plan { flight: Some(Flight { at: [0.0, 1.8], ..with.flight.unwrap() }), ..with };
        assert!(tight.build(2000).unwrap().notes.iter().any(|n| n.contains("after the last step")));
    }

    #[test]
    fn openings_stay_where_they_are_when_the_walls_move() {
        let mut p = plan();
        p.doorways = vec![Doorway::door(0, -1.2, 1.0, 2.1), Doorway::window(1, 2.0, 1.0, 1.0, 1.0), Doorway::door(2, 0.0, 1.0, 2.1)];
        p.without = vec![3];
        let middle = |p: &Plan, n: usize| p.edges(&p.doorways[n]).map(|[a, b]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]).unwrap();
        let near = |a: [f64; 2], b: [f64; 2]| assert!(geom::dist2(a, b) < 1e-9, "{a:?} is not {b:?}");
        // The back wall goes out: its own door with it, the others stay.
        let q = p.pushed(2, 2.0).unwrap();
        near(middle(&q, 0), middle(&p, 0));
        near(middle(&q, 1), middle(&p, 1));
        near(middle(&q, 2), [0.0, 8.0]);
        // In so far that the window has to move, and then that it has no place.
        assert!((p.pushed(2, -1.0).unwrap().doorways[1].at - 2.0).abs() < 1e-9);
        assert!(p.pushed(2, -5.5).unwrap_err().contains("Window 2 is in the way"));
        assert!(p.pushed(9, 1.0).is_err() && p.pushed(2, -6.5).is_err() && p.pushed(0, f64::NAN).is_err());
        // A bay at the back takes the door that was in the middle of it.
        let q = p.with_bay(2, 1.0).unwrap();
        near(middle(&q, 2), [0.0, 7.0]);
        assert_eq!((q.doorways[2].wall, q.doorways[0].wall, q.without.clone()), (4, 0, vec![7]));
        // Pushed back to almost nothing it is the old wall again.
        let back = q.pushed(4, -0.9).unwrap().straightened(0.2);
        assert_eq!((back.outline().len(), back.doorways[2].wall, back.without.clone()), (4, 2, vec![3]));
        near(middle(&back, 2), [0.0, 6.0]);
        // A wall that is left out stays left out in all its parts.
        assert_eq!(p.with_bay(3, 1.0).unwrap().without, [3, 4, 5, 6, 7]);
    }

    #[test]
    fn outer_corners_are_closed_when_asked_for() {
        let wall: Size = [1.0, 0.2, 1.0];
        for form in [Form::Rectangle, Form::Corner([2.0, 2.0]), Form::Own(floorplan::bay(&plan().outline(), 1, -1.0))] {
            let p = Plan { form, wall: Some(wall), corners: true, ..plan() };
            let b = p.build(1000).unwrap();
            closed(&p, &b);
            let o = p.outline();
            let n = o.len();
            for k in 0..n {
                let dir = |a: [f64; 2], c: [f64; 2]| [0, 1].map(|i| (c[i] - a[i]) / geom::dist2(a, c));
                let (a, c) = (dir(o[(k + n - 1) % n], o[k]), dir(o[k], o[(k + 1) % n]));
                // Outside both walls that meet there.
                let at = [o[k][0] + (a[1] + c[1]) * 0.1, o[k][1] - (a[0] + c[0]) * 0.1, 1.5];
                assert!(b.pieces.iter().any(|x| x.part == Part::Wall && covers(x, wall, at)), "a notch at corner {k}");
            }
            // Without it there is one.
            let b = Plan { corners: false, ..p }.build(1000).unwrap();
            assert!(!b.pieces.iter().any(|x| x.part == Part::Wall && covers(x, wall, [-2.1, -0.1, 1.5])));
        }
    }

    #[test]
    fn stairs_with_a_landing_come_back_beside_themselves() {
        let (step, wall, floor): (Size, Size, Size) = ([1.0, 0.4, 0.3], [0.5, 0.2, 0.5], [0.5, 0.5, 0.2]);
        for (turns, at) in [(0, [-2.45, 1.0]), (1, [2.0, 0.55]), (2, [2.45, 5.0]), (3, [-2.0, 5.45])] {
            let flight = Flight { at, turns, length: 3.8, rise: 0.2, landing: true };
            let p = Plan { width: 6.0, storeys: 3, flight: Some(flight), step: Some(step), wall: Some(wall), floor: Some(floor), ..plan() };
            let b = p.build(5000).unwrap();
            assert!(b.notes.iter().all(|n| n.contains("overlap")), "turn {turns}: {:?}", b.notes);
            let size = |x: &Piece| match x.part {
                Part::Wall => wall,
                Part::Floor => floor,
                _ => step,
            };
            let there = |q: [f64; 2], z: f64| {
                let [x, y] = flight.turned(q);
                b.pieces.iter().any(|p| covers(p, size(p), [x, y, z]))
            };
            // 15 steps: 7 up, the landing, 7 back; each 0.4 m deep.
            let mut way = Vec::new();
            for k in 0..56 {
                let along = k as f64 * 0.05 + 0.025;
                let level = (along / 0.4).floor() + 1.0;
                way.push(([0.0, along], level * 0.2));
                way.push(([1.0, 2.8 - along], (level + 8.0) * 0.2));
            }
            for (x, y) in [(-0.4, 2.85), (0.5, 3.3), (1.4, 3.75)] {
                way.push(([x, y], 1.6));
            }
            for storey in 0..2 {
                let z = storey as f64 * 3.0;
                for ([x, y], foot) in &way {
                    for side in if *y < 2.8 { vec![-0.45, 0.0, 0.45] } else { vec![0.0] } {
                        let q = [x + side, *y];
                        assert!(there(q, z + foot - 0.01), "turn {turns}, storey {storey}: nothing to stand on at {q:?}");
                        for head in 1..20 {
                            assert!(!there(q, z + foot + head as f64 * 0.1), "turn {turns}, storey {storey}: the head knocks at {q:?}");
                        }
                    }
                }
                // Off the last step, and from there to where the next flight begins.
                for x in [1.0, 0.5, 0.0] {
                    assert!(there([x, -0.3], z + 2.95), "turn {turns}: no floor before the stairs at {x}");
                }
            }
        }
        let short = Plan { storeys: 2, flight: Some(Flight { at: [0.0, 1.0], turns: 0, length: 1.2, rise: 0.2, landing: true }), step: Some(step), ..plan() };
        assert!(short.build(5000).unwrap_err().contains("with a landing must be longer than 1.30 m"));
    }

    /// Shapes with walls that are not along x or y.
    fn slants() -> Vec<Corners> {
        let square = vec![[-3.0, 0.0], [3.0, 0.0], [3.0, 6.0], [-3.0, 6.0]];
        let mut round = square.clone();
        for c in [3, 2, 1, 0] {
            round = floorplan::rounded(&round, c, 2.5, 6).unwrap();
        }
        vec![
            floorplan::rounded(&square, 2, 2.0, 1).unwrap(),
            floorplan::rounded(&floorplan::bay(&square, 1, -1.5), 2, 0.6, 3).unwrap(),
            round,
            // A bay window, and corners of 63 and 117 degrees.
            vec![[-3.0, 0.0], [-1.5, 0.0], [-0.8, -0.7], [0.8, -0.7], [1.5, 0.0], [3.0, 0.0], [6.0, 6.0], [-3.0, 6.0]],
            // Turned as a whole, and one of 45 degrees.
            square.iter().map(|p| geom::rotate(*p, 30.0)).collect(),
            vec![[-3.0, 0.0], [6.0, 0.0], [0.0, 6.0], [-3.0, 6.0]],
        ]
    }

    #[test]
    fn slanted_and_round_walls_are_closed_and_have_a_floor() {
        for (n, o) in slants().into_iter().enumerate() {
            floorplan::check(&o).unwrap();
            for (wall, floor) in [([1.0, 0.2, 1.0], [1.0, 1.0, 0.1]), ([0.5, 0.15, 3.0], [0.8, 1.4, 0.1])] {
                for corners in [false, true] {
                    let p = Plan { form: Form::Own(o.clone()), wall: Some(wall), floor: Some(floor), corners, ..plan() };
                    let b = p.build(5000).unwrap_or_else(|e| panic!("shape {n}: {e}"));
                    closed(&p, &b);
                    for k in (0..o.len()).filter(|k| corners && floorplan::turn(&o, *k)[1] > 1e-6) {
                        let (a, c) = (o[k], o[(k + 1) % o.len()]);
                        let ([cos, sin], l) = (floorplan::turn(&o, k), geom::dist2(a, c));
                        // Away from the corner, half way between the two walls.
                        let out = geom::rotate([(c[1] - a[1]) / l, (a[0] - c[0]) / l], sin.atan2(cos).to_degrees() / 2.0);
                        for far in 1..10 {
                            let r = wall[1] * far as f64 / 10.0;
                            let at = [c[0] + out[0] * r, c[1] + out[1] * r, 1.5];
                            assert!(b.pieces.iter().any(|x| x.part == Part::Wall && covers(x, wall, at)), "shape {n}: a notch at corner {k}, {r:.2} m out");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn openings_stay_when_a_corner_is_cut_added_or_moved() {
        let p = Plan { form: Form::Own(plan().outline()), doorways: vec![Doorway::door(0, -1.0, 1.0, 2.1), Doorway::window(1, 0.5, 1.0, 1.0, 1.0)], ..plan() };
        let places = |p: &Plan| p.doorways.iter().flat_map(|d| p.edges(d).unwrap()).collect::<Vec<_>>();
        let same = |a: &Plan, b: &Plan| places(a).iter().zip(places(b)).all(|(a, b)| geom::dist2(*a, b) < 1e-9);
        let cut = p.rounded(0, 1.0, 3).unwrap();
        assert!(cut.outline().len() == 7 && cut.doorways[1].wall == 4 && same(&p, &cut), "{cut:?}");
        let last = p.rounded(3, 0.4, 2).unwrap();
        assert!(last.doorways[1].wall == 1 && same(&p, &last), "{last:?}");
        let out = p.split(2).unwrap().with_corner(3, [0.0, 7.0]).unwrap();
        assert!(same(&p, &out) && out.outline().len() == 5);
        let back = out.joined(3).unwrap();
        assert!(same(&p, &back) && back.outline() == plan().outline());
        assert_eq!(p.split(0).unwrap().doorways[0].wall, 0);
        assert!(p.rounded(0, 3.2, 1).unwrap_err().contains("in the way"));
        assert!(p.with_corner(2, [-3.0, 1.0]).is_err());
        for p in [cut, last, out] {
            let p = Plan { wall: Some([0.5, 0.2, 0.5]), corners: true, ..p };
            closed(&p, &p.build(5000).unwrap());
        }
    }

    #[test]
    fn a_house_with_a_round_corner_has_stairs() {
        let o = floorplan::rounded(&[[-3.0, 0.0], [3.0, 0.0], [3.0, 6.0], [-3.0, 6.0]], 2, 2.0, 4).unwrap();
        let flight = Flight { at: [-2.45, 1.0], turns: 0, length: 4.0, rise: 0.2, landing: false };
        let floor = [0.5, 0.5, 0.2];
        let p = Plan {
            form: Form::Own(o.clone()),
            storeys: 2,
            flight: Some(flight),
            step: Some([1.0, 0.4, 0.3]),
            floor: Some(floor),
            wall: Some([0.5, 0.2, 0.5]),
            ..plan()
        };
        let b = p.build(5000).unwrap();
        let open = p.climb().unwrap().unwrap().opens;
        for (i, j) in (0..60).flat_map(|i| (0..60).map(move |j| (i, j))) {
            let at = [-2.96 + i as f64 * 0.1, 0.03 + j as f64 * 0.1, 2.95];
            let gap = open.iter().any(|(l, h)| (0..2).all(|a| l[a] + 0.01 < at[a] && at[a] < h[a] - 0.01));
            let there = b.pieces.iter().any(|x| x.part == Part::Floor && covers(x, floor, at));
            assert!(!(gap && there), "the way up is closed at {at:?}");
            assert!(gap || there || !floorplan::holds(&o, [at[0], at[1]]), "no floor at {at:?}");
        }
        // Through the round corner they do not go.
        let p = Plan { flight: Some(Flight { at: [2.4, 1.5], ..flight }), ..p };
        assert!(p.build(5000).unwrap_err().contains("do not fit"));
    }
}

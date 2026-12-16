//! The outline of a room as the user draws it. Its corners are between 45 and
//! 270 degrees wide, seen from the room; a round wall is many short ones.
//! Corners go against the clock, so the room is on the left of every wall;
//! wall `k` runs from corner `k` to the next one.

use crate::geom;

pub type Corners = Vec<[f64; 2]>;
/// `(low, high)`
pub type Rect = ([f64; 2], [f64; 2]);

/// Nearer than this is the same.
const SAME: f64 = 1e-6;
/// A shorter wall cannot be built or grabbed.
pub const SHORTEST: f64 = 0.1;
pub const MOST_CORNERS: usize = 40;
const LARGEST: f64 = 100.0;

fn wall(o: &[[f64; 2]], k: usize) -> [[f64; 2]; 2] {
    [o[k], o[(k + 1) % o.len()]]
}

/// The way of wall `k`, one metre long.
fn way(o: &[[f64; 2]], k: usize) -> [f64; 2] {
    let [a, c] = wall(o, k);
    let l = geom::dist2(a, c).max(SAME);
    [(c[0] - a[0]) / l, (c[1] - a[1]) / l]
}

/// The cosine and the sine of the turn from wall `k` to the next one; the sine
/// is above zero where it turns left, into the room.
pub fn turn(o: &[[f64; 2]], k: usize) -> [f64; 2] {
    let (a, b) = (way(o, k), way(o, (k + 1) % o.len()));
    [a[0] * b[0] + a[1] * b[1], a[0] * b[1] - a[1] * b[0]]
}

/// Whether any wall is slanted.
pub fn slanted(o: &[[f64; 2]]) -> bool {
    (0..o.len()).map(|k| wall(o, k)).any(|[a, c]| (c[0] - a[0]).abs().min((c[1] - a[1]).abs()) > SAME)
}

/// The point between `a` and `c` that is nearest to `p`.
pub fn nearest(p: [f64; 2], [a, c]: [[f64; 2]; 2]) -> [f64; 2] {
    let (x, y) = (c[0] - a[0], c[1] - a[1]);
    let t = (((p[0] - a[0]) * x + (p[1] - a[1]) * y) / (x * x + y * y).max(SAME * SAME)).clamp(0.0, 1.0);
    [a[0] + x * t, a[1] + y * t]
}

fn off(p: [f64; 2], wall: [[f64; 2]; 2]) -> f64 {
    geom::dist2(p, nearest(p, wall))
}

/// How far `p` is out of the room.
pub fn outside(o: &[[f64; 2]], p: [f64; 2]) -> f64 {
    if holds(o, p) {
        return 0.0;
    }
    (0..o.len()).map(|k| off(p, wall(o, k))).fold(f64::MAX, f64::min)
}

/// Whether two walls cross or touch.
fn meet(p: [[f64; 2]; 2], q: [[f64; 2]; 2]) -> bool {
    let side = |[a, c]: [[f64; 2]; 2], p: [f64; 2]| (c[0] - a[0]) * (p[1] - a[1]) - (c[1] - a[1]) * (p[0] - a[0]);
    let across = |p: [[f64; 2]; 2], q: [[f64; 2]; 2]| side(p, q[0]) * side(p, q[1]) < 0.0;
    across(p, q) && across(q, p) || p.iter().any(|x| off(*x, q) < SAME) || q.iter().any(|x| off(*x, p) < SAME)
}

/// Square metres; below zero when the corners go with the clock.
pub fn area(o: &[[f64; 2]]) -> f64 {
    (0..o.len()).map(|k| wall(o, k)).map(|[a, c]| a[0] * c[1] - c[0] * a[1]).sum::<f64>() / 2.0
}

/// Whether a room can have this outline; if not, why.
pub fn check(o: &[[f64; 2]]) -> Result<(), String> {
    if !(4..=MOST_CORNERS).contains(&o.len()) {
        return Err(format!("A room has 4 to {MOST_CORNERS} walls"));
    }
    if o.iter().flatten().any(|x| !x.is_finite()) {
        return Err("The shape of the room is not known".into());
    }
    for axis in 0..2 {
        let (low, high) = o.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[axis]), h.max(p[axis])));
        if high - low > LARGEST {
            return Err(format!("A room is at most {LARGEST:.0} m wide and deep"));
        }
    }
    for k in 0..o.len() {
        let [a, c] = wall(o, k);
        if geom::dist2(a, c) < SHORTEST - SAME {
            return Err(format!("Wall {} is shorter than {SHORTEST} m", k + 1));
        }
    }
    for k in 0..o.len() {
        // A sharper corner has no place for the walls round it, and past a
        // wall that turns back farther they would stand in the room.
        let ([cos, sin], next) = (turn(o, k), (k + 1) % o.len() + 1);
        if sin > 0.0 && cos < -std::f64::consts::FRAC_1_SQRT_2 - SAME {
            return Err(format!("The corner between walls {} and {next} is sharper than 45°", k + 1));
        }
        if sin <= 0.0 && cos < -SAME {
            return Err(format!("The corner between walls {} and {next} is wider than 270°", k + 1));
        }
    }
    for k in 0..o.len() {
        for j in k + 2..o.len() {
            if k == 0 && j == o.len() - 1 {
                continue;
            }
            if meet(wall(o, k), wall(o, j)) {
                return Err(format!("Walls {} and {} run into each other", k + 1, j + 1));
            }
        }
    }
    if area(o) <= 0.0 {
        return Err("The walls go round the wrong way".into());
    }
    Ok(())
}

pub fn holds(o: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    for k in 0..o.len() {
        let [a, c] = wall(o, k);
        if (a[1] > p[1]) != (c[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (c[1] - a[1]) * (c[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// Wall `k` this much farther out; the walls beside it get longer or shorter.
pub fn push(o: &[[f64; 2]], k: usize, out: f64) -> Corners {
    let ([x, y], n) = (way(o, k), o.len());
    let mut new = o.to_vec();
    for (c, beside) in [(k, (k + n - 1) % n), ((k + 1) % n, (k + 1) % n)] {
        // Along the wall beside it, unless that one goes nearly the same way.
        let m = way(o, beside);
        let by = m[0] * y - m[1] * x;
        let [p, q] = if by.abs() < 0.1 { [y * out, -x * out] } else { [m[0] * out / by, m[1] * out / by] };
        new[c] = [o[c][0] + p, o[c][1] + q];
    }
    new
}

/// A new corner in the middle of wall `k`. Walls after it count one more.
pub fn split(o: &[[f64; 2]], k: usize) -> Corners {
    let [a, c] = wall(o, k);
    let mut new = o.to_vec();
    new.insert(k + 1, [0, 1].map(|i| (a[i] + c[i]) / 2.0));
    new
}

/// Without corner `c`: the wall before it goes on to the next corner. Also the
/// number every old wall has then.
pub fn joined(o: &[[f64; 2]], c: usize) -> (Corners, Vec<usize>) {
    let n = o.len();
    let mut new = o.to_vec();
    if c == 0 {
        // The front wall stays the first one.
        new[0] = o[n - 1];
        new.pop();
        return (new, (0..n).map(|w| w % (n - 1)).collect());
    }
    new.remove(c);
    (new, (0..n).map(|w| if w < c { w } else { w - 1 }).collect())
}

/// Corner `c` cut off `by` metres before and after it, by one wall or by an
/// arc of `parts`. They come after the wall that ends there, or last when that
/// is the last one.
pub fn rounded(o: &[[f64; 2]], c: usize, by: f64, parts: usize) -> Result<Corners, String> {
    let n = o.len();
    let before = (c + n - 1) % n;
    let [cos, sin] = turn(o, before);
    let angle = sin.atan2(cos);
    if angle.abs() < 0.05 {
        return Err("There is no corner: the walls go the same way".into());
    }
    for w in [before, c] {
        let [a, e] = wall(o, w);
        if geom::dist2(a, e) < by + SHORTEST - SAME {
            return Err(format!("Wall {} is too short to cut {by:.2} m off it", w + 1));
        }
    }
    let ([x, y], [p, q]) = (way(o, before), way(o, c));
    let (from, to) = ([o[c][0] - x * by, o[c][1] - y * by], [o[c][0] + p * by, o[c][1] + q * by]);
    // Both walls touch the circle.
    let r = by / (angle / 2.0).tan();
    let middle = [from[0] - y * r, from[1] + x * r];
    let mut arc: Corners = (0..parts)
        .map(|k| {
            let [x, y] = geom::rotate([from[0] - middle[0], from[1] - middle[1]], (angle * k as f64 / parts as f64).to_degrees());
            [middle[0] + x, middle[1] + y]
        })
        .collect();
    let mut new = o.to_vec();
    new[c] = to;
    if c > 0 {
        arc.extend(new.split_off(c));
    }
    new.extend(arc);
    Ok(new)
}

/// How far `p` is out of wall `k`.
pub fn out_of(o: &[[f64; 2]], k: usize, p: [f64; 2]) -> f64 {
    let ([x, y], a) = (way(o, k), o[k]);
    (p[0] - a[0]) * y - (p[1] - a[1]) * x
}

/// The middle third of wall `k` goes `out` metres out, or in when negative.
/// Wall `k` becomes five.
pub fn bay(o: &[[f64; 2]], k: usize, out: f64) -> Corners {
    let ([a, c], [x, y]) = (wall(o, k), way(o, k));
    let long = geom::dist2(a, c);
    let third = geom::snap(long / 3.0, 0.05);
    let at = |t: f64, out: f64| [a[0] + x * t + y * out, a[1] + y * t - x * out];
    let mut new = o[..=k].to_vec();
    new.extend([at(third, 0.0), at(third, out), at(long - third, out), at(long - third, 0.0)]);
    new.extend(&o[k + 1..]);
    new
}

/// Takes out walls shorter than `short` that only make a step in a straight
/// wall. `kept[k]` is the wall that old wall `k` is a part of now; the step
/// itself goes with the wall before it.
pub fn straighten(o: &[[f64; 2]], short: f64) -> (Corners, Vec<usize>) {
    let mut now = o.to_vec();
    let mut kept: Vec<usize> = (0..o.len()).collect();
    while now.len() > 4 {
        let n = now.len();
        let step = (0..n).find(|k| {
            let ([a, c], before, after) = (wall(&now, *k), way(&now, (k + n - 1) % n), way(&now, (k + 1) % n));
            let across = (before[0] * (c[0] - a[0]) + before[1] * (c[1] - a[1])).abs() < SAME;
            geom::dist2(a, c) < short - SAME && across && before[0] * after[0] + before[1] * after[1] > 1.0 - SAME
        });
        let Some(k) = step else { break };
        // The wall after the step comes into line with the one before it.
        let (before, after) = ((k + n - 1) % n, (k + 1) % n);
        let mut new = push(&now, after, out_of(&now, after, now[k]));
        let (first, second) = (k.min(after), k.max(after));
        new.remove(second);
        new.remove(first);
        let renumber = |w: usize| {
            let w = if w == k || w == after { before } else { w };
            w - usize::from(w > first) - usize::from(w > second)
        };
        kept.iter_mut().for_each(|w| *w = renumber(*w));
        now = new;
    }
    // On the way a step at the other end of a bay may be nothing at all.
    if check(&now).is_err() {
        return (o.to_vec(), (0..o.len()).collect());
    }
    (now, kept)
}

/// The floor between `low` and `high` across `axis`, as far as it goes along it:
/// `(from, to)`, from left to right. Between two of them there is none.
pub fn spans(o: &[[f64; 2]], [low, high]: [f64; 2], axis: usize) -> Vec<(f64, f64)> {
    let other = 1 - axis;
    let mut cuts: Vec<f64> = o.iter().map(|p| p[other]).filter(|y| low < *y && *y < high).chain([low, high]).collect();
    cuts.sort_by(f64::total_cmp);
    let mut all: Vec<(f64, f64)> = Vec::new();
    for c in cuts.windows(2).filter(|c| c[1] - c[0] > SAME) {
        let y = (c[0] + c[1]) / 2.0;
        // Where the walls are in the middle of the strip, and how far they
        // reach in it. No corner is within, so they stay in this order.
        let mut walls: Vec<(f64, f64, f64)> = (0..o.len())
            .map(|k| wall(o, k))
            .filter(|[a, e]| (a[other] > y) != (e[other] > y))
            .map(|[a, e]| {
                let x = |y: f64| a[axis] + (y - a[other]) / (e[other] - a[other]) * (e[axis] - a[axis]);
                (x(y), x(c[0]).min(x(c[1])), x(c[0]).max(x(c[1])))
            })
            .collect();
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.extend(walls.chunks_exact(2).map(|w| (w[0].1, w[1].2)));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut whole: Vec<(f64, f64)> = Vec::new();
    for (from, to) in all {
        match whole.last_mut().filter(|w| from <= w.1 + SAME) {
            Some(w) => w.1 = w.1.max(to),
            None => whole.push((from, to)),
        }
    }
    whole
}

/// Where walls go along `axis`, and the outermost corners: between two of these
/// the floor has no straight edge that way.
pub fn lines(o: &[[f64; 2]], axis: usize) -> Vec<f64> {
    let other = 1 - axis;
    let walls = (0..o.len()).map(|k| wall(o, k)).filter(|[a, c]| (a[other] - c[other]).abs() < SAME).map(|[a, _]| a[other]);
    let ends = [o.iter().map(|p| p[other]).fold(f64::MAX, f64::min), o.iter().map(|p| p[other]).fold(f64::MIN, f64::max)];
    walls.chain(ends).collect()
}

/// The floor in squares between all lines that matter.
struct Cells {
    at: [Vec<f64>; 2],
    on: Vec<Vec<bool>>,
}

impl Cells {
    fn new(o: &[[f64; 2]], holes: &[Rect]) -> Cells {
        let line = |axis: usize| {
            let mut v: Vec<f64> = o.iter().map(|p| p[axis]).chain(holes.iter().flat_map(|h| [h.0[axis], h.1[axis]])).collect();
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < SAME);
            v
        };
        let at = [line(0), line(1)];
        let middle = |axis: usize, k: usize| (at[axis][k] + at[axis][k + 1]) / 2.0;
        let free = |p: [f64; 2]| holds(o, p) && !holes.iter().any(|(l, h)| (0..2).all(|a| l[a] < p[a] && p[a] < h[a]));
        let on = (0..at[0].len() - 1).map(|i| (0..at[1].len() - 1).map(|j| free([middle(0, i), middle(1, j)])).collect()).collect();
        Cells { at, on }
    }

    /// The squares `from..to` along `axis`, at `k` across: all floor?
    fn row(&self, axis: usize, k: usize, from: usize, to: usize) -> bool {
        (from..to).all(|t| if axis == 0 { self.on[t][k] } else { self.on[k][t] })
    }

    fn rect(&self, low: [usize; 2], high: [usize; 2]) -> Rect {
        ([self.at[0][low[0]], self.at[1][low[1]]], [self.at[0][high[0]], self.at[1][high[1]]])
    }
}

/// The floor without its holes as rectangles that do not overlap, cut into
/// strips along x (`axis` 0) or y. Only where every wall is along x or y.
pub fn areas(o: &[[f64; 2]], holes: &[Rect], axis: usize) -> Vec<Rect> {
    let c = Cells::new(o, holes);
    let (along, across) = (c.at[axis].len() - 1, c.at[1 - axis].len() - 1);
    // From, to along the strip; from, to across.
    let mut done: Vec<[usize; 4]> = Vec::new();
    for k in 0..across {
        let mut from = 0;
        while from < along {
            if !c.row(axis, k, from, from + 1) {
                from += 1;
                continue;
            }
            let to = (from + 1..along).find(|t| !c.row(axis, k, *t, t + 1)).unwrap_or(along);
            match done.iter_mut().find(|d| d[0] == from && d[1] == to && d[3] == k) {
                Some(d) => d[3] = k + 1,
                None => done.push([from, to, k, k + 1]),
            }
            from = to;
        }
    }
    let turn = |a: usize, b: usize| if axis == 0 { [a, b] } else { [b, a] };
    done.iter().map(|d| c.rect(turn(d[0], d[2]), turn(d[1], d[3]))).collect()
}

/// `r` made as large as the floor allows, first along `axis`. For a piece that
/// is too big for `r` alone: it then also lies on the floor beside it.
pub fn grown(o: &[[f64; 2]], holes: &[Rect], r: Rect, axis: usize) -> Rect {
    let c = Cells::new(o, holes);
    let find = |axis: usize, x: f64| c.at[axis].iter().position(|y| (x - y).abs() < SAME);
    let (Some(x0), Some(y0), Some(x1), Some(y1)) = (find(0, r.0[0]), find(1, r.0[1]), find(0, r.1[0]), find(1, r.1[1])) else { return r };
    let (mut low, mut high) = ([x0, y0], [x1, y1]);
    for axis in [axis, 1 - axis] {
        let other = 1 - axis;
        while low[axis] > 0 && c.row(other, low[axis] - 1, low[other], high[other]) {
            low[axis] -= 1;
        }
        while high[axis] + 1 < c.at[axis].len() && c.row(other, high[axis], low[other], high[other]) {
            high[axis] += 1;
        }
    }
    c.rect(low, high)
}

/// Whether the whole rectangle is floor.
pub fn holds_all(o: &[[f64; 2]], r: Rect) -> bool {
    let (l, h) = (r.0.map(|x| x + 1e-5), r.1.map(|x| x - 1e-5));
    if l[0] >= h[0] || l[1] >= h[1] {
        return false;
    }
    let c = [l, [h[0], l[1]], h, [l[0], h[1]]];
    c.iter().all(|p| holds(o, *p)) && (0..o.len()).all(|k| (0..4).all(|e| !meet(wall(o, k), [c[e], c[(e + 1) % 4]])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Corners {
        vec![[-3.0, 0.0], [3.0, 0.0], [3.0, 6.0], [-3.0, 6.0]]
    }

    fn size(r: &[Rect]) -> f64 {
        r.iter().map(|(l, h)| (h[0] - l[0]) * (h[1] - l[1])).sum()
    }

    #[test]
    fn a_bay_makes_the_room_larger_and_a_niche_smaller() {
        for k in 0..4 {
            for out in [1.5, -1.5] {
                let o = bay(&square(), k, out);
                check(&o).unwrap();
                assert_eq!(o.len(), 8);
                assert!((area(&o) - 36.0 - 2.0 * out).abs() < 1e-9, "wall {k}");
                // Flattened again it is the same room, and the walls are known.
                let flat = push(&o, k + 2, 0.1 - out);
                let flat = if out > 0.0 { flat } else { push(&o, k + 2, -out - 0.1) };
                let (back, kept) = straighten(&flat, 0.2);
                assert_eq!(back.len(), 4, "{back:?}");
                assert!((area(&back) - 36.0).abs() < 0.7);
                assert_eq!(kept[k], kept[k + 2]);
                assert_eq!(kept[k], kept[k + 4]);
                assert!(kept.iter().all(|w| *w < 4));
            }
        }
    }

    #[test]
    fn what_is_no_room_is_said() {
        let no = |o: &[[f64; 2]], part: &str| assert!(check(o).unwrap_err().contains(part), "{:?}", check(o));
        no(&square()[..3], "4 to 40");
        no(&[[0.0, 0.0], [3.0, 0.0], [0.5, 1.0], [0.0, 3.0]], "sharper than 45");
        no(&[[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [1.5, 0.5], [0.0, 3.0]], "sharper than 45");
        no(&[[-4.0, 0.0], [4.0, 0.0], [4.0, 6.0], [1.0, 6.0], [0.0, 3.0], [-1.0, 6.0], [-4.0, 6.0]], "wider than 270");
        no(&[[0.0, f64::NAN], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]], "not known");
        no(&[[0.0, 0.0], [300.0, 0.0], [300.0, 3.0], [0.0, 3.0]], "at most 100");
        no(&square().into_iter().rev().collect::<Vec<_>>(), "wrong way");
        // A niche through to the other side.
        no(&bay(&square(), 0, -6.0), "run into each other");
        no(&bay(&square(), 0, -7.0), "run into each other");
        no(&push(&square(), 1, -5.95), "shorter");
    }

    #[test]
    fn the_floor_is_whole_whichever_way_it_is_cut() {
        let mut o = bay(&bay(&square(), 2, 2.0), 0, -1.0);
        o = push(&o, 5, 1.0);
        check(&o).unwrap();
        let hole = ([0.0, 2.0], [1.0, 4.5]);
        for axis in 0..2 {
            let all = areas(&o, &[], axis);
            assert!((size(&all) - area(&o)).abs() < 1e-9);
            let with = areas(&o, &[hole], axis);
            assert!((size(&with) - area(&o) + 2.5).abs() < 1e-9);
            for i in 0..60 {
                for j in 0..60 {
                    let p = [-5.013 + i as f64 * 0.17, -2.017 + j as f64 * 0.19];
                    let n = with.iter().filter(|(l, h)| (0..2).all(|a| l[a] < p[a] && p[a] < h[a])).count();
                    let gap = (0..2).all(|a| hole.0[a] < p[a] && p[a] < hole.1[a]);
                    assert_eq!(n, usize::from(holds(&o, p) && !gap), "{p:?}");
                }
            }
            for r in &with {
                let g = grown(&o, &[hole], *r, axis);
                assert!((0..2).all(|a| g.0[a] <= r.0[a] && g.1[a] >= r.1[a]) && holds_all(&o, g));
            }
        }
        assert!(holds_all(&o, hole));
        assert!(!holds_all(&o, ([0.0, 2.0], [9.0, 3.0])));
        assert!(!holds_all(&square(), ([-1.0, -0.5], [1.0, 1.0])));
    }

    #[test]
    fn corners_are_cut_rounded_added_and_taken_away() {
        for c in 0..4 {
            let cut = rounded(&square(), c, 1.0, 1).unwrap();
            check(&cut).unwrap();
            assert!((area(&cut) - 35.5).abs() < 1e-9 && cut.len() == 5 && slanted(&cut));
            let round = rounded(&square(), c, 2.0, 8).unwrap();
            check(&round).unwrap();
            // Eight chords of a quarter of a circle of 2 m.
            let sector = 8.0 * 0.5 * 4.0 * (std::f64::consts::FRAC_PI_2 / 8.0).sin();
            assert!((area(&round) - (36.0 - 4.0 + sector)).abs() < 1e-9, "{round:?}");
            // The walls that were there keep their place in the list.
            for w in 0..4 {
                let now = wall(&round, if c == 0 || w < c { w } else { w + 8 });
                assert!(now.iter().all(|p| off(*p, wall(&square(), w)) < 1e-9), "corner {c}, wall {w}");
            }
        }
        // Inner corners as well.
        let niche = bay(&square(), 1, -1.0);
        check(&rounded(&niche, 3, 0.5, 4).unwrap()).unwrap();
        assert!(rounded(&square(), 1, 5.95, 1).unwrap_err().contains("too short"));
        for k in 0..4 {
            let o = split(&square(), k);
            check(&o).unwrap();
            assert!(rounded(&o, k + 1, 0.5, 3).unwrap_err().contains("no corner"));
            assert_eq!(joined(&o, k + 1).0, square());
        }
        let (o, now) = joined(&split(&square(), 3), 0);
        assert_eq!((o.len(), now), (4, vec![0, 1, 2, 3, 0]));
        assert_eq!(o[0], [-3.0, 3.0]);
    }

    #[test]
    fn a_slanted_wall_is_pushed_along_the_ones_beside_it() {
        let o = rounded(&square(), 1, 2.0, 1).unwrap();
        let p = push(&o, 1, 0.5);
        check(&p).unwrap();
        assert!((out_of(&o, 1, p[1]) - 0.5).abs() < 1e-9 && (out_of(&o, 1, p[2]) - 0.5).abs() < 1e-9);
        assert!(p[1][1].abs() < 1e-9 && (p[2][0] - 3.0).abs() < 1e-9, "{p:?}");
    }

    #[test]
    fn the_spans_are_where_the_floor_is() {
        let mut o = rounded(&bay(&square(), 2, -2.0), 1, 2.0, 5).unwrap();
        o[0] = [-4.0, -1.0];
        check(&o).unwrap();
        for axis in 0..2 {
            for k in 0..30 {
                let low = -1.2 + k as f64 * 0.25 - if axis == 1 { 3.0 } else { 0.0 };
                let s = spans(&o, [low, low + 0.5], axis);
                let at = |x: f64, y: f64| if axis == 0 { [x, y] } else { [y, x] };
                for (i, j) in (0..=400).flat_map(|i| (0..=4).map(move |j| (i, j))) {
                    let (x, y) = (-5.0 + i as f64 * 0.03, low + j as f64 * 0.125);
                    assert!(!holds(&o, at(x, y)) || s.iter().any(|s| s.0 - 1e-6 <= x && x <= s.1 + 1e-6), "axis {axis}: {x} {y} is not in {s:?}");
                }
                // And they end with the floor.
                for x in s.iter().flat_map(|s| [s.0 + 0.02, s.1 - 0.02]) {
                    let on = (0..=50).any(|j| outside(&o, at(x, low + j as f64 * 0.01)) < 0.01);
                    assert!(on, "axis {axis}: nothing at {x}");
                }
            }
        }
    }

    #[test]
    fn a_rectangle_fits_under_a_slanted_wall_or_not() {
        let o = rounded(&square(), 2, 2.0, 1).unwrap();
        assert!(holds_all(&o, ([0.0, 0.0], [3.0, 4.0])));
        assert!(holds_all(&o, ([1.0, 4.0], [2.0, 5.0])));
        assert!(!holds_all(&o, ([1.0, 4.0], [2.2, 5.0])));
        // A corner of the room stands in it, though its own are all inside.
        let mut o = square();
        o.splice(1..1, [[-0.5, 1.0], [0.0, 2.0], [0.5, 1.0]]);
        assert!(!holds_all(&o, ([-1.0, 1.5], [1.0, 3.0])));
        assert!(holds_all(&o, ([-1.0, 2.0], [1.0, 3.0])));
    }
}

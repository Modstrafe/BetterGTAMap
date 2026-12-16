//! The outline of a room as the user draws it: any shape whose walls meet at
//! right angles. Corners go against the clock, so the room is on the left of
//! every wall; wall `k` runs from corner `k` to the next one.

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
        let (x, y) = ((c[0] - a[0]).abs(), (c[1] - a[1]).abs());
        let ([p, q], next) = (way(o, k), way(o, (k + 1) % o.len()));
        if x.min(y) > SAME || (p * next[0] + q * next[1]).abs() > SAME {
            return Err(format!("Wall {} does not meet the next one at a right angle", k + 1));
        }
        if x.max(y) < SHORTEST - SAME {
            return Err(format!("Wall {} is shorter than {SHORTEST} m", k + 1));
        }
    }
    let within = |a: [f64; 2], c: [f64; 2], axis: usize| (a[axis].min(c[axis]), a[axis].max(c[axis]));
    for k in 0..o.len() {
        for j in k + 2..o.len() {
            if k == 0 && j == o.len() - 1 {
                continue;
            }
            let ([a, c], [e, f]) = (wall(o, k), wall(o, j));
            let meet = (0..2).all(|axis| {
                let (s, t) = (within(a, c, axis), within(e, f, axis));
                s.0 <= t.1 + SAME && t.0 <= s.1 + SAME
            });
            if meet {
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
    let [x, y] = way(o, k);
    let mut new = o.to_vec();
    for n in [k, (k + 1) % o.len()] {
        new[n] = [o[n][0] + y * out, o[n][1] - x * out];
    }
    new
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
            geom::dist2(a, c) < short - SAME && before[0] * after[0] + before[1] * after[1] > 0.5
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
/// strips along x (`axis` 0) or y.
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
    // As a hole it must take away exactly its own size.
    let size = |v: Vec<Rect>| v.iter().map(|(l, h)| (h[0] - l[0]) * (h[1] - l[1])).sum::<f64>();
    let own = (r.1[0] - r.0[0]) * (r.1[1] - r.0[1]);
    own > 0.0 && (size(areas(o, &[], 0)) - size(areas(o, &[r], 0)) - own).abs() < 1e-4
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
        no(&[[0.0, 0.0], [3.0, 0.5], [3.0, 3.0], [0.0, 3.0]], "right angle");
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
}

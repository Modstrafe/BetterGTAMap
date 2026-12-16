//! Several props at once: moved, turned, lined up, repeated, and carried from
//! one property to another through the clipboard. Offsets are metres from the
//! place's position, headings degrees counter-clockwise from north.

use crate::geom;
use crate::model::Prop;
use serde_json::{json, Map, Value};

/// The mark of our text on the clipboard.
const KIND: &str = "mapmaster.props";
/// More than any package may hold; a longer list is not ours.
const MOST: usize = 4096;

/// The middle of their origins, at the height of the lowest.
pub fn middle(props: &[Prop], of: &[usize]) -> Option<[f64; 3]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in of.iter().filter_map(|i| props.get(*i)) {
        for k in 0..3 {
            lo[k] = lo[k].min(p.offset[k]);
            hi[k] = hi[k].max(p.offset[k]);
        }
    }
    (lo[0] <= hi[0]).then(|| [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]])
}

fn tidy(v: f64) -> f64 {
    geom::snap(v, 0.001)
}

pub fn shift(props: &mut [Prop], of: &[usize], by: [f64; 3]) {
    for &i in of {
        if let Some(p) = props.get_mut(i) {
            for k in 0..3 {
                p.offset[k] = tidy(p.offset[k] + by[k]);
            }
        }
    }
}

/// Turns them as one piece about `at`.
pub fn turn(props: &mut [Prop], of: &[usize], at: [f64; 3], degrees: f64) {
    for &i in of {
        if let Some(p) = props.get_mut(i) {
            let r = geom::rotate([p.offset[0] - at[0], p.offset[1] - at[1]], degrees);
            p.offset[0] = tidy(at[0] + r[0]);
            p.offset[1] = tidy(at[1] + r[1]);
            p.heading = geom::wrap_heading(geom::snap(p.heading + degrees, 0.1));
        }
    }
}

/// What "Line up" sets to that of the first one chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    East,
    North,
    Height,
    Heading,
}

pub fn line_up(props: &mut [Prop], of: &[usize], what: Line) {
    let Some(first) = of.first().and_then(|i| props.get(*i)) else { return };
    let (offset, heading) = (first.offset, first.heading);
    for &i in of {
        let Some(p) = props.get_mut(i) else { continue };
        match what {
            Line::East => p.offset[0] = offset[0],
            Line::North => p.offset[1] = offset[1],
            Line::Height => p.offset[2] = offset[2],
            Line::Heading => p.heading = heading,
        }
    }
}

/// Puts equal steps between them, from the one to the other end of the longer
/// side; the two outermost stay.
pub fn spread(props: &mut [Prop], of: &[usize]) {
    let mut row: Vec<usize> = of.iter().copied().filter(|i| *i < props.len()).collect();
    if row.len() < 3 {
        return;
    }
    let span = |k: usize| {
        let v = row.iter().map(|i| props[*i].offset[k]);
        v.clone().fold(f64::NEG_INFINITY, f64::max) - v.fold(f64::INFINITY, f64::min)
    };
    let along = if span(0) >= span(1) { 0 } else { 1 };
    row.sort_by(|a, b| props[*a].offset[along].total_cmp(&props[*b].offset[along]));
    let (a, b) = (props[row[0]].offset, props[row[row.len() - 1]].offset);
    let last = (row.len() - 1) as f64;
    for (n, i) in row.iter().enumerate() {
        for k in 0..2 {
            props[*i].offset[k] = tidy(a[k] + (b[k] - a[k]) * n as f64 / last);
        }
    }
}

/// How "Repeat" goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeat {
    pub times: usize,
    /// Metres from one to the next.
    pub step: [f64; 3],
    /// Degrees from one to the next; with it a row becomes a curve.
    pub turn: f64,
}

impl Default for Repeat {
    fn default() -> Self {
        Repeat { times: 3, step: [2.0, 0.0, 0.0], turn: 0.0 }
    }
}

/// Copies of the chosen props, one set after the other. Each set stands to the
/// one before as the first copy to the original.
pub fn repeated(props: &[Prop], of: &[usize], r: &Repeat) -> Vec<Prop> {
    let Some(start) = middle(props, of) else { return Vec::new() };
    let set: Vec<Prop> = of.iter().filter_map(|i| props.get(*i)).cloned().collect();
    let all: Vec<usize> = (0..set.len()).collect();
    let mut out = Vec::new();
    let mut at = start;
    for n in 1..=r.times {
        // The step turns with the row.
        let way = geom::rotate([r.step[0], r.step[1]], r.turn * (n - 1) as f64);
        at = [at[0] + way[0], at[1] + way[1], at[2] + r.step[2]];
        let mut copy: Vec<Prop> = set.iter().map(Prop::duplicate).collect();
        turn(&mut copy, &all, start, r.turn * n as f64);
        shift(&mut copy, &all, [at[0] - start[0], at[1] - start[1], at[2] - start[2]]);
        out.extend(copy);
    }
    out
}

/// The chosen props as text for the clipboard.
pub fn to_text(props: &[Prop], of: &[usize]) -> String {
    let list: Vec<Value> = of.iter().filter_map(|i| props.get(*i)).map(Prop::to_json).collect();
    json!({ "kind": KIND, "props": list }).to_string()
}

/// Props from the clipboard; `None` if the text is something else.
pub fn from_text(text: &str) -> Option<Vec<Prop>> {
    let mut v: Map<String, Value> = match serde_json::from_str(text.trim()).ok()? {
        Value::Object(m) => m,
        _ => return None,
    };
    if v.get("kind").and_then(Value::as_str) != Some(KIND) {
        return None;
    }
    let Some(Value::Array(list)) = v.remove("props") else { return None };
    if list.is_empty() || list.len() > MOST {
        return None;
    }
    let props: Vec<Prop> = list.into_iter().map(Prop::from_json).collect::<Result<_, _>>().ok()?;
    let sound = |p: &Prop| p.offset.iter().all(|x| x.is_finite() && x.abs() < 1e5) && p.heading.is_finite() && !p.model.is_empty();
    props.iter().all(sound).then_some(props)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, z: f64, heading: f64) -> Prop {
        let mut p = Prop::new("prop_a", "", [x, y, z]);
        p.heading = heading;
        p
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 0.002)
    }

    #[test]
    fn a_group_turns_as_one_piece() {
        let mut p = vec![at(1.0, 0.0, 0.0, 0.0), at(3.0, 0.0, 0.5, 350.0), at(9.0, 9.0, 0.0, 5.0)];
        let m = middle(&p, &[0, 1]).unwrap();
        assert_eq!(m, [2.0, 0.0, 0.0]);
        turn(&mut p, &[0, 1], m, 90.0);
        // Counter-clockwise: east of the middle goes north of it.
        assert!(near(p[1].offset, [2.0, 1.0, 0.5]) && near(p[0].offset, [2.0, -1.0, 0.0]), "{p:?}");
        assert_eq!((p[0].heading, p[1].heading), (90.0, 80.0));
        assert!(near(p[2].offset, [9.0, 9.0, 0.0]), "one that was not chosen stays");
    }

    #[test]
    fn lining_up_goes_by_the_first_one_chosen() {
        let mut p = vec![at(1.0, 2.0, 3.0, 10.0), at(4.0, 5.0, 6.0, 20.0)];
        line_up(&mut p, &[1, 0], Line::Height);
        assert_eq!(p[0].offset, [1.0, 2.0, 6.0]);
        line_up(&mut p, &[1, 0], Line::Heading);
        assert_eq!(p[0].heading, 20.0);
        line_up(&mut p, &[0, 1], Line::East);
        assert_eq!(p[1].offset, [1.0, 5.0, 6.0]);
    }

    #[test]
    fn spreading_keeps_the_ends_and_the_heights() {
        let mut p = vec![at(10.0, 1.0, 5.0, 0.0), at(0.0, 0.0, 0.0, 0.0), at(1.0, 7.0, 2.0, 0.0)];
        spread(&mut p, &[0, 1, 2]);
        assert!(near(p[1].offset, [0.0, 0.0, 0.0]) && near(p[0].offset, [10.0, 1.0, 5.0]));
        assert!(near(p[2].offset, [5.0, 0.5, 2.0]), "{:?}", p[2].offset);
    }

    #[test]
    fn repeating_makes_a_row_or_a_ring() {
        let p = vec![at(0.0, 0.0, 0.0, 0.0)];
        let row = repeated(&p, &[0], &Repeat { times: 3, step: [2.0, 0.0, 0.5], turn: 0.0 });
        assert_eq!(row.len(), 3);
        assert!(near(row[2].offset, [6.0, 0.0, 1.5]));
        assert!(row.iter().all(|r| r.key != p[0].key));
        // Three steps with a right angle between them close a square: the next
        // one would stand on the first.
        let ring = repeated(&p, &[0], &Repeat { times: 4, step: [2.0, 0.0, 0.0], turn: 90.0 });
        assert!(near(ring[1].offset, [2.0, 2.0, 0.0]) && near(ring[3].offset, [0.0, 0.0, 0.0]), "{ring:?}");
        assert_eq!(ring[2].heading, 270.0);
    }

    #[test]
    fn the_clipboard_takes_everything_of_a_prop_and_nothing_foreign() {
        let mut a = at(1.25, -2.5, 0.75, 33.0);
        a.label = "Sofa".into();
        a.extra.insert("tint".into(), json!(3));
        let back = from_text(&to_text(&[a.clone(), at(0.0, 0.0, 0.0, 0.0)], &[0])).unwrap();
        assert_eq!(back, vec![a.clone()]);
        assert_ne!(back[0].key, a.key);
        for bad in [
            "",
            "hello",
            "{}",
            "[1]",
            r#"{"kind":"mapmaster.props","props":[]}"#,
            r#"{"kind":"mapmaster.props","props":[7]}"#,
            r#"{"kind":"mapmaster.props","props":[{"model":"","offset":[0,0,0]}]}"#,
            r#"{"kind":"mapmaster.props","props":[{"model":"a","offset":[1e9,0,0]}]}"#,
        ] {
            assert!(from_text(bad).is_none(), "{bad}");
        }
    }
}

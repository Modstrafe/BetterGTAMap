//! Entrances of a place that move the player to a spot inside, and back.
//!
//! It is a move and is always called one: nobody walks through a door here.
//! How the mod acts on it is in `mods/shop/src/transition.h`; what may be
//! written, and every limit, is the same there and here. All places are metres
//! from the place's position, at the height of a standing player's middle.

use crate::geom::dist3;
use crate::model::num;
use serde_json::{Map, Value};

pub const MAX_PER_PROPERTY: usize = 8;
pub const MIN_RADIUS: f64 = 0.5;
pub const MAX_RADIUS: f64 = 5.0;
pub const NORMAL_RADIUS: f64 = 1.2;
pub const MAX_ENTRANCE_OFFSET: f64 = 10_000.0;
pub const MAX_INSIDE_OFFSET: f64 = 20_000.0;
pub const MAX_EXIT_FROM_INSIDE: f64 = 200.0;

/// One entrance as it is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub id: String,
    pub label: String,
    /// True: for everyone; false: only for the owner of the place.
    pub everyone: bool,
    pub entrance: [f64; 3],
    /// Where the player looks when they come back out, degrees.
    pub entrance_heading: f64,
    pub entrance_radius: f64,
    pub inside: [f64; 3],
    pub inside_heading: f64,
    /// `None`: the way back is where the player arrives.
    pub exit: Option<[f64; 3]>,
    pub exit_radius: f64,
    /// Fields this version does not know.
    pub extra: Map<String, Value>,
}

fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 48 && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

fn offset(v: Option<&Value>, limit: f64) -> Option<[f64; 3]> {
    let a = v?.as_array().filter(|a| a.len() == 3)?;
    let mut out = [0.0; 3];
    for (k, x) in a.iter().enumerate() {
        out[k] = x.as_f64().filter(|x| x.is_finite() && x.abs() <= limit)?;
    }
    Some(out)
}

/// Missing: `normal`. `None` for anything that is not a number in the range.
fn number(v: Option<&Value>, low: f64, high: f64, normal: f64) -> Option<f64> {
    match v {
        None | Some(Value::Null) => Some(normal),
        Some(v) => v.as_f64().filter(|x| x.is_finite() && (low..=high).contains(x)),
    }
}

fn read(v: &Value) -> Result<Transition, String> {
    let Some(m) = v.as_object() else { return Err("one is not a JSON object".into()) };
    let id = v.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if !id_ok(&id) {
        return Err("an \"id\" is empty, longer than 48 bytes or holds other than letters, digits, '.', '_', '-'".into());
    }
    let label = v.get("label").and_then(Value::as_str).unwrap_or("").to_string();
    if label.len() > 95 {
        return Err(format!("{id}: \"label\" is longer than 95 bytes"));
    }
    let everyone = match v.get("access") {
        None | Some(Value::Null) => false,
        Some(a) if a == "owner" => false,
        Some(a) if a == "everyone" => true,
        Some(_) => return Err(format!("{id}: \"access\" is not \"owner\" or \"everyone\"")),
    };
    let at = |part: &str, key: &str| v.get(part).and_then(|p| p.get(key));
    let place = |part: &str, limit| {
        offset(at(part, "offset"), limit).ok_or_else(|| format!("{id}: the \"offset\" of its \"{part}\" is not a usable [x, y, z]"))
    };
    let heading = |part: &str| number(at(part, "heading"), -100_000.0, 100_000.0, 0.0).ok_or_else(|| format!("{id}: a \"heading\" is not a usable number"));
    let radius = |part: &str| {
        number(at(part, "radius"), MIN_RADIUS, MAX_RADIUS, NORMAL_RADIUS)
            .ok_or_else(|| format!("{id}: a \"radius\" is not between {MIN_RADIUS} and {MAX_RADIUS} metres"))
    };
    let mut extra = m.clone();
    for known in ["id", "label", "access", "entrance", "inside", "exit"] {
        extra.shift_remove(known);
    }
    Ok(Transition {
        entrance: place("entrance", MAX_ENTRANCE_OFFSET)?,
        inside: place("inside", MAX_INSIDE_OFFSET)?,
        exit: match at("exit", "offset") {
            None | Some(Value::Null) => None,
            Some(_) => Some(place("exit", MAX_INSIDE_OFFSET)?),
        },
        entrance_heading: heading("entrance")?,
        inside_heading: heading("inside")?,
        entrance_radius: radius("entrance")?,
        exit_radius: radius("exit")?,
        id,
        label,
        everyone,
        extra,
    })
}

/// What is wrong with a list as a whole, or nothing. Each entry is right by
/// itself already (`parse`), unless it was made in code.
fn problem(list: &[Transition]) -> Option<String> {
    if list.len() > MAX_PER_PROPERTY {
        return Some(format!("more than {MAX_PER_PROPERTY} of one property"));
    }
    for (k, t) in list.iter().enumerate() {
        if list[..k].iter().any(|o| o.id == t.id) {
            return Some(format!("{} is there twice", t.id));
        }
        let exit = t.exit.unwrap_or(t.inside);
        if dist3(t.entrance, exit) <= t.entrance_radius + t.exit_radius || dist3(t.entrance, t.inside) <= t.entrance_radius {
            return Some(format!("{}: the way in and the way out are in the same place", t.id));
        }
        if dist3(t.inside, exit) > MAX_EXIT_FROM_INSIDE {
            return Some(format!("{}: the way out is more than 200 metres from where the player arrives", t.id));
        }
    }
    None
}

/// Reads the `transitions` of one place. One that is wrong makes the whole
/// list an error: a wrong place would drop the player somewhere.
pub fn parse(v: &Value) -> Result<Vec<Transition>, String> {
    let list = match v {
        Value::Null => return Ok(Vec::new()),
        Value::Array(a) => a,
        _ => return Err("transitions: not a list".into()),
    };
    let all = list.iter().map(read).collect::<Result<Vec<_>, _>>().map_err(|e| format!("transitions: {e}"))?;
    match problem(&all) {
        Some(p) => Err(format!("transitions: {p}")),
        None => Ok(all),
    }
}

impl Transition {
    pub fn to_json(&self) -> Value {
        let vec3 = |v: [f64; 3]| Value::Array(v.iter().map(|x| num(*x)).collect());
        let object = |fields: Vec<(&str, Value)>| Value::Object(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        let mut exit = Vec::new();
        if let Some(at) = self.exit {
            exit.push(("offset", vec3(at)));
        }
        exit.push(("radius", num(self.exit_radius)));
        let mut v = object(vec![
            ("id", self.id.as_str().into()),
            ("label", self.label.as_str().into()),
            ("access", if self.everyone { "everyone" } else { "owner" }.into()),
            (
                "entrance",
                object(vec![
                    ("offset", vec3(self.entrance)),
                    ("heading", num(self.entrance_heading)),
                    ("radius", num(self.entrance_radius)),
                ]),
            ),
            ("inside", object(vec![("offset", vec3(self.inside)), ("heading", num(self.inside_heading))])),
            ("exit", object(exit)),
        ]);
        if let Some(m) = v.as_object_mut() {
            for (k, x) in &self.extra {
                m.entry(k.clone()).or_insert_with(|| x.clone());
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> Value {
        json!({
            "id": "front", "label": "Front door", "access": "owner",
            "entrance": { "offset": [4, 0, 0], "heading": 90, "radius": 1.5 },
            "inside": { "offset": [0, 0, 40], "heading": 180 },
            "exit": { "offset": [0, -3, 40], "radius": 1 }
        })
    }

    #[test]
    fn what_is_written_reads_back() {
        let all = parse(&json!([good()])).unwrap();
        assert_eq!(all.len(), 1);
        let t = &all[0];
        assert_eq!((t.id.as_str(), t.label.as_str(), t.everyone), ("front", "Front door", false));
        assert_eq!((t.entrance, t.entrance_heading, t.entrance_radius), ([4.0, 0.0, 0.0], 90.0, 1.5));
        assert_eq!((t.inside, t.inside_heading, t.exit, t.exit_radius), ([0.0, 0.0, 40.0], 180.0, Some([0.0, -3.0, 40.0]), 1.0));
        assert_eq!(t.to_json(), good());
        // The least that says something, and a field of a later version.
        let least = json!([{ "id": "a", "access": "everyone", "entrance": { "offset": [0, 0, 0] }, "inside": { "offset": [0, 0, 50] }, "music": "soft" }]);
        let t = parse(&least).unwrap().remove(0);
        assert!(t.everyone && t.exit.is_none() && t.entrance_radius == NORMAL_RADIUS && t.exit_radius == NORMAL_RADIUS);
        assert_eq!(t.to_json()["music"], "soft");
        assert_eq!(parse(&json!([t.to_json()])).unwrap(), [t]);
        assert_eq!(parse(&Value::Null).unwrap(), []);
    }

    /// The same cases as `test_parse` in tests/unit/transition_tests.cpp.
    #[test]
    fn what_the_mod_would_refuse_is_refused_here() {
        let inside = json!({ "offset": [0, 0, 50] });
        let with = |change: Value| {
            let mut v = json!({ "id": "a", "entrance": { "offset": [0, 0, 0] }, "inside": inside });
            for (k, x) in change.as_object().unwrap() {
                v.as_object_mut().unwrap().insert(k.clone(), x.clone());
            }
            json!([v])
        };
        for (list, part) in [
            (json!({}), "not a list"),
            (json!([5]), "not a JSON object"),
            (with(json!({ "id": "" })), "\"id\""),
            (with(json!({ "id": "a b" })), "\"id\""),
            (json!([good(), good()]), "twice"),
            (with(json!({ "entrance": null })), "\"entrance\""),
            (with(json!({ "inside": null })), "\"inside\""),
            (with(json!({ "entrance": { "offset": [0, 0] } })), "\"entrance\""),
            (with(json!({ "entrance": { "offset": [20001, 0, 0] } })), "\"entrance\""),
            (with(json!({ "access": "friends" })), "\"access\""),
            (with(json!({ "entrance": { "offset": [0, 0, 0], "radius": 0.1 } })), "\"radius\""),
            (with(json!({ "entrance": { "offset": [0, 0, 0], "radius": 50 } })), "\"radius\""),
            (with(json!({ "entrance": { "offset": [0, 0, 0], "heading": "north" } })), "\"heading\""),
            (with(json!({ "inside": { "offset": [0.5, 0, 0] } })), "same place"),
            (with(json!({ "exit": { "offset": [0, 0, 900] } })), "200 metres"),
        ] {
            let why = parse(&list).unwrap_err();
            assert!(why.contains(part), "{list}: {why}");
        }
        let many: Vec<Value> = (0..9).map(|k| with(json!({ "id": format!("e{k}") }))[0].clone()).collect();
        assert!(parse(&Value::Array(many)).unwrap_err().contains("more than 8"));
    }
}

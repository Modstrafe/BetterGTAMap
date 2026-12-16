//! Problems in a premises or vehicle, recomputed live while editing.

use crate::geom::{dist2, dist3};
use crate::library::Library;
use crate::model::{id_is_valid, Premises, Vehicle, KINDS, POCKET_LIMIT};

/// Props closer than this to each other are flagged.
pub const MIN_PROP_GAP: f64 = 0.3;
/// Props further than this from the place's position are flagged.
pub const MAX_PROP_DISTANCE: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

/// What to select when the problem is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Field(&'static str),
    Prop(usize),
    Door(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub severity: Severity,
    pub target: Target,
    pub text: String,
}

fn err(target: Target, text: impl Into<String>) -> Issue {
    Issue { severity: Severity::Error, target, text: text.into() }
}

fn warn(target: Target, text: impl Into<String>) -> Issue {
    Issue { severity: Severity::Warning, target, text: text.into() }
}

/// What the editor found about a picture file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    Missing,
    Unreadable,
    Size(u32, u32),
}

fn check_id(id: &str, other_ids: &[&str], out: &mut Vec<Issue>) {
    if id.trim().is_empty() {
        out.push(err(Target::Field("id"), "The id is missing"));
    } else if !id_is_valid(id) {
        out.push(err(
            Target::Field("id"),
            "The id may only use letters, digits, '.', '_' and '-'",
        ));
    } else if other_ids.contains(&id) {
        out.push(err(Target::Field("id"), format!("The id '{id}' is used by another file too")));
    }
}

fn check_price(price: i64, for_sale: bool, out: &mut Vec<Issue>) {
    if price > POCKET_LIMIT {
        out.push(err(
            Target::Field("price"),
            format!(
                "Price ${price} cannot be paid: the pocket holds at most $20,000 and must hold more than the price (max ${POCKET_LIMIT})"
            ),
        ));
    }
    if price < 0 {
        out.push(err(Target::Field("price"), "The price is negative"));
    }
    if for_sale && price == 0 {
        out.push(warn(Target::Field("price"), "For sale for $0"));
    }
}

fn check_picture(name: &str, picture: Option<Picture>, out: &mut Vec<Issue>) {
    if name.trim().is_empty() {
        out.push(warn(Target::Field("picture"), "No picture: the phone app will show an empty tile"));
        return;
    }
    match picture {
        Some(Picture::Missing) | None => out.push(err(
            Target::Field("picture"),
            format!("The picture '{name}' is not beside the file"),
        )),
        Some(Picture::Unreadable) => out.push(err(
            Target::Field("picture"),
            format!("The picture '{name}' is not a readable PNG or JPG"),
        )),
        Some(Picture::Size(w, h)) if w != h => out.push(warn(
            Target::Field("picture"),
            format!("The picture is {w}x{h}, not square: the game shows it at 512x512"),
        )),
        Some(Picture::Size(..)) => {}
    }
}

/// Checks one premises. `other_ids` are the ids of all the other premises
/// files; `picture` is what was found for its picture (`None` if not looked up).
pub fn check_premises(
    p: &Premises,
    other_ids: &[&str],
    lib: &Library,
    picture: Option<Picture>,
) -> Vec<Issue> {
    let mut out = Vec::new();
    if p.name.trim().is_empty() {
        out.push(err(Target::Field("name"), "The name is missing"));
    }
    check_id(&p.id, other_ids, &mut out);
    if !KINDS.contains(&p.kind.as_str()) {
        out.push(warn(Target::Field("kind"), format!("Unknown kind '{}'", p.kind)));
    }
    check_price(p.price, p.for_sale, &mut out);
    if p.position == [0.0, 0.0, 0.0] {
        out.push(err(
            Target::Field("position"),
            "No position: set it from the player's position or type it in",
        ));
    }
    check_picture(&p.picture, picture, &mut out);

    for (i, prop) in p.props.iter().enumerate() {
        let name = prop_name(prop.label.as_str(), prop.model.as_str(), i);
        if prop.model.trim().is_empty() {
            out.push(err(Target::Prop(i), format!("{name} has no model")));
            continue;
        }
        // A wall of fifty equal pieces is one thing to look at, not fifty.
        let first = p.props[..i].iter().all(|o| o.model != prop.model);
        let alike = p.props[i..].iter().filter(|o| o.model == prop.model).count();
        let name = if first && alike > 1 { format!("{name} and {} more", alike - 1) } else { name };
        match lib.find(&prop.model) {
            _ if !first => {}
            None if prop.model.starts_with("0x") => out.push(warn(
                Target::Prop(i),
                format!("{name}: a model known by its number only, not tried in the game"),
            )),
            None => out.push(warn(
                Target::Prop(i),
                format!("{name}: model '{}' is not in the library", prop.model),
            )),
            Some(lp) if !lp.tried => out.push(warn(
                Target::Prop(i),
                format!("{name}: model '{}' is not tried in the game", prop.model),
            )),
            _ => {}
        }
        let door = prop.swing.as_ref().and_then(|s| s.problem()).or_else(|| crate::swing::Swing::parse(prop.extra.get("swing")?).err());
        if let Some(why) = door {
            out.push(err(Target::Prop(i), format!("{}: it cannot be a door: {why}", prop_name(&prop.label, &prop.model, i))));
        }
        let d = dist2([prop.offset[0], prop.offset[1]], [0.0, 0.0]);
        if d > MAX_PROP_DISTANCE {
            out.push(warn(
                Target::Prop(i),
                format!("{name} is {d:.0} m from the position (more than {MAX_PROP_DISTANCE:.0} m)"),
            ));
        }
    }

    // Each prop is reported at most once for being too close to another.
    let mut flagged = vec![false; p.props.len()];
    for i in 0..p.props.len() {
        for j in (i + 1)..p.props.len() {
            if flagged[j] {
                continue;
            }
            let d = dist3(p.props[i].offset, p.props[j].offset);
            if d < MIN_PROP_GAP {
                flagged[j] = true;
                out.push(warn(
                    Target::Prop(j),
                    format!(
                        "{} is {:.2} m from {} (closer than {MIN_PROP_GAP} m)",
                        prop_name(&p.props[j].label, &p.props[j].model, j),
                        d,
                        prop_name(&p.props[i].label, &p.props[i].model, i)
                    ),
                ));
            }
        }
    }

    if p.kind == "house" || p.kind == "apartment" {
        let has = |cat: &str| {
            p.props
                .iter()
                .any(|pr| lib.find(&pr.model).map(|l| l.category == cat).unwrap_or(false))
        };
        let missing: Vec<&str> = ["bed", "kitchen"].into_iter().filter(|c| !has(c)).collect();
        if !missing.is_empty() {
            out.push(warn(
                Target::Field("kind"),
                format!(
                    "A full home needs a bed and the basics of a kitchen: no {} prop yet",
                    missing.join(" or ")
                ),
            ));
        }
    }

    for (i, d) in p.doors.iter().enumerate() {
        if d.label.trim().is_empty() {
            out.push(warn(Target::Door(i), format!("Door {} has no label", i + 1)));
        }
    }

    // Read again as it will be written: what the mod would refuse is refused here.
    let list = serde_json::Value::Array(p.transitions.iter().map(|t| t.to_json()).collect());
    if let Err(why) = crate::transitions::parse(p.extra.get("transitions").unwrap_or(&list)) {
        out.push(err(Target::Field("transitions"), why));
    }
    for t in &p.transitions {
        // What carries the player there: an object of this place, or the game's own ground.
        if !p.props.iter().any(|x| dist3(x.offset, t.inside) <= 30.0) {
            out.push(warn(
                Target::Field("transitions"),
                format!("{}: no object of this place is within 30 m of where the player arrives; is there a floor?", t.id),
            ));
        }
    }

    out.sort_by_key(|i| i.severity);
    out
}

pub fn check_vehicle(v: &Vehicle, other_ids: &[&str], picture: Option<Picture>) -> Vec<Issue> {
    let mut out = Vec::new();
    if v.name.trim().is_empty() {
        out.push(err(Target::Field("name"), "The name is missing"));
    }
    check_id(&v.id, other_ids, &mut out);
    if v.model.trim().is_empty() {
        out.push(err(Target::Field("model"), "The vehicle model is missing"));
    }
    check_price(v.price, v.for_sale, &mut out);
    check_picture(&v.picture, picture, &mut out);
    out.sort_by_key(|i| i.severity);
    out
}

fn prop_name(label: &str, model: &str, i: usize) -> String {
    if !label.trim().is_empty() {
        format!("'{}'", label.trim())
    } else if !model.trim().is_empty() {
        format!("'{}'", model.trim())
    } else {
        format!("Prop {}", i + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::imported_prop;
    use crate::model::{Door, Prop};

    fn lib() -> Library {
        let (mut l, _) = Library::load(None);
        l.user.push(imported_prop("prop_bed_01", "bed"));
        let mut cooker = imported_prop("prop_cooker_03", "cooker");
        cooker.tried = true;
        l.user.push(cooker);
        l
    }

    fn good() -> Premises {
        Premises {
            id: "prop.yard".into(),
            name: "Yard".into(),
            kind: "workshop".into(),
            price: 4500,
            picture: "yard.png".into(),
            position: [-461.0, 1223.5, 3.1],
            props: vec![
                Prop::new("prop_am_workbench_metal_01a", "Bench", [0.7, 6.5, -1.1]),
                Prop::new("prop_am_compressor_01a", "Compressor", [-1.5, 4.8, -1.0]),
            ],
            ..Default::default()
        }
    }

    fn has(issues: &[Issue], needle: &str) -> bool {
        issues.iter().any(|i| i.text.contains(needle))
    }

    #[test]
    fn a_good_place_has_no_problems() {
        let issues = check_premises(&good(), &["prop.other"], &lib(), Some(Picture::Size(512, 512)));
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn a_door_the_mod_would_refuse_is_an_error() {
        let mut p = good();
        let shape = crate::propmodels::Shape::standing([1.0, 0.1, 2.0]);
        p.props[1].swing = Some(crate::swing::Swing::of(&shape, false));
        assert!(check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1))).is_empty());
        p.props[1].swing.as_mut().unwrap().angle = 3.0;
        p.props[0].extra.insert("swing".into(), serde_json::json!({ "hinge": [0, 0] }));
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert_eq!(i.iter().filter(|i| i.severity == Severity::Error && i.text.contains("cannot be a door")).count(), 2, "{i:?}");
        assert_eq!(i[0].target, Target::Prop(0));
    }

    #[test]
    fn missing_name_and_id() {
        let mut p = good();
        p.name.clear();
        p.id.clear();
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "name is missing"));
        assert!(has(&i, "id is missing"));
        p.id = "bad id".into();
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "may only use"));
    }

    #[test]
    fn duplicate_id() {
        let i = check_premises(&good(), &["prop.yard"], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "used by another file"));
        assert_eq!(i[0].target, Target::Field("id"));
    }

    #[test]
    fn price_over_pocket() {
        let mut p = good();
        p.price = 19_999;
        assert!(check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1))).is_empty());
        p.price = 20_000;
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "pocket"));
        assert_eq!(i[0].severity, Severity::Error);
    }

    #[test]
    fn no_position() {
        let mut p = good();
        p.position = [0.0; 3];
        assert!(has(&check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1))), "No position"));
    }

    #[test]
    fn picture_problems() {
        let mut p = good();
        assert!(has(&check_premises(&p, &[], &lib(), Some(Picture::Missing)), "not beside"));
        assert!(has(&check_premises(&p, &[], &lib(), Some(Picture::Unreadable)), "not a readable"));
        assert!(has(&check_premises(&p, &[], &lib(), Some(Picture::Size(800, 600))), "not square"));
        p.picture.clear();
        assert!(has(&check_premises(&p, &[], &lib(), None), "No picture"));
    }

    #[test]
    fn props_too_close() {
        let mut p = good();
        p.props.push(Prop::new("prop_am_roadcone_01a", "Cone", [0.8, 6.6, -1.1]));
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "closer than"));
        assert!(i.iter().any(|x| x.target == Target::Prop(2)));
        // Same spot but 0.5 m higher is far enough.
        p.props[2].offset = [0.7, 6.5, -0.6];
        assert!(!has(&check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1))), "closer than"));
    }

    #[test]
    fn prop_too_far() {
        let mut p = good();
        p.props[0].offset = [50.0, 40.0, -1.0];
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "from the position"));
        assert_eq!(i[0].target, Target::Prop(0));
    }

    #[test]
    fn unknown_and_untried_models() {
        let mut p = good();
        p.props.push(Prop::new("prop_mystery", "", [5.0, 5.0, -1.0]));
        p.props.push(Prop::new("prop_bed_01", "Bed", [-5.0, 5.0, -1.0]));
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "not in the library"));
        assert!(has(&i, "not tried in the game"));
        // Once for a model, however many there are.
        p.props.extend((0..9).map(|k| Prop::new("prop_bed_01", "Bed", [f64::from(k), 8.0, -1.0])));
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        let told: Vec<_> = i.iter().filter(|i| i.text.contains("not tried")).collect();
        assert!(told.len() == 1 && told[0].text.contains("and 9 more"), "{told:?}");
    }

    #[test]
    fn a_home_needs_a_bed_and_a_kitchen() {
        let mut p = good();
        p.kind = "house".into();
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "no bed or kitchen prop"));
        p.props.push(Prop::new("prop_cooker_03", "Cooker", [5.0, 0.0, -1.0]));
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(has(&i, "no bed prop"));
        p.props.push(Prop::new("prop_bed_01", "Bed", [-5.0, 0.0, -1.0]));
        p.kind = "apartment".into();
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert!(!has(&i, "full home"));
        // A workshop does not need them.
        p.props.truncate(2);
        p.kind = "workshop".into();
        assert!(!has(&check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1))), "full home"));
    }

    #[test]
    fn doors_without_labels() {
        let mut p = good();
        p.doors.push(Door::new("", [0.0; 3]));
        let i = check_premises(&p, &[], &lib(), Some(Picture::Size(1, 1)));
        assert_eq!(i[0].target, Target::Door(0));
    }

    #[test]
    fn vehicle_checks() {
        let mut v = Vehicle { id: "car.a".into(), name: "A".into(), model: "blista".into(), price: 500, picture: "a.png".into(), ..Default::default() };
        assert!(check_vehicle(&v, &[], Some(Picture::Size(2, 2))).is_empty());
        v.model.clear();
        v.price = 25_000;
        let i = check_vehicle(&v, &["car.a"], Some(Picture::Size(2, 2)));
        assert!(has(&i, "model is missing"));
        assert!(has(&i, "pocket"));
        assert!(has(&i, "another file"));
    }
}

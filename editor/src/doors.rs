//! Doors: what was measured, what the mod can do with it, and what a creator
//! plans. The three are kept apart (DOOR-01):
//!
//! - the geometry, from [`vodka_view3d::doorway::survey`] on the world's own
//!   triangles (never on the height scan, which has no walls);
//! - the runtime, from the capability table ([`crate::capability`]);
//! - how far a claim about this very door has been checked ([`Checked`]).
//!
//! [`offer`] puts them together: for each [`Plan`], whether it can be carried
//! out, only be written down, or makes no sense for this door, and why.

use crate::capability::Table;
use crate::model::{Door, GROUND_BELOW_POSITION};
use crate::scene3d;
use serde_json::{Map, Value};
use vodka_view3d::doorway::{Form, Space, Survey};
use vodka_view3d::{Line, MeshInstance, Vec3};

/// What was measured at a door, as it is kept in the property's file.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub form: Form,
    pub space: Space,
    /// Width and height of the door or opening, metres.
    pub size: Option<[f64; 2]>,
    pub sill: f64,
    /// From the ground outside up to the floor inside.
    pub step: Option<f64>,
    /// Straight in, until something is in the way.
    pub free_depth: Option<f64>,
    /// Width and depth of the space behind.
    pub room: Option<[f64; 2]>,
    pub headroom: Option<f64>,
    pub volume: Option<f64>,
    /// Shares, 0 to 1 (see [`Survey`]).
    pub enclosed: f64,
    pub facing: f64,
    pub objects: usize,
    /// The geometry it was measured on, e.g. "scarlett-120181760".
    pub source: String,
    /// Where in the world, so that a door moved since does not keep the
    /// measurements of its old place.
    pub at: [f64; 3],
}

/// How far what is known about one door has been checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    /// Put there by a person, nothing measured.
    Nothing,
    /// Measured on the world's geometry in the editor.
    Measured,
}

impl Checked {
    pub fn label(self) -> &'static str {
        match self {
            Checked::Nothing => "Not measured",
            Checked::Measured => "Measured in the editor, not seen in the game",
        }
    }
}

const FORMS: [(Form, &str, &str); 8] = [
    (Form::SeparateLeaf, "separate_leaf", "Door that is its own object"),
    (Form::EmbeddedLeaf, "embedded_leaf", "Door shape in the wall's mesh"),
    (Form::OpenDoorway, "open_doorway", "Open doorway"),
    (Form::Window, "window", "Window, not a door"),
    (Form::WideOpening, "wide_opening", "Gate or wide opening"),
    (Form::PlainSurface, "plain_surface", "Plain wall, no door outline"),
    (Form::OpenArea, "open_area", "Open ground, no wall"),
    (Form::NoData, "no_data", "No geometry here"),
];

const SPACES: [(Space, &str, &str); 6] = [
    (Space::Furnished, "furnished", "Room with objects in it"),
    (Space::Empty, "empty", "Modelled room, empty"),
    (Space::HollowShell, "hollow_shell", "Hollow shell, no room modelled"),
    (Space::Obstructed, "obstructed", "Blocked right behind"),
    (Space::NotEnclosed, "not_enclosed", "Not an enclosed space"),
    (Space::NoData, "no_data", "Unknown: no geometry behind (not empty)"),
];

pub fn form_label(f: Form) -> &'static str {
    FORMS.iter().find(|x| x.0 == f).map_or("", |x| x.2)
}

pub fn space_label(s: Space) -> &'static str {
    SPACES.iter().find(|x| x.0 == s).map_or("", |x| x.2)
}

fn round(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}

impl Record {
    pub fn of(s: &Survey, source: &str, at: [f64; 3]) -> Record {
        Record {
            form: s.form,
            space: s.space,
            size: s.outline.map(|o| [round(o.width), round(o.height)]),
            sill: s.outline.map_or(0.0, |o| round(o.sill)),
            step: s.step().map(round),
            free_depth: s.free_depth.map(round),
            room: s.room.map(|r| r.map(round)),
            headroom: s.headroom().map(round),
            volume: s.volume.map(|v| v.round() as f64),
            enclosed: round(s.enclosed),
            facing: round(s.facing),
            objects: s.objects.len(),
            source: source.to_string(),
            at: at.map(|v| (v * 100.0).round() / 100.0),
        }
    }

    /// Was it measured at this place in the world (within 5 cm)?
    pub fn is_of(&self, world: [f64; 3]) -> bool {
        (0..3).all(|k| (self.at[k] - world[k]).abs() <= 0.05)
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        let pair = |p: [f64; 2]| Value::from(p.to_vec());
        m.insert("form".into(), FORMS.iter().find(|x| x.0 == self.form).map_or("", |x| x.1).into());
        m.insert("space".into(), SPACES.iter().find(|x| x.0 == self.space).map_or("", |x| x.1).into());
        if let Some(s) = self.size {
            m.insert("size".into(), pair(s));
            m.insert("sill".into(), self.sill.into());
        }
        for (name, v) in [("step", self.step), ("free_depth", self.free_depth), ("headroom", self.headroom), ("volume", self.volume)] {
            if let Some(v) = v {
                m.insert(name.into(), v.into());
            }
        }
        if let Some(r) = self.room {
            m.insert("room".into(), pair(r));
        }
        m.insert("enclosed".into(), self.enclosed.into());
        m.insert("facing".into(), self.facing.into());
        m.insert("objects".into(), self.objects.into());
        m.insert("source".into(), self.source.clone().into());
        m.insert("at".into(), Value::from(self.at.to_vec()));
        Value::Object(m)
    }

    /// `None` for anything this version cannot read: then the door counts as
    /// not measured, and the file keeps what it had.
    pub fn from_json(v: &Value) -> Option<Record> {
        let word = |k: &str| v.get(k).and_then(Value::as_str);
        let num = |k: &str| v.get(k).and_then(Value::as_f64);
        let pair = |k: &str| -> Option<[f64; 2]> {
            let a = v.get(k)?.as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
        };
        Some(Record {
            form: FORMS.iter().find(|x| Some(x.1) == word("form"))?.0,
            space: SPACES.iter().find(|x| Some(x.1) == word("space"))?.0,
            size: pair("size"),
            sill: num("sill").unwrap_or(0.0),
            step: num("step"),
            free_depth: num("free_depth"),
            room: pair("room"),
            headroom: num("headroom"),
            volume: num("volume"),
            enclosed: num("enclosed").unwrap_or(0.0),
            facing: num("facing").unwrap_or(0.0),
            objects: v.get("objects").and_then(Value::as_u64).unwrap_or(0) as usize,
            source: word("source").unwrap_or("").to_string(),
            at: {
                let a = v.get("at")?.as_array()?;
                [a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?]
            },
        })
    }

    /// The measurements, one fact per line.
    pub fn facts(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some([w, h]) = self.size {
            let sill = if self.sill > 0.04 { format!(", {:.2} m above the ground", self.sill) } else { String::new() };
            out.push(format!("Door: {w:.2} x {h:.2} m{sill}"));
            if w < 0.8 || h < 1.95 {
                out.push("Tight for a person: under 0.80 x 1.95 m".into());
            }
        }
        if let Some(s) = self.step.filter(|s| s.abs() > 0.04) {
            let hard = if s.abs() > 0.4 { " - too high to step over" } else { "" };
            out.push(format!("Floor inside is {:.2} m {}{hard}", s.abs(), if s > 0.0 { "higher" } else { "lower" }));
        }
        match self.free_depth {
            Some(d) => out.push(format!("Free behind the door: {d:.2} m")),
            None => out.push("Free behind the door: nothing met within reach".into()),
        }
        if let Some([w, d]) = self.room {
            let high = self.headroom.map_or(String::new(), |h| format!(", {h:.2} m high"));
            out.push(format!("Space: about {w:.1} x {d:.1} m{high}"));
        }
        if let Some(v) = self.volume {
            out.push(format!("Volume seen from behind the door: {v:.0} m3"));
        }
        if self.space != Space::NoData && self.space != Space::Obstructed {
            out.push(format!(
                "Evidence: {:.0}% enclosed, {:.0}% of the surfaces face inward, {} object(s)",
                self.enclosed * 100.0,
                self.facing * 100.0,
                self.objects
            ));
        }
        out
    }
}

/// What a creator wants to do with a door.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plan {
    #[default]
    Leave,
    Unlock,
    UnlockAndModify,
    BuildInterior,
    Replace,
}

impl Plan {
    pub const ALL: [Plan; 5] = [Plan::Leave, Plan::Unlock, Plan::UnlockAndModify, Plan::BuildInterior, Plan::Replace];

    pub fn word(self) -> &'static str {
        match self {
            Plan::Leave => "leave",
            Plan::Unlock => "unlock",
            Plan::UnlockAndModify => "unlock_and_modify",
            Plan::BuildInterior => "build_interior",
            Plan::Replace => "replace",
        }
    }

    pub fn parse(word: &str) -> Option<Plan> {
        Plan::ALL.into_iter().find(|p| p.word() == word)
    }

    pub fn label(self) -> &'static str {
        match self {
            Plan::Leave => "Leave it as it is",
            Plan::Unlock => "Unlock the door",
            Plan::UnlockAndModify => "Unlock it and change the room",
            Plan::BuildInterior => "Build a new interior behind it",
            Plan::Replace => "Replace the door",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The geometry rules it out.
    No,
    /// It can be written down, but nothing shows that the game would do it.
    PlanOnly,
    /// The runtime can do it.
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub verdict: Verdict,
    /// Why it is not `Ready`; empty when it is.
    pub reasons: Vec<String>,
}

/// Can `plan` be carried out on a door with this record?
pub fn offer(plan: Plan, door: Option<&Record>, caps: &Table) -> Offer {
    let mut o = Offer { verdict: Verdict::Ready, reasons: Vec::new() };
    if plan == Plan::Leave {
        return o;
    }
    let mut say = |v: Verdict, why: String| {
        o.verdict = o.verdict.min(v);
        o.reasons.push(why);
    };
    let mut need: Vec<&str> = Vec::new();
    match door {
        None => say(Verdict::PlanOnly, "The door was not measured: use \"Inspect door\" in the 3D view".into()),
        Some(d) => {
            match (plan, d.form) {
                (_, Form::Window) => say(Verdict::No, "This is a window, not a door".into()),
                (_, Form::OpenArea) => say(Verdict::No, "There is no wall here".into()),
                (_, Form::NoData) => say(Verdict::PlanOnly, "There is no geometry here to judge the door by".into()),
                (Plan::Unlock, Form::OpenDoorway) => say(Verdict::No, "It is open already: there is nothing to unlock".into()),
                (Plan::Unlock | Plan::UnlockAndModify | Plan::Replace, Form::EmbeddedLeaf | Form::PlainSurface) => {
                    say(Verdict::No, "The door is part of the wall's mesh: it cannot open or be taken out by itself".into())
                }
                (Plan::Replace, Form::OpenDoorway) => say(Verdict::No, "There is no door to replace".into()),
                (Plan::BuildInterior, Form::EmbeddedLeaf | Form::PlainSurface) => {
                    say(Verdict::PlanOnly, "The wall is closed here: a way through it is needed first".into());
                    need.push("world.entity_override");
                }
                _ => {}
            }
            match (plan, d.space) {
                (Plan::Unlock | Plan::UnlockAndModify | Plan::BuildInterior, Space::Obstructed) => {
                    say(Verdict::No, "Something solid is right behind the door".into())
                }
                (Plan::UnlockAndModify, Space::HollowShell) => say(Verdict::No, "There is no room behind it to change: only the outside was modelled".into()),
                (Plan::Unlock, Space::HollowShell) => {
                    say(Verdict::PlanOnly, "Behind it is a hollow shell: a player would fall or see through the walls".into())
                }
                (Plan::BuildInterior, Space::Furnished | Space::Empty) => say(Verdict::PlanOnly, "A room is there already: changing it needs less".into()),
                (Plan::Unlock | Plan::UnlockAndModify | Plan::BuildInterior, Space::NoData | Space::NotEnclosed) => {
                    say(Verdict::PlanOnly, "What is behind it is not known well enough".into())
                }
                _ => {}
            }
            if plan == Plan::BuildInterior {
                if let Some(deep) = d.free_depth.filter(|f| (0.7..1.5).contains(f)) {
                    say(Verdict::No, format!("Only {deep:.2} m are free behind it"));
                }
            }
        }
    }
    let locked = !door.is_some_and(|d| d.form == Form::OpenDoorway);
    match plan {
        Plan::Unlock => need.push("door.access"),
        Plan::UnlockAndModify => {
            if locked {
                need.push("door.access");
            }
            need.extend(["interior.existing", "world.props"]);
        }
        Plan::BuildInterior => {
            if door.is_some_and(|d| d.form == Form::SeparateLeaf) {
                need.push("door.access");
            }
            need.push("interior.custom");
        }
        Plan::Replace => need.push("door.replace"),
        Plan::Leave => {}
    }
    for id in need {
        if let Some(why) = caps.why_not(id) {
            say(Verdict::PlanOnly, format!("Runtime: {why}"));
        }
    }
    o
}

/// The survey as lines for the 3D view: the outline, the way in, the place
/// looked around from and the size of the space.
pub fn overlay(s: &Survey) -> Vec<Line> {
    use eframe::egui::Color32;
    let door = match s.form {
        Form::SeparateLeaf | Form::OpenDoorway => Color32::from_rgb(110, 220, 120),
        Form::EmbeddedLeaf | Form::WideOpening => Color32::from_rgb(240, 190, 80),
        _ => Color32::from_rgb(230, 100, 90),
    };
    let space = space_color(s.space);
    let out = vodka_view3d::math::heading_forward(s.heading);
    let right = vodka_view3d::math::heading_right(s.heading + 180.0);
    let up = Vec3::Z;
    let mut lines = Vec::new();
    let mut add = |a: Vec3, b: Vec3, color: Color32| lines.push(Line { from: a.to_array(), to: b.to_array(), color, on_top: true });
    if let Some(o) = s.outline {
        let f = o.foot + out * 0.03;
        let (l, r) = (f - right * (o.width * 0.5), f + right * (o.width * 0.5));
        let h = up * o.height;
        for (a, b) in [(l, r), (r, r + h), (r + h, l + h), (l + h, l)] {
            add(a, b, door);
        }
        // An arrow from outside to the door.
        let tip = f + up * 0.05 + out * 0.15;
        add(tip + out * 1.2, tip, door);
        add(tip, tip + out * 0.3 + right * 0.2, door);
        add(tip, tip + out * 0.3 - right * 0.2, door);
    }
    if let Some(p) = s.probe {
        let c = 0.25;
        for d in [right, out, up] {
            add(p - d * c, p + d * c, space);
        }
        if let Some(z) = s.floor_inside {
            add(p, Vec3::new(p.x, p.y, z), space);
        }
        if let Some(z) = s.ceiling {
            add(p, Vec3::new(p.x, p.y, z), space);
        }
    }
    lines
}

pub fn space_color(s: Space) -> eframe::egui::Color32 {
    use eframe::egui::Color32;
    match s {
        Space::Furnished => Color32::from_rgb(110, 220, 120),
        Space::Empty => Color32::from_rgb(120, 190, 240),
        Space::HollowShell => Color32::from_rgb(240, 190, 80),
        Space::Obstructed => Color32::from_rgb(230, 100, 90),
        Space::NotEnclosed => Color32::from_rgb(190, 190, 190),
        Space::NoData => Color32::from_rgb(200, 130, 225),
    }
}

/// A click at a wall: the survey of the door there. `ray` goes from the camera.
/// `Err` says what was clicked instead.
pub fn inspect(world: &[MeshInstance], ray: &vodka_view3d::Ray) -> Result<(Survey, [f32; 3]), &'static str> {
    if world.is_empty() {
        return Err("No world geometry is loaded here. The height map has no walls or doors to inspect.");
    }
    let hit = vodka_view3d::Bvh::build(world).cast(ray, 0.0, 2000.0).ok_or("Nothing there: click on a door or a wall of the world's geometry")?;
    let heading = vodka_view3d::doorway::wall_heading(hit.normal, ray.dir).ok_or("That is a floor, the ground or a roof: click on a door or a wall")?;
    let at = hit.point.to_array();
    Ok((vodka_view3d::doorway::survey_instances(world, at, heading, Default::default()), at))
}

/// The position in the world (1 m above the foot, as places and doors are
/// kept) of a door surveyed at the scene point `at`.
pub fn position(place: [f64; 3], s: &Survey, at: [f32; 3]) -> [f64; 3] {
    let up = GROUND_BELOW_POSITION as f32;
    let foot = match (s.outline, s.floor_outside) {
        (Some(o), _) => [o.foot.x, o.foot.y, o.foot.z - o.sill],
        (None, Some(z)) => [at[0], at[1], z],
        (None, None) => [at[0], at[1], at[2] - up],
    };
    scene3d::scene_to_world(place, [foot[0], foot[1], foot[2] + up])
}

/// A door of the property at `place`, from a survey.
pub fn door_of(r: &Record, heading: f32, place: [f64; 3], label: &str) -> Door {
    let mut door = Door::new(label, [0, 1, 2].map(|k| crate::geom::snap(r.at[k] - place[k], 0.01)));
    door.heading = Some(crate::geom::snap(heading as f64, 0.1));
    door.set_survey(r);
    door
}

/// Surveys the world where `door` is and keeps the result in it. `None` when
/// nobody said which way it faces.
pub fn measure(world: &[MeshInstance], door: &mut Door, place: [f64; 3], source: &str) -> Option<Survey> {
    let heading = door.heading? as f32;
    let at_world = [0, 1, 2].map(|k| place[k] + door.offset[k]);
    let at = scene3d::world_to_scene(place, at_world);
    let s = vodka_view3d::doorway::survey_instances(world, at, heading, Default::default());
    door.set_survey(&Record::of(&s, source, at_world));
    Some(s)
}

/// The surveyed door as the 3D view shows it, for a picture without a window:
/// seen from outside and a little to the side, the building see-through.
pub fn picture(world: &[MeshInstance], s: &Survey, at: [f32; 3]) -> (vodka_view3d::Scene, vodka_view3d::Camera) {
    let scene = vodka_view3d::Scene {
        meshes: world.to_vec(),
        lines: overlay(s),
        mesh_view: scene3d::Look { xray: true, opacity: 0.35, ..Default::default() }.view(35.0),
        hide_grid: true,
        ..Default::default()
    };
    let foot = s.outline.map_or(Vec3::from(at), |o| o.foot + Vec3::Z);
    let from = s.heading + 25.0;
    let mut camera = vodka_view3d::Camera::default();
    camera.look_from(foot + vodka_view3d::math::heading_forward(from) * 8.0 + Vec3::Z * 2.0, from + 180.0);
    camera.pitch = -12.0;
    (scene, camera)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vodka_view3d::synthetic::{House, Leaf};
    use vodka_view3d::Ray;

    fn record(h: House) -> Record {
        let s = vodka_view3d::doorway::survey_instances(&h.instances(), [0.0, 0.0, 1.0], 180.0, Default::default());
        Record::of(&s, "synthetic house", [0.0; 3])
    }

    /// The table as if the runtime could do everything.
    fn able() -> Table {
        let mut t = Table::built_in();
        for c in &mut t.list {
            c.status = crate::capability::Status::Verified;
        }
        t
    }

    #[test]
    fn a_record_survives_the_file() {
        for h in [
            House { leaf: Leaf::Object, furniture: 2, ..House::default() },
            House { leaf: Leaf::Embedded, interior: false, ..House::default() },
            House { front_only: true, ..House::default() },
        ] {
            let r = record(h);
            assert_eq!(Record::from_json(&r.to_json()).as_ref(), Some(&r));
            assert!(!r.facts().is_empty());
        }
        assert_eq!(Record::from_json(&serde_json::json!({"form": "from the future", "space": "empty"})), None);
        assert_eq!(Record::from_json(&serde_json::json!("x")), None);
        for p in Plan::ALL {
            assert_eq!(Plan::parse(p.word()), Some(p));
        }
    }

    #[test]
    fn todays_runtime_unlocks_nothing() {
        // door.access is unknown in this build: no door may be offered as ready.
        let caps = Table::built_in();
        let d = record(House { leaf: Leaf::Object, furniture: 2, ..House::default() });
        for p in [Plan::Unlock, Plan::UnlockAndModify, Plan::BuildInterior, Plan::Replace] {
            let o = offer(p, Some(&d), &caps);
            assert_eq!(o.verdict, Verdict::PlanOnly, "{p:?}");
            assert!(o.reasons.iter().any(|r| r.starts_with("Runtime:")), "{p:?}: {:?}", o.reasons);
            assert_eq!(offer(p, None, &caps).verdict, Verdict::PlanOnly);
        }
        assert_eq!(offer(Plan::Leave, Some(&d), &caps), Offer { verdict: Verdict::Ready, reasons: vec![] });
    }

    #[test]
    fn geometry_rules_out_what_no_runtime_could_do() {
        let caps = able();
        let is = |p: Plan, h: House| offer(p, Some(&record(h)), &caps).verdict;
        let object = House { leaf: Leaf::Object, ..House::default() };
        assert_eq!(is(Plan::Unlock, object), Verdict::Ready);
        assert_eq!(is(Plan::UnlockAndModify, object), Verdict::Ready);
        assert_eq!(is(Plan::Unlock, House { leaf: Leaf::Embedded, ..object }), Verdict::No);
        assert_eq!(is(Plan::Unlock, House { leaf: Leaf::None, ..object }), Verdict::No, "open already");
        assert_eq!(is(Plan::Replace, House { leaf: Leaf::None, ..object }), Verdict::No);
        assert_eq!(is(Plan::UnlockAndModify, House { interior: false, ..object }), Verdict::No, "a shell has no room");
        assert_eq!(is(Plan::Unlock, House { interior: false, ..object }), Verdict::PlanOnly);
        assert_eq!(is(Plan::BuildInterior, House { interior: false, ..object }), Verdict::Ready);
        assert_eq!(is(Plan::BuildInterior, House { block_behind: 0.5, ..object }), Verdict::No);
        assert_eq!(is(Plan::BuildInterior, House { block_behind: 1.2, ..object }), Verdict::No, "1.2 m is no room");
        assert_eq!(is(Plan::Unlock, House { front_only: true, ..object }), Verdict::PlanOnly, "unknown is not a yes");
    }

    #[test]
    fn a_door_keeps_its_survey_until_it_or_the_place_moves() {
        // The house stands on scene z 0, 1 m below the place's position.
        let scene = House { leaf: Leaf::Object, ..House::default() }.instances();
        let place = [-461.0, 1223.5, 3.1];
        let at = [0.1, 0.08, 1.3];
        let s = vodka_view3d::doorway::survey_instances(&scene, at, 180.0, Default::default());
        let r = Record::of(&s, "synthetic house", position(place, &s, at));
        let mut d = door_of(&r, s.heading, place, "Front");
        assert!(d.offset[0].abs() < 0.06 && (d.offset[1] - 0.08).abs() < 0.02 && d.offset[2].abs() < 0.01, "{:?}", d.offset);
        assert_eq!(d.survey(place).as_ref().map(|r| r.form), Some(Form::SeparateLeaf));

        // Through the file and back, with the plan.
        d.plan = Plan::Unlock;
        let back = Door::from_json(d.to_json()).unwrap();
        assert_eq!(back, d);
        // A door nobody measured or planned is written as before.
        let plain = Door::new("Front", [0.0; 3]).to_json();
        assert_eq!(plain.as_object().unwrap().len(), 3);
        // A plan from a later version is kept as it is.
        let later = serde_json::json!({"label": "x", "offset": [0, 0, 0], "locked": false, "plan": "teleport"});
        assert_eq!(Door::from_json(later.clone()).unwrap().to_json(), later);

        assert!(d.survey([place[0] + 1.0, place[1], place[2]]).is_none(), "the place moved");
        d.offset[0] += 0.5;
        assert!(d.survey(place).is_none(), "the door moved");
        // Measured again where it is now: still the door, half a metre to the side.
        assert!(measure(&scene, &mut d, place, "synthetic house").is_some());
        assert!(d.survey(place).is_some());
        d.heading = None;
        assert!(measure(&scene, &mut d, place, "").is_none());
    }

    #[test]
    fn a_click_finds_the_door_and_says_what_else_was_hit() {
        let scene = House { leaf: Leaf::Object, ..House::default() }.instances();
        let toward = |x: f32, y: f32, z: f32| {
            let o = Vec3::new(2.0, -8.0, 2.0);
            Ray { origin: o, dir: (Vec3::new(x, y, z) - o).normalized() }
        };
        let (s, at) = inspect(&scene, &toward(0.1, 0.08, 1.2)).unwrap();
        assert_eq!(s.form, Form::SeparateLeaf);
        assert!(at[0].abs() < 0.2 && s.heading.abs() > 179.0);
        assert!(overlay(&s).len() >= 10);
        assert!(inspect(&scene, &toward(0.0, -3.0, 0.0)).unwrap_err().contains("ground"));
        assert!(inspect(&scene, &toward(0.0, -8.0, 40.0)).unwrap_err().contains("Nothing"));
        assert!(inspect(&[], &toward(0.0, 0.0, 1.0)).unwrap_err().contains("height map"));
    }
}

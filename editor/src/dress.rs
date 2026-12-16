//! Puts a look on a vehicle's model: paint and finish, other wheels, parts.
//! Wheels and parts are models by name. Where one is not there, nothing stands
//! in for it: the vehicle keeps its own wheels, and a part is left out.

use crate::look::{Coat, Finish, Look, Slot};
use crate::propmodels::{PropModel, Shape};
use crate::vehicles::{self, is_body};
use eframe::egui::Color32;
use std::sync::Arc;
use vodka_view3d::{MeshInstance, Shine, Vec3};

/// The piece of a vehicle that is its tyres.
const TYRES: u8 = 35;

/// What a finish is for the light.
pub fn shine(finish: Finish, color: [u8; 3]) -> Shine {
    let of = |rough, metal, coat| Shine { rough, metal, coat, turn: None };
    match finish {
        Finish::Gloss => of(0.5, 0.0, 1.0),
        Finish::Metallic => of(0.36, 0.65, 1.0),
        // Seen from the side it turns to the colour a third of the way round.
        Finish::Pearl => Shine { turn: Some([color[1], color[2], color[0]].map(|c| 0.25 + f32::from(c) / 255.0 * 0.75)), ..of(0.34, 0.5, 1.0) },
        Finish::Satin => of(0.45, 0.1, 0.0),
        Finish::Matte => of(0.95, 0.0, 0.0),
        Finish::Chrome => of(0.06, 1.0, 0.0),
    }
}

/// New paint covers the old: its picture and how worn it was. Bumps stay.
fn wear(m: &mut MeshInstance, coat: Coat) {
    let color = Color32::from_rgb(coat.color[0], coat.color[1], coat.color[2]);
    if m.color != color {
        m.texture = None;
    }
    m.color = color;
    m.material.worn = None;
    m.material.shine = Some(shine(coat.finish, coat.color));
}

fn own_color(m: &MeshInstance) -> [u8; 3] {
    [m.color.r(), m.color.g(), m.color.b()]
}

/// One wheel of a vehicle, in the vehicle's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub middle: Vec3,
    pub radius: f32,
    pub width: f32,
}

/// Finds the wheels by the shape of the tyres: how many there are and where.
pub fn wheels_of(parts: &[MeshInstance], pieces: &[(usize, u8)]) -> Vec<Wheel> {
    // Triangles that lie beside each other along the vehicle are of one wheel.
    let mut all: Vec<(Vec3, Vec3)> = Vec::new();
    for m in pieces.iter().filter(|(_, p)| *p == TYRES).filter_map(|(i, _)| parts.get(*i)) {
        let at = m.scene_positions();
        all.extend(m.data.indices.as_chunks::<3>().0.iter().map(|t| {
            let [a, b, c] = t.map(|i| at[i as usize]);
            (a.min(b).min(c), a.max(b).max(c))
        }));
    }
    all.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    // A motorcycle has them in the middle, everything else on both sides.
    let one_row = all.iter().any(|(lo, hi)| lo.x < 0.04 && hi.x > -0.04);
    let mut out = Vec::new();
    for side in if one_row { &[0.0][..] } else { &[-1.0, 1.0] } {
        let mut groups: Vec<(Vec3, Vec3)> = Vec::new();
        for (lo, hi) in all.iter().filter(|(lo, hi)| one_row || (lo.x + hi.x) * side > 0.0) {
            match groups.last_mut().filter(|g| lo.y <= g.1.y + 0.02) {
                Some(g) => *g = (g.0.min(*lo), g.1.max(*hi)),
                None => groups.push((*lo, *hi)),
            }
        }
        for (lo, hi) in groups {
            let (long, high) = (hi.y - lo.y, hi.z - lo.z);
            if high < 0.1 {
                continue;
            }
            // Two axles close together look like one long wheel.
            let n = (long / high).round().max(1.0);
            for k in 0..n as usize {
                let y = lo.y + long * (k as f32 + 0.5) / n;
                out.push(Wheel { middle: Vec3::new((lo.x + hi.x) * 0.5, y, (lo.z + hi.z) * 0.5), radius: high * 0.5, width: hi.x - lo.x });
            }
        }
    }
    out
}

/// What the parts are measured by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measures {
    pub lo: Vec3,
    pub hi: Vec3,
    /// How high the body is at its back end, on its bonnet and at its highest.
    back: f32,
    bonnet: f32,
    /// Under its front and its back.
    chin: f32,
    tail: f32,
    /// Between the wheels: from the back ones to the front ones.
    between: (f32, f32),
}

impl Measures {
    pub fn of(parts: &[MeshInstance], pieces: &[(usize, u8)]) -> Option<Measures> {
        let body: Vec<Vec3> = pieces.iter().filter(|(_, p)| is_body(*p)).filter_map(|(i, _)| parts.get(*i)).flat_map(|m| m.scene_positions()).collect();
        let first = *body.first()?;
        let (lo, hi) = body.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let long = hi.y - lo.y;
        let edges: Vec<(Vec3, Vec3)> = pieces
            .iter()
            .filter(|(_, p)| is_body(*p))
            .filter_map(|(i, _)| parts.get(*i))
            .flat_map(|m| {
                let at = m.scene_positions();
                let all = m.data.indices.as_chunks::<3>().0.iter().flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]);
                all.map(|(a, b)| (at[a as usize], at[b as usize])).collect::<Vec<_>>()
            })
            .collect();
        // The highest or lowest point of a stretch of it, from 0 at the back to
        // 1. Large flat pieces have no corner there: their edges are cut.
        let edge = |from: f32, to: f32, top: bool| {
            let (from, to) = (lo.y + from * long, lo.y + to * long);
            let part = edges.iter().filter(|(a, b)| a.y.max(b.y) >= from && a.y.min(b.y) <= to).flat_map(|(a, b)| {
                let at = |y: f32| if a.y == b.y { [a.z, b.z] } else { [a.z + (b.z - a.z) * ((y.clamp(a.y.min(b.y), a.y.max(b.y)) - a.y) / (b.y - a.y)); 2] };
                let ([p, _], [_, q]) = (at(from), at(to));
                [p, q]
            });
            if top {
                part.fold(f32::NEG_INFINITY, f32::max)
            } else {
                part.fold(f32::INFINITY, f32::min)
            }
        };
        let or = |v: f32, other: f32| if v.is_finite() { v } else { other };
        let wheels = wheels_of(parts, pieces);
        let front = wheels.iter().filter(|w| w.middle.y > (lo.y + hi.y) * 0.5).map(|w| w.middle.y - w.radius).fold(f32::INFINITY, f32::min);
        let rear = wheels.iter().filter(|w| w.middle.y < (lo.y + hi.y) * 0.5).map(|w| w.middle.y + w.radius).fold(f32::NEG_INFINITY, f32::max);
        Some(Measures {
            lo,
            hi,
            back: or(edge(0.0, 0.1, true), hi.z),
            bonnet: or(edge(0.74, 0.9, true), hi.z),
            chin: or(edge(0.93, 1.0, false), lo.z),
            tail: or(edge(0.0, 0.07, false), lo.z),
            between: (or(rear, lo.y + long * 0.3), or(front, hi.y - long * 0.3)),
        })
    }

    /// Where a part of this kind sits at first.
    pub fn mount(&self, slot: Slot) -> Vec3 {
        let x = (self.lo.x + self.hi.x) * 0.5;
        let long = self.hi.y - self.lo.y;
        let middle = (self.lo.y + self.hi.y) * 0.5;
        match slot {
            Slot::Spoiler => Vec3::new(x, self.lo.y + 0.16, self.back),
            Slot::FrontBumper => Vec3::new(x, self.hi.y - 0.12, self.chin),
            Slot::RearBumper | Slot::Exhaust => Vec3::new(x, self.lo.y + 0.1, self.tail),
            Slot::Skirts => Vec3::new(x, (self.between.0 + self.between.1) * 0.5, self.lo.z),
            Slot::Bonnet => Vec3::new(x, self.hi.y - long * 0.18, self.bonnet),
            Slot::Roof => Vec3::new(x, middle - long * 0.05, self.hi.z),
            Slot::Mirrors | Slot::Lights | Slot::Interior | Slot::Other => Vec3::new(x, middle, self.hi.z),
        }
    }
}

/// The models a look names.
pub fn models_of(look: &Look) -> impl Iterator<Item = &str> {
    let wheels = look.wheels.iter().map(|w| w.model.as_str());
    wheels.chain(look.parts.iter().map(|p| p.model.as_str())).filter(|m| !m.is_empty())
}

/// The model in this look, standing where the model stands. `find` gives the
/// models it names; one that is not there (yet) is left out.
pub fn dressed(model: &PropModel, paint: Option<[u8; 3]>, look: &Look, find: &dyn Fn(&str) -> Option<(Arc<PropModel>, Shape)>) -> Vec<MeshInstance> {
    let mut parts: Vec<MeshInstance> = model.placed([0.0; 3], 0.0).collect();
    let pieces = &model.pieces;
    let body = Coat { color: paint.unwrap_or(vehicles::WHITE), finish: look.finish.unwrap_or_default() };
    // One that was brought in has colours of its own, the game's come without.
    let bare = !model.own;
    let repaint = bare || paint.is_some() || look.finish.is_some();
    if bare {
        vehicles::paint(&mut parts, pieces, body.color);
    }
    let wheels = if look.wheels.is_some() { wheels_of(&parts, pieces) } else { Vec::new() };
    let mut gone = vec![false; parts.len()];
    for &(i, piece) in pieces {
        let Some(p) = parts.get_mut(i).filter(|p| !p.surface.blends()) else { continue };
        if is_body(piece) {
            if repaint {
                wear(p, if paint.is_some() || bare { body } else { Coat { color: own_color(p), ..body } });
            }
        } else if piece == TYRES {
            gone[i] = look.wheels.as_ref().is_some_and(|w| !w.model.is_empty()) && !wheels.is_empty();
        } else if let Some(trim) = look.trim.filter(|_| !(42..=57).contains(&piece)) {
            wear(p, trim);
        }
    }

    let mut out = Vec::new();
    if let Some(w) = &look.wheels {
        let size = w.size as f32;
        let found = if w.model.is_empty() { None } else { find(&w.model) };
        if found.is_none() {
            // Their own ones stay until the others are there.
            gone.fill(false);
            for &(i, _) in pieces.iter().filter(|(_, p)| *p == TYRES) {
                let Some(p) = parts.get_mut(i) else { continue };
                // Each about the middle of the wheel it is nearest to.
                let (lo, hi) = p.scene_positions().iter().fold((Vec3::new(9e9, 9e9, 9e9), Vec3::new(-9e9, -9e9, -9e9)), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
                let middle = (lo + hi) * 0.5;
                let one = wheels.iter().any(|w| (w.middle - middle).length() < 0.2);
                if one && size != 1.0 {
                    p.basis = Some(p.axes().map(|a| (a * size).to_array()));
                    p.offset = (middle + (Vec3::from(p.offset) - middle) * size).to_array();
                }
                if let Some(c) = w.coat {
                    wear(p, c);
                }
            }
        }
        for at in &wheels {
            let right = at.middle.x >= 0.0;
            let r = at.radius * size;
            if let Some((m, shape)) = &found {
                // As large as the wheel it stands for, its outside to the outside.
                let heading = if right { 0.0 } else { 180.0 };
                let fit = 2.0 * r / shape.size[2].max(0.05);
                let shift = Vec3::from(shape.shift(heading)) * fit;
                for mut p in m.placed([0.0; 3], heading) {
                    p.basis = Some(p.axes().map(|a| (a * fit).to_array()));
                    p.offset = (Vec3::from(p.offset) * fit + at.middle - shift).to_array();
                    if let Some(c) = w.coat {
                        wear(&mut p, c);
                    }
                    out.push(p);
                }
            }
        }
    }
    for part in &look.parts {
        let at = part.offset.map(|v| v as f32);
        let first = out.len();
        if let Some((m, _)) = find(&part.model) {
            out.extend(m.placed(at, part.heading as f32));
        }
        if part.painted {
            out[first..].iter_mut().for_each(|p| wear(p, body));
        }
    }
    let mut keep = gone.iter().map(|g| !g);
    parts.retain(|_| keep.next().unwrap_or(true));
    parts.extend(out);
    parts
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::look::{Part, Wheels};
    use vodka_view3d::{Material, MeshData, Surface};

    #[derive(Default)]
    struct Solid(MeshData);

    impl Solid {
        /// A flat piece with its edge in order.
        fn face(&mut self, edge: &[Vec3]) {
            let n = (edge[1] - edge[0]).cross(edge[2] - edge[0]).normalized().to_array();
            let first = self.0.positions.len() as u32;
            self.0.positions.extend(edge.iter().map(|p| p.to_array()));
            self.0.normals.extend(edge.iter().map(|_| n));
            self.0.indices.extend((2..edge.len() as u32).flat_map(|k| [first, first + k - 1, first + k]));
        }

        /// A convex outline (front, up) drawn out from `x0` to `x1`.
        fn bar(&mut self, outline: &[[f32; 2]], x0: f32, x1: f32) {
            let at = |x: f32, p: [f32; 2]| Vec3::new(x, p[0], p[1]);
            for (k, p) in outline.iter().enumerate() {
                let q = outline[(k + 1) % outline.len()];
                self.face(&[at(x0, *p), at(x1, *p), at(x1, q), at(x0, q)]);
            }
            for x in [x0, x1] {
                self.face(&outline.iter().map(|p| at(x, *p)).collect::<Vec<_>>());
            }
        }

        fn block(&mut self, lo: [f32; 3], hi: [f32; 3]) {
            self.bar(&[[lo[1], lo[2]], [hi[1], lo[2]], [hi[1], hi[2]], [lo[1], hi[2]]], lo[0], hi[0]);
        }

        /// An outline (along the axle, away from it) turned round the axle x.
        fn turned(&mut self, outline: &[[f32; 2]], around: u32) {
            for k in outline.windows(2) {
                let (a, b) = (k[0], k[1]);
                let lean = Vec3::new(-(b[1] - a[1]), b[0] - a[0], 0.0).normalized();
                let first = self.0.positions.len() as u32;
                for i in 0..=around {
                    let (s, c) = (i as f32 / around as f32 * std::f32::consts::TAU).sin_cos();
                    for p in [a, b] {
                        self.0.positions.push([p[0], p[1] * c, p[1] * s]);
                        self.0.normals.push([lean.x, lean.y * c, lean.y * s]);
                    }
                }
                self.0.indices.extend((0..around).flat_map(|i| {
                    let f = first + i * 2;
                    [f, f + 1, f + 2, f + 1, f + 3, f + 2]
                }));
            }
        }
    }

    fn instance(id: u64, data: Arc<MeshData>, at: Vec3, heading: f32) -> MeshInstance {
        MeshInstance {
            id,
            version: 1,
            data,
            offset: at.to_array(),
            heading,
            basis: None,
            surface: Surface::Solid,
            color: Color32::from_gray(40),
            texture: None,
            material: Material { shine: Some(shine(Finish::Satin, [40; 3])), ..Default::default() },
        }
    }

    /// A made-up car: a low body with a cabin, trim, and four round tyres.
    pub fn made_up_car() -> PropModel {
        let mut parts = Vec::new();
        let mut pieces = Vec::new();
        let mut add = |data: MeshData, at: Vec3, piece: u8| {
            pieces.push((parts.len(), piece));
            parts.push(MeshInstance { material: Material::default(), ..instance(100 + parts.len() as u64, Arc::new(data), at, 0.0) });
        };
        let mut body = Solid::default();
        body.bar(&[[-2.1, 0.3], [2.1, 0.25], [2.15, 0.6], [1.0, 0.85], [-2.1, 0.95]], -0.7, 0.7);
        body.bar(&[[-1.5, 0.9], [0.9, 0.8], [0.1, 1.35], [-1.1, 1.4]], -0.6, 0.6);
        add(body.0, Vec3::ZERO, 0);
        let mut grille = Solid::default();
        grille.block([-0.5, 2.1, 0.35], [0.5, 2.18, 0.5]);
        add(grille.0, Vec3::ZERO, 70);
        for (x, y) in [(-0.8, 1.3), (0.8, 1.3), (-0.8, -1.3), (0.8, -1.3)] {
            let mut t = Solid::default();
            t.turned(&[[-0.1, 0.0], [-0.1, 0.32], [0.1, 0.32], [0.1, 0.0]], 24);
            add(t.0, Vec3::new(x, y, 0.32), TYRES);
        }
        PropModel::made(parts, pieces)
    }

    fn nothing(_: &str) -> Option<(Arc<PropModel>, Shape)> {
        None
    }

    fn bounds(m: &MeshInstance) -> (Vec3, Vec3) {
        m.scene_positions().iter().fold((Vec3::new(9e9, 9e9, 9e9), Vec3::new(-9e9, -9e9, -9e9)), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }

    #[test]
    fn the_wheels_are_found_by_their_tyres() {
        let car = made_up_car();
        let parts: Vec<_> = car.placed([0.0; 3], 0.0).collect();
        let w = wheels_of(&parts, &car.pieces);
        assert_eq!(w.len(), 4);
        for w in &w {
            assert!(
                (w.radius - 0.32).abs() < 0.005
                    && (w.width - 0.2).abs() < 0.005
                    && (w.middle.x.abs() - 0.8).abs() < 0.01
                    && (w.middle.y.abs() - 1.3).abs() < 0.01,
                "{w:?}"
            );
        }
        // All in one mesh, with two axles close together at the back.
        let mut all = Solid::default();
        for (x, y) in [(-0.8, 1.3), (0.8, 1.3), (-0.8, -1.0), (0.8, -1.0), (-0.8, -1.66), (0.8, -1.66)] {
            let mut t = Solid::default();
            t.turned(&[[-0.1, 0.2], [-0.1, 0.32], [0.1, 0.32]], 24);
            let first = all.0.positions.len() as u32;
            all.0.positions.extend(t.0.positions.iter().map(|p| [p[0] + x, p[1] + y, p[2] + 0.32]));
            all.0.normals.extend(&t.0.normals);
            all.0.indices.extend(t.0.indices.iter().map(|i| i + first));
        }
        let one = instance(1, Arc::new(all.0), Vec3::ZERO, 0.0);
        let w = wheels_of(&[one], &[(0, TYRES)]);
        assert_eq!(w.len(), 6, "{w:?}");
        assert!(w.iter().any(|w| (w.middle.y + 1.66).abs() < 0.03) && w.iter().any(|w| (w.middle.y + 1.0).abs() < 0.03), "{w:?}");
        assert!(wheels_of(&parts, &[]).is_empty());
    }

    #[test]
    fn a_part_starts_where_its_kind_belongs() {
        let car = made_up_car();
        let parts: Vec<_> = car.placed([0.0; 3], 0.0).collect();
        let m = Measures::of(&parts, &car.pieces).unwrap();
        let on = |slot| m.mount(slot);
        assert!(on(Slot::Spoiler).y < -1.8 && (on(Slot::Spoiler).z - 0.95).abs() < 0.02);
        assert!(on(Slot::FrontBumper).y > 1.9 && (on(Slot::Roof).z - 1.4).abs() < 0.01);
        assert!(Slot::ALL.iter().all(|s| on(*s).x.abs() < 0.01 && on(*s).y.abs() < 2.5 && (0.15..1.6).contains(&on(*s).z)));
    }

    #[test]
    fn a_look_is_put_on() {
        let car = made_up_car();
        let plain = dressed(&car, None, &Look::default(), &nothing);
        assert_eq!(plain.len(), 6);
        assert_eq!(plain[0].color, Color32::WHITE);
        assert!(plain[0].material.shine.is_some() && plain[1].material.shine.is_none());

        let trim = Coat { color: [10, 20, 30], finish: Finish::Chrome };
        let mut look = Look { finish: Some(Finish::Matte), trim: Some(trim), ..Default::default() };
        look.parts.push(Part { slot: Slot::Spoiler, model: "wing".into(), offset: [0.0, -1.9, 0.95], heading: 0.0, painted: true });
        look.parts.push(Part { slot: Slot::Other, model: "prop_not_there".into(), offset: [0.0; 3], heading: 0.0, painted: false });
        let mut blade = Solid::default();
        blade.block([-0.6, -0.1, 0.0], [0.6, 0.1, 0.05]);
        let mut hub = Solid::default();
        hub.block([0.0, -0.5, 0.0], [0.4, 0.5, 1.0]);
        let one = |id, s: Solid| Arc::new(PropModel::made(vec![instance(id, Arc::new(s.0), Vec3::ZERO, 0.0)], Vec::new()));
        let (wing, wheel) = (one(8, blade), one(7, hub));
        let find = |n: &str| match n {
            "wing" => Some((wing.clone(), Shape { size: [1.2, 0.2, 0.05], middle: [0.0, 0.0, 0.025] })),
            "wheel" => Some((wheel.clone(), Shape { size: [0.4, 1.0, 1.0], middle: [0.2, 0.0, 0.5] })),
            _ => None,
        };
        let all = dressed(&car, Some([200, 30, 10]), &look, &find);
        assert_eq!(all.len(), 6 + 1, "what is not there is left out, and nothing stands in for it");
        assert_eq!((all[0].color, all[1].color, all[6].color), (Color32::from_rgb(200, 30, 10), Color32::from_rgb(10, 20, 30), all[0].color));
        assert_eq!(all[0].material.shine, Some(shine(Finish::Matte, [200, 30, 10])));
        let (lo, hi) = bounds(&all[6]);
        assert!((lo.z - 0.95).abs() < 1e-3 && (lo.y + 2.0).abs() < 1e-3 && (hi.x - 0.6).abs() < 1e-3, "{lo:?} {hi:?}");

        // A model takes the wheel's size and turns its outside out.
        look.wheels = Some(Wheels { model: "wheel".into(), coat: None, size: 1.1 });
        let all = dressed(&car, None, &look, &find);
        assert_eq!(all.len(), 2 + 4 + 1);
        for (p, w) in all[2..6].iter().zip(wheels_of(&car.placed([0.0; 3], 0.0).collect::<Vec<_>>(), &car.pieces)) {
            let (lo, hi) = bounds(p);
            assert!(((lo + hi) * 0.5 - w.middle).length() < 0.01 && (hi.z - lo.z - 0.704).abs() < 0.01, "{lo:?} {hi:?} {w:?}");
        }
        assert!(all[2..6].iter().all(|p| p.id == 7), "one mesh for all four");
        // Not there yet: the vehicle keeps its own, in the colour that was chosen.
        look.wheels = Some(Wheels { model: "prop_wheel".into(), coat: Some(trim), size: 0.9 });
        let all = dressed(&car, None, &look, &find);
        assert_eq!(all.len(), 6 + 1);
        let (lo, hi) = bounds(&all[2]);
        assert!((hi.z - lo.z - 0.576).abs() < 0.01 && all[2].color == Color32::from_rgb(10, 20, 30));
        assert_eq!(models_of(&look).collect::<Vec<_>>(), ["prop_wheel", "wing", "prop_not_there"]);
    }

    /// The made-up car in every finish, to be looked at with MAPMASTER_SHOTS.
    #[test]
    #[ignore = "requires a GPU and a windowless GL context"]
    fn looks_can_be_told_apart() {
        let car = made_up_car();
        let scenes = Finish::ALL.into_iter().map(|finish| {
            let look = Look { finish: Some(finish), ..Default::default() };
            vodka_view3d::Scene { meshes: dressed(&car, Some([170, 26, 30]), &look, &nothing), hide_grid: true, ..Default::default() }
        });
        let style = vodka_view3d::Style { shadows: vodka_view3d::Shadows::Fine, ..Default::default() };
        let angle = crate::photo::Angle { name: "back", heading: 40.0, pitch: -16.0 };
        let all = crate::photo::portraits(scenes, &angle, &style, [480, 320]).unwrap();
        if let Some(d) = std::env::var_os("MAPMASTER_SHOTS") {
            crate::photo::sheet(&all, [480, 320], 3).save(std::path::Path::new(&d).join("looks.png")).unwrap();
        }
        let raw: Vec<_> = all.iter().map(|i| i.as_ref().unwrap().as_raw()).collect();
        for k in 1..raw.len() {
            let changed = raw[0].iter().zip(raw[k]).filter(|(a, b)| a.abs_diff(**b) > 12).count();
            assert!(changed > 8_000, "{k}: {changed}");
        }
    }
}

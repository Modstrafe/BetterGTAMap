//! The game's own collision around a place: what stops people, vehicles and
//! bullets, as it comes with a world scene after the interiors.
//!
//! ```text
//! magic   : "MMSOLIDS"
//! u32 group_count
//!   per group: u32 what it is, u32 material (highest bit: of an object that
//!              stands there, not of the map),
//!              u32 vcount, vcount * (f32 x, y, z) in the world,
//!              u32 icount, icount * u32 index
//! ```

use eframe::egui::Color32;
use std::sync::Arc;
use vodka_view3d::{Bvh, MeshData, MeshInstance, Ray, Surface, Vec3};

/// Bits of "what it is". They are those of this engine's older games; the
/// heights measured in this one agree (see docs/world-format.md).
const BULLETS: u32 = 1 << 1;
const PEOPLE: u32 = 1 << 2;
const VEHICLES: u32 = 1 << 5;
/// What an ordinary wall stops.
pub const ALL_STOP: u32 = BULLETS | PEOPLE | VEHICLES;

/// Triangles of what is the same thing and of the same material.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub flags: u32,
    pub material: u32,
    /// Of an object that stands there, not of the map itself.
    pub thing: bool,
    /// In the world.
    pub verts: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// Whose way it is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stops {
    #[default]
    People,
    Vehicles,
    Bullets,
    /// Anything, also what is there only to be known about.
    All,
}

impl Stops {
    pub const EACH: [(Stops, &'static str); 4] =
        [(Stops::People, "people"), (Stops::Vehicles, "vehicles"), (Stops::Bullets, "bullets"), (Stops::All, "everything")];

    pub fn holds(self, flags: u32) -> bool {
        match self {
            Stops::People => flags & PEOPLE != 0,
            Stops::Vehicles => flags & VEHICLES != 0,
            Stops::Bullets => flags & BULLETS != 0,
            Stops::All => true,
        }
    }
}

/// How collision is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Off,
    /// Laid over what one sees.
    Over,
    /// Instead of it.
    Only,
}

/// What a group is, by its colour in the view.
fn class(flags: u32) -> usize {
    match (flags & PEOPLE != 0, flags & BULLETS != 0, flags & VEHICLES != 0) {
        (true, true, _) => 0,
        (true, false, _) => 1,
        (false, true, _) => 2,
        (false, false, true) => 3,
        _ => 4,
    }
}

/// Colour and meaning of each [`class`].
pub const LEGEND: [(Color32, &str); 5] = [
    (Color32::from_rgb(70, 160, 200), "stops people and bullets"),
    (Color32::from_rgb(230, 140, 50), "stops people, lets bullets through"),
    (Color32::from_rgb(170, 100, 210), "stops bullets only"),
    (Color32::from_rgb(220, 200, 70), "stops vehicles only"),
    (Color32::from_rgb(130, 130, 130), "for neither: volumes, plants, sound"),
];

/// How far away something can be clicked, metres.
const REACH: f32 = 5000.0;

/// Mesh ids of collision: far from those of models and map tiles.
const FIRST_ID: u64 = 0x5011_D000_0000_0000;

/// The collision of a loaded world, and the meshes made of it last.
#[derive(Default)]
pub struct Collision {
    pub solids: Vec<Solid>,
    made: Option<((Stops, bool), Vec<(usize, Arc<MeshData>)>)>,
    /// Shows only what belongs to the map, not what stands on it.
    pub map_only: bool,
    /// Origin of the meshes' vertices.
    origin: [f32; 3],
    version: u64,
    /// What stops people, around `origin`, to find what is clicked.
    people: Option<Bvh>,
    /// The same of the map alone; `None` where nothing else stops people.
    map: Option<Bvh>,
}

/// Steeper than this one does not stand on it.
const STEEP: f32 = 0.5;

/// What a ray met, and which way that faces.
pub type Met = (Vec3, Vec3);

/// The nearer of two to where the ray starts.
pub fn nearer(ray: &Ray, a: Option<Met>, b: Option<Met>) -> Option<Met> {
    let away = |m: &Met| (m.0 - ray.origin).length();
    a.into_iter().chain(b).min_by(|a, b| away(a).total_cmp(&away(b)))
}

/// Where something put at what the ray meets would stand: there, or at the foot
/// of a wall. What is higher than `top` is looked through.
pub fn stand(ray: &Ray, top: Option<f32>, cast: impl Fn(&Ray) -> Option<Met>) -> Option<[f32; 3]> {
    let mut ray = Ray { origin: ray.origin, dir: ray.dir };
    if let Some(top) = top.filter(|t| ray.origin.z > *t) {
        if ray.dir.z >= 0.0 {
            return None;
        }
        ray.origin = ray.origin + ray.dir * ((top - ray.origin.z) / ray.dir.z);
    }
    let mut met = cast(&ray)?;
    if met.1.z.abs() < STEEP {
        met = cast(&Ray { origin: met.0 - ray.dir * 0.05, dir: Vec3::new(0.0, 0.0, -1.0) })?;
    }
    Some(met.0.to_array())
}

/// The collision of one model, standing at its own origin.
pub struct OfModel {
    people: Bvh,
    /// What is shown of it for each of [`Stops::EACH`].
    shown: [Vec<(usize, Arc<MeshData>)>; Stops::EACH.len()],
    id: u64,
}

impl OfModel {
    /// `None` for a model without any.
    pub fn new(solids: Vec<Solid>) -> Option<OfModel> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        if solids.is_empty() {
            return None;
        }
        let shown = Stops::EACH.map(|(stops, _)| by_class(solids.iter().filter(|s| stops.holds(s.flags)), [0.0; 3]));
        let one = |(class, data): &(usize, Arc<MeshData>)| instance(0, 0, *class, data, Show::Only);
        let people: Vec<_> = shown[Stops::People as usize].iter().map(one).collect();
        Some(OfModel { people: Bvh::build(&people), shown, id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) })
    }

    /// Whether people are stopped by it.
    pub fn stops_people(&self) -> bool {
        !self.people.is_empty()
    }

    /// What the ray meets of it when it stands at `at`, turned by `heading`.
    pub fn cast(&self, ray: &Ray, at: [f32; 3], heading: f32) -> Option<Met> {
        let at = Vec3::from(at);
        let own = Ray { origin: (ray.origin - at).rotated_z(-heading), dir: ray.dir.rotated_z(-heading) };
        let hit = self.people.cast(&own, 0.0, REACH)?;
        Some((hit.point.rotated_z(heading) + at, hit.normal.rotated_z(heading)))
    }

    /// For the view, standing at `at` and turned by `heading`.
    pub fn instances(&self, stops: Stops, show: Show, at: [f32; 3], heading: f32) -> impl Iterator<Item = MeshInstance> + '_ {
        let shown: &[_] = if show == Show::Off { &[] } else { &self.shown[stops as usize] };
        // Away from the world's, which take the first few.
        let first = FIRST_ID + (self.id << 8) + ((stops as u64) << 4);
        shown.iter().map(move |(class, data)| MeshInstance { offset: at, heading, ..instance(first, 1, *class, data, show) })
    }
}

/// One class of collision as it is drawn, at the origin.
fn instance(first_id: u64, version: u64, class: usize, data: &Arc<MeshData>, show: Show) -> MeshInstance {
    let c = LEGEND[class].0;
    MeshInstance {
        id: first_id + class as u64,
        version,
        data: data.clone(),
        offset: [0.0; 3],
        heading: 0.0,
        basis: None,
        surface: if show == Show::Over { Surface::Decal } else { Surface::Solid },
        color: if show == Show::Over { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 130) } else { c },
        texture: None,
        material: Default::default(),
    }
}

/// One mesh for each class, around `origin`. Normals are left out: the view
/// then shades each triangle by the way it faces.
fn by_class<'a>(solids: impl Iterator<Item = &'a Solid>, origin: [f32; 3]) -> Vec<(usize, Arc<MeshData>)> {
    let mut by: [MeshData; LEGEND.len()] = Default::default();
    for s in solids {
        let m = &mut by[class(s.flags)];
        let first = m.positions.len() as u32;
        m.positions.extend(s.verts.iter().map(|v| [0, 1, 2].map(|k| v[k] - origin[k])));
        m.indices.extend(s.indices.iter().map(|i| i + first));
    }
    let full = by.into_iter().enumerate().filter(|(_, m)| !m.indices.is_empty());
    full.map(|(k, mut m)| {
        m.normals = vec![[0.0; 3]; m.positions.len()];
        (k, Arc::new(m))
    })
    .collect()
}

impl Collision {
    /// Takes a moment: made in the thread that loads the world.
    pub fn new(solids: Vec<Solid>, origin: [f32; 3]) -> Collision {
        // Two worlds must not be taken for the same on the GPU.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let mut c = Collision {
            solids,
            made: None,
            map_only: false,
            origin,
            version: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            people: None,
            map: None,
        };
        if c.triangles(Stops::People) > 0 {
            let around_origin = [origin[0] as f64, origin[1] as f64, origin[2] as f64];
            let m: Vec<_> = c.instances(Stops::People, Show::Only, around_origin).into_iter().map(|i| MeshInstance { offset: [0.0; 3], ..i }).collect();
            c.people = Some(Bvh::build(&m));
            if c.has_things() {
                c.map_only = true;
                let m: Vec<_> = c.instances(Stops::People, Show::Only, around_origin).into_iter().map(|i| MeshInstance { offset: [0.0; 3], ..i }).collect();
                c.map = Some(Bvh::build(&m));
                c.map_only = false;
            }
        }
        c
    }

    /// What that stops people the ray meets, in the scene of the place at `place`.
    pub fn cast(&self, ray: &Ray, place: [f64; 3]) -> Option<Met> {
        self.cast_at(self.people.as_ref(), ray, place)
    }

    /// The same without objects: walls and ground, but no door leaf.
    pub fn cast_map(&self, ray: &Ray, place: [f64; 3]) -> Option<Met> {
        self.cast_at(self.map.as_ref().or(self.people.as_ref()), ray, place)
    }

    fn cast_at(&self, what: Option<&Bvh>, ray: &Ray, place: [f64; 3]) -> Option<Met> {
        let shift = Vec3::from(crate::scene3d::world_to_scene(place, self.origin.map(|v| v as f64)));
        let hit = what?.cast(&Ray { origin: ray.origin - shift, dir: ray.dir }, 0.0, REACH)?;
        Some((hit.point + shift, hit.normal))
    }

    pub fn is_empty(&self) -> bool {
        self.solids.is_empty()
    }

    pub fn triangles(&self, stops: Stops) -> usize {
        self.shown(stops).map(|s| s.indices.len() / 3).sum()
    }

    fn shown(&self, stops: Stops) -> impl Iterator<Item = &Solid> {
        let map_only = self.map_only;
        self.solids.iter().filter(move |s| stops.holds(s.flags) && !(map_only && s.thing))
    }

    /// Whether objects have brought any.
    pub fn has_things(&self) -> bool {
        self.solids.iter().any(|s| s.thing)
    }

    /// Whether any of what stops these is of the n-th kind of [`LEGEND`].
    pub fn has(&self, stops: Stops, n: usize) -> bool {
        self.shown(stops).any(|s| class(s.flags) == n)
    }

    /// The collision that stops these, for the view of a place at `place`.
    pub fn instances(&mut self, stops: Stops, show: Show, place: [f64; 3]) -> Vec<MeshInstance> {
        if show == Show::Off {
            return Vec::new();
        }
        let offset = crate::scene3d::world_to_scene(place, self.origin.map(|v| v as f64));
        let version = self.version * 8 + stops as u64 + if self.map_only { 4 } else { 0 };
        self.meshes(stops).iter().map(|(class, data)| MeshInstance { offset, ..instance(FIRST_ID, version, *class, data, show) }).collect()
    }

    /// One mesh for each class of what stops these.
    fn meshes(&mut self, stops: Stops) -> &[(usize, Arc<MeshData>)] {
        if self.made.as_ref().is_none_or(|m| m.0 != (stops, self.map_only)) {
            self.made = Some(((stops, self.map_only), by_class(self.shown(stops), self.origin)));
        }
        self.made.as_ref().map_or(&[], |m| &m.1)
    }
}

/// The groups with the magic, as [`parse`] reads them.
pub fn to_bytes(solids: &[Solid]) -> Vec<u8> {
    let mut b = b"MMSOLIDS".to_vec();
    b.extend((solids.len() as u32).to_le_bytes());
    for s in solids {
        b.extend(s.flags.to_le_bytes());
        b.extend((s.material & !(1 << 31) | u32::from(s.thing) << 31).to_le_bytes());
        b.extend((s.verts.len() as u32).to_le_bytes());
        b.extend(s.verts.iter().flatten().flat_map(|v| v.to_le_bytes()));
        b.extend((s.indices.len() as u32).to_le_bytes());
        b.extend(s.indices.iter().flat_map(|i| i.to_le_bytes()));
    }
    b
}

/// Reads the groups after the magic. `None`: the data ends too early or says
/// what cannot be.
pub fn parse(b: &[u8]) -> Option<Vec<Solid>> {
    let mut at = 0usize;
    let mut take = |n: usize| {
        let s = b.get(at..at.checked_add(n)?)?;
        at += n;
        Some(s)
    };
    let u = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let groups = u(take(4)?);
    let mut out = Vec::new();
    for _ in 0..groups {
        let h = take(12)?;
        let verts: Vec<[f32; 3]> =
            take((u(&h[8..]) as usize).checked_mul(12)?)?.chunks_exact(12).map(|c| [0, 4, 8].map(|k| f32::from_bits(u(&c[k..])))).collect();
        let n = u(take(4)?) as usize;
        let indices: Vec<u32> = take(n.checked_mul(4)?)?.chunks_exact(4).map(u).collect();
        if !n.is_multiple_of(3) || indices.iter().any(|i| *i as usize >= verts.len()) || verts.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let material = u(&h[4..]);
        out.push(Solid { flags: u(h), material: material & !(1 << 31), thing: material >> 31 == 1, verts, indices });
    }
    (at == b.len()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(flags: u32, z: f32) -> Solid {
        Solid { flags, material: 7, thing: false, verts: vec![[10.0, 20.0, z], [11.0, 20.0, z], [10.0, 21.0, z]], indices: vec![0, 1, 2] }
    }

    fn bytes(v: &[Solid]) -> Vec<u8> {
        let mut b = (v.len() as u32).to_le_bytes().to_vec();
        for s in v {
            [s.flags, s.material | (s.thing as u32) << 31, s.verts.len() as u32].iter().for_each(|v| b.extend(v.to_le_bytes()));
            s.verts.iter().flatten().for_each(|v| b.extend(v.to_le_bytes()));
            b.extend((s.indices.len() as u32).to_le_bytes());
            s.indices.iter().for_each(|v| b.extend(v.to_le_bytes()));
        }
        b
    }

    #[test]
    fn groups_are_read_whole_or_not_at_all() {
        let v = vec![group(0x3e, 1.0), Solid { thing: true, ..group(0x2, 2.0) }];
        let b = bytes(&v);
        assert_eq!(parse(&b), Some(v.clone()));
        for n in 0..b.len() {
            assert_eq!(parse(&b[..n]), None, "{n}");
        }
        let mut bad = v.clone();
        bad[1].indices[2] = 3;
        assert_eq!(parse(&bytes(&bad)), None);
        bad[1] = group(2, f32::NAN);
        assert_eq!(parse(&bytes(&bad)), None);
        assert_eq!(parse(&[0; 4]), Some(vec![]));
        assert_eq!(parse(&[0xff; 16]), None);
    }

    #[test]
    fn things_stand_on_what_stops_people() {
        // A floor at 5, a shelf at 6 on it, a roof at 8, a wall at x = 14, all
        // in the world; and a pane at 7 that stops bullets only.
        let flat = |flags, x: [f32; 2], y: [f32; 2], z: f32| Solid {
            flags,
            material: 1,
            thing: false,
            verts: vec![[x[0], y[0], z], [x[1], y[0], z], [x[1], y[1], z], [x[0], y[1], z]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let wall = Solid {
            flags: 0x3e,
            material: 1,
            thing: false,
            verts: vec![[14.0, 10.0, 5.0], [14.0, 30.0, 5.0], [14.0, 30.0, 8.0], [14.0, 10.0, 8.0]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let all = [0.0, 20.0];
        let c = Collision::new(
            vec![
                flat(0x3e, all, [10.0, 30.0], 5.0),
                flat(0x3c, [11.0, 12.0], [19.0, 21.0], 6.0),
                flat(0x3e, all, [10.0, 30.0], 8.0),
                flat(0x02, all, [10.0, 30.0], 7.0),
                wall,
            ],
            [10.0, 20.0, 5.0],
        );
        let place = [10.0, 20.0, 6.0];
        let cast = |from: [f32; 3], to: [f32; 3], top| {
            let d = Vec3::from(to) - Vec3::from(from);
            stand(&Ray { origin: from.into(), dir: d * (1.0 / d.length()) }, top, |r| c.cast(r, place)).map(|p| p.map(|v| (v * 100.0).round() / 100.0))
        };
        // The floor is 1 m under the place, which is 0 in the scene.
        assert_eq!(cast([0.0, 0.0, 1.6], [-2.0, 0.0, 0.0], None), Some([-2.0, 0.0, 0.0]));
        assert_eq!(cast([0.0, 0.0, 1.6], [1.5, 0.0, 1.0], None), Some([1.5, 0.0, 1.0]), "on the shelf");
        assert_eq!(cast([0.0, 5.0, 1.6], [4.0, 5.0, 1.6], None), Some([3.95, 5.0, 0.0]), "at the foot of the wall");
        // From above: the roof, or what is under it when the storey is cut out.
        assert_eq!(cast([-2.0, 0.0, 50.0], [-2.0, 0.0, 0.0], None), Some([-2.0, 0.0, 3.0]));
        assert_eq!(cast([-2.0, 0.0, 50.0], [-2.0, 0.0, 0.0], Some(2.9)), Some([-2.0, 0.0, 0.0]));
        assert_eq!(cast([-2.0, 0.0, 50.0], [-2.0, 0.0, 90.0], Some(2.9)), None);
        assert_eq!(cast([40.0, 0.0, 9.0], [40.0, 0.0, 0.0], None), None, "nothing there");
        assert!(Collision::default().cast(&Ray { origin: Vec3::ZERO, dir: Vec3::X }, place).is_none());
    }

    #[test]
    fn a_model_stops_the_ray_where_it_stands_and_as_it_is_turned() {
        // A table top 2 m long in x and 1 m in y at 0.8, and a pane for bullets.
        let top = |flags, z: f32| Solid {
            flags,
            material: 1,
            thing: false,
            verts: vec![[0.0, 0.0, z], [2.0, 0.0, z], [2.0, 1.0, z], [0.0, 1.0, z]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let m = OfModel::new(vec![top(0x3e, 0.8), top(0x2, 1.5)]).unwrap();
        assert!(m.stops_people() && !OfModel::new(vec![top(0x2, 1.0)]).unwrap().stops_people() && OfModel::new(Vec::new()).is_none());
        let down = |x: f32, y: f32| Ray { origin: Vec3::new(x, y, 5.0), dir: Vec3::new(0.0, 0.0, -1.0) };
        let z = |x, y, heading| m.cast(&down(x, y), [10.0, 20.0, 1.0], heading).map(|h| (h.0.z * 100.0).round() / 100.0);
        assert_eq!((z(11.5, 20.5, 0.0), z(9.5, 21.5, 0.0)), (Some(1.8), None));
        // A quarter turn to the left: it now reaches to the north and the west.
        assert_eq!((z(11.5, 20.5, 90.0), z(9.5, 21.5, 90.0)), (None, Some(1.8)));
        // Shown where it is cast, and each model with its own mesh.
        let i: Vec<_> = m.instances(Stops::People, Show::Over, [10.0, 20.0, 1.0], 90.0).collect();
        assert_eq!((i.len(), m.instances(Stops::All, Show::Only, [0.0; 3], 0.0).count(), m.instances(Stops::All, Show::Off, [0.0; 3], 0.0).count()), (1, 2, 0));
        let far = i[0].model().transform_point(Vec3::new(2.0, 1.0, 0.8));
        assert!((far - Vec3::new(9.0, 22.0, 1.8)).length() < 1e-4, "{far:?}");
        let other = OfModel::new(vec![top(0x3e, 0.8)]).unwrap();
        assert_ne!(other.instances(Stops::People, Show::Over, [0.0; 3], 0.0).next().unwrap().id, i[0].id);
        // The nearer of two is what is met.
        let ray = down(0.0, 0.0);
        let at = |z| Some((Vec3::new(0.0, 0.0, z), Vec3::Z));
        assert_eq!(nearer(&ray, at(1.0), at(2.0)).unwrap().0.z, 2.0);
        assert_eq!(nearer(&ray, None, at(2.0)).unwrap().0.z, 2.0);
        assert!(nearer(&ray, None, None).is_none());
    }

    #[test]
    fn what_stops_whom_is_shown_apart_and_at_its_place() {
        let mut c =
            Collision::new(vec![group(0x3e, 5.0), group(0x3c, 5.0), group(0x2, 6.0), group(0x20, 5.0), group(0x3e, 7.0), group(0x800, 5.0)], [10.0, 20.0, 5.0]);
        let of = |c: &mut Collision, s: Stops| {
            c.instances(s, Show::Only, [10.0, 20.0, 5.0]).iter().map(|i| (i.id - FIRST_ID, i.data.indices.len() / 3)).collect::<Vec<_>>()
        };
        assert_eq!(of(&mut c, Stops::People), [(0, 2), (1, 1)]);
        assert_eq!(of(&mut c, Stops::Bullets), [(0, 2), (2, 1)]);
        assert_eq!(of(&mut c, Stops::Vehicles), [(0, 2), (1, 1), (3, 1)]);
        assert_eq!(of(&mut c, Stops::All), [(0, 2), (1, 1), (2, 1), (3, 1), (4, 1)]);
        assert_eq!((c.triangles(Stops::People), c.triangles(Stops::All)), (3, 6));
        assert!(c.instances(Stops::All, Show::Off, [0.0; 3]).is_empty());
        // The scene's ground is 1 m above the place's height.
        let i = &c.instances(Stops::People, Show::Over, [9.0, 20.0, 5.0])[0];
        assert_eq!((i.offset, i.data.positions[0]), ([1.0, 0.0, 1.0], [0.0; 3]));
        assert!(i.surface.blends() && i.data.validate().is_ok());
        // Another choice, and another world, is another mesh for the GPU.
        let v = |c: &mut Collision, s| c.instances(s, Show::Over, [0.0; 3])[0].version;
        let mut d = Collision::new(vec![group(0x3e, 5.0)], [0.0; 3]);
        assert!(v(&mut c, Stops::People) != v(&mut c, Stops::Bullets) && v(&mut c, Stops::People) != v(&mut d, Stops::People));
        assert_eq!(v(&mut c, Stops::People), v(&mut c, Stops::People));
        // Without what stands on the map.
        let mut e = Collision::new(vec![group(0x3e, 5.0), Solid { thing: true, ..group(0x3c, 6.0) }], [0.0; 3]);
        let all = v(&mut e, Stops::People);
        assert!(e.has_things() && !c.has_things());
        let down = Ray { origin: Vec3::new(10.2, 20.2, 50.0), dir: Vec3::new(0.0, 0.0, -1.0) };
        let z = |m: Option<Met>| m.map(|m| m.0.z);
        assert!(z(e.cast(&down, [0.0; 3])) > z(e.cast_map(&down, [0.0; 3])) && z(e.cast_map(&down, [0.0; 3])).is_some());
        assert_eq!((e.triangles(Stops::People), e.has(Stops::People, 1)), (2, true));
        e.map_only = true;
        assert_eq!((e.triangles(Stops::People), e.has(Stops::People, 1)), (1, false));
        assert!(v(&mut e, Stops::People) != all && e.instances(Stops::People, Show::Only, [0.0; 3]).len() == 1);
    }
}

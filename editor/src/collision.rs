//! The game's own collision around a place: what stops people, vehicles and
//! bullets, as it comes with a world scene after the interiors.
//!
//! ```text
//! magic   : "MMSOLIDS"
//! u32 group_count
//!   per group: u32 what it is, u32 material,
//!              u32 vcount, vcount * (f32 x, y, z) in the world,
//!              u32 icount, icount * u32 index
//! ```

use std::sync::Arc;
use vodka_view3d::{Bvh, MeshData, MeshInstance, Ray, Surface, Vec3};
use eframe::egui::Color32;

/// Bits of "what it is". They are those of this engine's older games; the
/// heights measured in this one agree (see docs/world-format.md).
const BULLETS: u32 = 1 << 1;
const PEOPLE: u32 = 1 << 2;
const VEHICLES: u32 = 1 << 5;

/// Triangles of what is the same thing and of the same material.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub flags: u32,
    pub material: u32,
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
    pub const EACH: [(Stops, &'static str); 4] = [(Stops::People, "people"), (Stops::Vehicles, "vehicles"), (Stops::Bullets, "bullets"), (Stops::All, "everything")];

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
    made: Option<(Stops, Vec<(usize, Arc<MeshData>)>)>,
    /// Origin of the meshes' vertices.
    origin: [f32; 3],
    version: u64,
    /// What stops people, around `origin`, to find what is clicked.
    people: Option<Bvh>,
}

/// Steeper than this one does not stand on it.
const STEEP: f32 = 0.5;

impl Collision {
    /// Takes a moment: made in the thread that loads the world.
    pub fn new(solids: Vec<Solid>, origin: [f32; 3]) -> Collision {
        // Two worlds must not be taken for the same on the GPU.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let mut c = Collision { solids, made: None, origin, version: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), people: None };
        if c.triangles(Stops::People) > 0 {
            let around_origin = [origin[0] as f64, origin[1] as f64, origin[2] as f64];
            let m: Vec<_> = c.instances(Stops::People, Show::Only, around_origin).into_iter().map(|i| MeshInstance { offset: [0.0; 3], ..i }).collect();
            c.people = Some(Bvh::build(&m));
        }
        c
    }

    /// Where something put at what the ray meets would stand, in the scene of
    /// the place at `place`: there, or at the foot of a wall. What is higher
    /// than `top` is looked through.
    pub fn stand(&self, ray: &Ray, place: [f64; 3], top: Option<f32>) -> Option<[f32; 3]> {
        let bvh = self.people.as_ref()?;
        let shift = Vec3::from(crate::scene3d::world_to_scene(place, self.origin.map(|v| v as f64)));
        let mut ray = Ray { origin: ray.origin - shift, dir: ray.dir };
        if let Some(top) = top.map(|t| t - shift.z).filter(|t| ray.origin.z > *t) {
            if ray.dir.z >= 0.0 {
                return None;
            }
            ray.origin = ray.origin + ray.dir * ((top - ray.origin.z) / ray.dir.z);
        }
        let mut hit = bvh.cast(&ray, 0.0, REACH)?;
        if hit.normal.z.abs() < STEEP {
            let before = hit.point - ray.dir * 0.05;
            hit = bvh.cast(&Ray { origin: before, dir: Vec3::new(0.0, 0.0, -1.0) }, 0.0, REACH)?;
        }
        Some((hit.point + shift).to_array())
    }

    pub fn is_empty(&self) -> bool {
        self.solids.is_empty()
    }

    pub fn triangles(&self, stops: Stops) -> usize {
        self.solids.iter().filter(|s| stops.holds(s.flags)).map(|s| s.indices.len() / 3).sum()
    }

    /// Whether any of what stops these is of the n-th kind of [`LEGEND`].
    pub fn has(&self, stops: Stops, n: usize) -> bool {
        self.solids.iter().any(|s| stops.holds(s.flags) && class(s.flags) == n)
    }

    /// The collision that stops these, for the view of a place at `place`.
    pub fn instances(&mut self, stops: Stops, show: Show, place: [f64; 3]) -> Vec<MeshInstance> {
        if show == Show::Off {
            return Vec::new();
        }
        let offset = crate::scene3d::world_to_scene(place, self.origin.map(|v| v as f64));
        let version = self.version * 8 + stops as u64;
        self.meshes(stops)
            .iter()
            .map(|(class, data)| {
                let c = LEGEND[*class].0;
                MeshInstance {
                    id: FIRST_ID + *class as u64,
                    version,
                    data: data.clone(),
                    offset,
                    heading: 0.0,
                    basis: None,
                    surface: if show == Show::Over { Surface::Decal } else { Surface::Solid },
                    color: if show == Show::Over { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 130) } else { c },
                    texture: None,
                }
            })
            .collect()
    }

    /// One mesh for each class of what stops these. Normals are left out: the
    /// view then shades each triangle by the way it faces.
    fn meshes(&mut self, stops: Stops) -> &[(usize, Arc<MeshData>)] {
        if self.made.as_ref().is_none_or(|m| m.0 != stops) {
            let mut by: [MeshData; LEGEND.len()] = Default::default();
            for s in self.solids.iter().filter(|s| stops.holds(s.flags)) {
                let m = &mut by[class(s.flags)];
                let first = m.positions.len() as u32;
                m.positions.extend(s.verts.iter().map(|v| [0, 1, 2].map(|k| v[k] - self.origin[k])));
                m.indices.extend(s.indices.iter().map(|i| i + first));
            }
            let full = by.into_iter().enumerate().filter(|(_, m)| !m.indices.is_empty());
            self.made = Some((stops, full.map(|(k, mut m)| { m.normals = vec![[0.0; 3]; m.positions.len()]; (k, Arc::new(m)) }).collect()));
        }
        self.made.as_ref().map_or(&[], |m| &m.1)
    }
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
        let verts: Vec<[f32; 3]> = take((u(&h[8..]) as usize).checked_mul(12)?)?.chunks_exact(12).map(|c| [0, 4, 8].map(|k| f32::from_bits(u(&c[k..])))).collect();
        let n = u(take(4)?) as usize;
        let indices: Vec<u32> = take(n.checked_mul(4)?)?.chunks_exact(4).map(u).collect();
        if n % 3 != 0 || indices.iter().any(|i| *i as usize >= verts.len()) || verts.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        out.push(Solid { flags: u(h), material: u(&h[4..]), verts, indices });
    }
    (at == b.len()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(flags: u32, z: f32) -> Solid {
        Solid { flags, material: 7, verts: vec![[10.0, 20.0, z], [11.0, 20.0, z], [10.0, 21.0, z]], indices: vec![0, 1, 2] }
    }

    fn bytes(v: &[Solid]) -> Vec<u8> {
        let mut b = (v.len() as u32).to_le_bytes().to_vec();
        for s in v {
            [s.flags, s.material, s.verts.len() as u32].iter().for_each(|v| b.extend(v.to_le_bytes()));
            s.verts.iter().flatten().for_each(|v| b.extend(v.to_le_bytes()));
            b.extend((s.indices.len() as u32).to_le_bytes());
            s.indices.iter().for_each(|v| b.extend(v.to_le_bytes()));
        }
        b
    }

    #[test]
    fn groups_are_read_whole_or_not_at_all() {
        let v = vec![group(0x3e, 1.0), group(0x2, 2.0)];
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
        let flat = |flags, x: [f32; 2], y: [f32; 2], z: f32| Solid { flags, material: 1, verts: vec![[x[0], y[0], z], [x[1], y[0], z], [x[1], y[1], z], [x[0], y[1], z]], indices: vec![0, 1, 2, 0, 2, 3] };
        let wall = Solid { flags: 0x3e, material: 1, verts: vec![[14.0, 10.0, 5.0], [14.0, 30.0, 5.0], [14.0, 30.0, 8.0], [14.0, 10.0, 8.0]], indices: vec![0, 1, 2, 0, 2, 3] };
        let all = [0.0, 20.0];
        let c = Collision::new(vec![flat(0x3e, all, [10.0, 30.0], 5.0), flat(0x3c, [11.0, 12.0], [19.0, 21.0], 6.0), flat(0x3e, all, [10.0, 30.0], 8.0), flat(0x02, all, [10.0, 30.0], 7.0), wall], [10.0, 20.0, 5.0]);
        let place = [10.0, 20.0, 6.0];
        let cast = |from: [f32; 3], to: [f32; 3], top| {
            let d = Vec3::from(to) - Vec3::from(from);
            c.stand(&Ray { origin: from.into(), dir: d * (1.0 / d.length()) }, place, top).map(|p| p.map(|v| (v * 100.0).round() / 100.0))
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
        assert!(Collision::default().stand(&Ray { origin: Vec3::ZERO, dir: Vec3::X }, place, None).is_none());
    }

    #[test]
    fn what_stops_whom_is_shown_apart_and_at_its_place() {
        let mut c = Collision::new(vec![group(0x3e, 5.0), group(0x3c, 5.0), group(0x2, 6.0), group(0x20, 5.0), group(0x3e, 7.0), group(0x800, 5.0)], [10.0, 20.0, 5.0]);
        let of = |c: &mut Collision, s: Stops| c.instances(s, Show::Only, [10.0, 20.0, 5.0]).iter().map(|i| (i.id - FIRST_ID, i.data.indices.len() / 3)).collect::<Vec<_>>();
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
    }
}

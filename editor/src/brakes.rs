//! The brake kits a vehicle can be given: the table the mod is built with as
//! well (`sdk/data/brakes.json`), and their models, which are made here from
//! the numbers in it ([`shape`]) and can be written as glTF ([`glb`]).
//!
//! How a vehicle stops with a kit is worked out by the mod
//! (`mods/shop/src/brakes.h`), not here.

pub mod glb;
pub mod shape;

use serde::Deserialize;
use std::path::Path;
use std::sync::OnceLock;

const BUILT_IN: &str = include_str!("../../sdk/data/brakes.json");

pub const STOCK: &str = "stock";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Plain,
    /// Holes that do not go through.
    Dimpled,
    Drilled,
    Slotted,
    DrilledSlotted,
    /// Short bent slots, in turn near the edge and near the hat.
    Hooked,
    Skeleton,
    Ceramic,
    /// Carbon all through, as on racing prototypes: a smooth face, air holes in the edge.
    Carbon,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Sliding,
    Fixed,
    Billet,
    Monobloc,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rotor {
    pub diameter_mm: f32,
    pub thickness_mm: f32,
    pub face_mm: f32,
    pub fill: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Caliper {
    pub style: Style,
    pub pistons: usize,
    pub over_mm: f32,
    pub arc_deg: f32,
    pub width_mm: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Corner {
    pub rotor: Rotor,
    pub caliper: Caliper,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Look {
    pub surface: Surface,
    /// Rows of holes, slots and vanes of the disc.
    pub holes: usize,
    pub slots: usize,
    pub vanes: usize,
    /// How deep the waves of its edge are.
    pub wave_mm: f32,
    pub two_piece: bool,
    pub caliper_rgb: [u8; 3],
}

#[derive(Clone, Debug, Deserialize)]
pub struct Kit {
    pub id: String,
    pub name: String,
    pub description: String,
    /// For the cheapest vehicles, and for the most expensive ones.
    pub price: i64,
    pub price_top: i64,
    pub needs: Vec<String>,
    pub front: Corner,
    pub rear: Corner,
    pub look: Look,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Fit {
    pub clearance_mm: f32,
    pub smallest_scale: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Table {
    pub fit: Fit,
    pub kits: Vec<Kit>,
}

/// The table this editor was built with.
pub fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    // A test reads the same text: a broken one is never built into a release.
    TABLE.get_or_init(|| serde_json::from_str(BUILT_IN).expect("sdk/data/brakes.json"))
}

impl Table {
    /// The kit a vehicle's file names; no name is the stock one.
    pub fn find(&self, id: &str) -> Option<&Kit> {
        let id = if id.trim().is_empty() { STOCK } else { id.trim() };
        self.kits.iter().find(|k| k.id == id)
    }

    /// How much a kit's discs shrink to go into a rim of this inner radius, or
    /// `None` when it is too small for them. The same as `fit` in the mod.
    pub fn fit(&self, kit: &Kit, rim_radius: f32) -> Option<f32> {
        let scale = [&kit.front, &kit.rear]
            .map(|c| (rim_radius - (self.fit.clearance_mm + c.caliper.over_mm) / 1000.0) / (c.rotor.diameter_mm / 2000.0))
            .into_iter()
            .fold(1.0, f32::min);
        match kit.id == STOCK {
            true => Some(scale.max(0.4)),
            false => Some(scale).filter(|s| *s >= self.fit.smallest_scale),
        }
    }
}

/// Inside a rim of this size, by how rims are commonly made.
pub fn rim_radius(inches: f32) -> f32 {
    inches * 0.0254 * 0.5 - 0.010
}

/// `VodkaEdit --brakes <folder>`: every kit as a .glb, pictures of both its
/// sides and one picture of all of them. Needs no game and opens no window.
pub fn command(folder: &Path) -> Result<Vec<String>, String> {
    use vodka_view3d::{Scene, Style as Look3d};
    const SIDE: [u32; 2] = [560, 560];
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let back = eframe::egui::Color32::from_rgb(122, 130, 140);
    let style = Look3d { sky: back, horizon: back, ground: back, ..Default::default() };
    let scenes = |outside: bool, front: bool, lod: usize| {
        table().kits.iter().map(move |k| {
            let turn = if outside { 0.0 } else { 180.0 };
            Scene { meshes: shape::instances(k, front, 1.0, lod, 0.0, turn), hide_grid: true, ..Default::default() }
        })
    };
    let angle = crate::photo::Angle { name: "outside", heading: 62.0, pitch: -12.0 };
    let mut sheet = Vec::new();
    for (name, outside, front, lod) in [("outside", true, true, 0), ("inside", false, true, 0), ("rear", true, false, 0), ("lod1", true, true, 1), ("lod2", true, true, 2)] {
        let shots = crate::photo::portraits(scenes(outside, front, lod), &angle, &style, SIDE)?;
        for (k, p) in table().kits.iter().zip(&shots) {
            let Some(p) = p else { return Err(format!("{} came out empty", k.id)) };
            if lod == 0 {
                let file = folder.join(format!("{}-{name}.png", k.id));
                p.save(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            }
        }
        sheet.extend(shots);
    }
    let file = folder.join("all.png");
    crate::photo::sheet(&sheet, SIDE, table().kits.len() as u32).save(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    out.push(format!("{}: outside, inside, rear, second and third level of detail", file.display()));
    for k in &table().kits {
        let file = folder.join(format!("brake_{}.glb", k.id));
        let bytes = glb::kit(k)?;
        std::fs::write(&file, &bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        for (front, lod) in (0..shape::LODS).flat_map(|l| [(true, l), (false, l)]) {
            let n = shape::triangles(&shape::corner(k, front, 1.0, lod));
            if n > shape::BUDGET[lod] {
                return Err(format!("{}: {n} triangles at level {lod}, the limit is {}", k.id, shape::BUDGET[lod]));
            }
        }
        let count = |front| (0..shape::LODS).map(|l| shape::triangles(&shape::corner(k, front, 1.0, l)).to_string()).collect::<Vec<_>>().join(" / ");
        out.push(format!("{}: {} KiB, triangles front {}, rear {}", file.display(), bytes.len() / 1024, count(true), count(false)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_read_and_searched() {
        let t = table();
        assert_eq!(t.kits.len(), 14);  // as many as the game has calipers to tell them apart
        assert_eq!(t.kits[0].id, STOCK);
        assert_eq!(t.find("").map(|k| k.id.as_str()), Some(STOCK));
        assert_eq!(t.find(" race ").map(|k| k.name.as_str()), Some("Race Brakes"));
        assert!(t.find("warp").is_none());
        for k in &t.kits {
            assert!(k.needs.iter().all(|n| t.find(n).is_some()), "{}", k.id);
            assert!(k.price >= 600 && k.price < k.price_top && k.price_top <= 5500, "{}", k.id);
        }
    }

    #[test]
    fn kits_fit_as_the_mod_says() {
        // The same numbers as in tests/unit/brakes_tests.cpp.
        let t = table();
        let fit = |id: &str, rim: f32| t.fit(t.find(id).unwrap(), rim);
        assert!((fit("carbon", 0.206).unwrap() - 0.85).abs() < 1e-4);
        assert_eq!(fit("carbon", 0.26), Some(1.0));
        assert_eq!(fit("carbon", 0.177), None);
        assert_eq!(fit("race", 0.177), None);
        assert!(fit("street", 0.177).is_some() && fit("stock", 0.12).is_some());
    }
}

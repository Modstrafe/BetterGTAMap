//! Plain pieces for "Build a room", made by the program itself: a wall, a
//! floor, a step, a door and a window. They become models of the project like
//! those a user brings in, so the game does not have them.

use crate::gltf_in::{self, Options};
use crate::ownmodels::{Own, Shelf};
use crate::propmodels::sides;
use serde_json::json;

/// A box of one material: its corners in metres (x right, y away, z up), and
/// its colour with how much of it one sees.
pub type Block = (&'static str, [f32; 3], [f32; 3], [f32; 4]);

pub const WALL: &str = "basic_wall";
pub const FLOOR: &str = "basic_floor";
pub const STEP: &str = "basic_step";
pub const DOOR: &str = "basic_door";
pub const WINDOW: &str = "basic_window";

const PLASTER: [f32; 4] = [0.80, 0.78, 0.73, 1.0];
const BOARDS: [f32; 4] = [0.42, 0.27, 0.15, 1.0];
const CONCRETE: [f32; 4] = [0.45, 0.45, 0.44, 1.0];
const WOOD: [f32; 4] = [0.30, 0.17, 0.09, 1.0];
const STEEL: [f32; 4] = [0.55, 0.55, 0.57, 1.0];
const FRAME: [f32; 4] = [0.88, 0.88, 0.86, 1.0];
const GLASS: [f32; 4] = [0.55, 0.72, 0.78, 0.3];

/// Name, what people read, and the boxes. Four rows of the wall make a room of
/// 2.8 m, three reach over a door, and a window is two rows high.
fn all() -> [(&'static str, &'static str, Vec<Block>); 5] {
    let bar = |lo: [f32; 2], hi: [f32; 2]| ("frame", [lo[0], -0.04, lo[1]], [hi[0], 0.04, hi[1]], FRAME);
    [
        (WALL, "Plain wall", vec![("plaster", [-0.5, -0.1, 0.0], [0.5, 0.1, 0.7], PLASTER)]),
        (FLOOR, "Plain floor", vec![("boards", [-0.5, -0.5, 0.0], [0.5, 0.5, 0.1], BOARDS)]),
        (STEP, "Plain step", vec![("concrete", [-0.5, -0.175, 0.0], [0.5, 0.175, 0.2], CONCRETE)]),
        (DOOR, "Plain door", vec![("wood", [-0.49, -0.025, 0.0], [0.49, 0.025, 2.08], WOOD), ("steel", [0.36, -0.06, 1.0], [0.44, 0.06, 1.03], STEEL)]),
        (
            WINDOW,
            "Plain window",
            vec![
                bar([-0.6, 0.0], [0.6, 0.07]),
                bar([-0.6, 1.33], [0.6, 1.4]),
                bar([-0.6, 0.07], [-0.53, 1.33]),
                bar([0.53, 0.07], [0.6, 1.33]),
                bar([-0.03, 0.07], [0.03, 1.33]),
                ("glass", [-0.53, -0.01, 0.07], [-0.03, 0.01, 1.33], GLASS),
                ("glass", [0.03, -0.01, 0.07], [0.53, 0.01, 1.33], GLASS),
            ],
        ),
    ]
}

/// Boxes as a file in the open glTF format.
pub fn gltf(boxes: &[Block], copyright: &str) -> String {
    use base64::Engine as _;
    let (mut data, mut views, mut accessors, mut primitives, mut materials) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (k, (name, lo, hi, color)) in boxes.iter().enumerate() {
        let from = data.len();
        let mut points = Vec::new();
        for plate in sides(*lo, *hi) {
            // To the left, up, to the front.
            points.extend([0, 1, 2, 0, 2, 3].map(|i| [-plate[i][0], plate[i][2], plate[i][1]]));
        }
        data.extend(points.iter().flatten().flat_map(|v| v.to_le_bytes()));
        let end = |f: fn(f32, f32) -> f32| [0, 1, 2].map(|a| points.iter().map(|p| p[a]).reduce(f));
        views.push(json!({"buffer": 0, "byteOffset": from, "byteLength": data.len() - from}));
        accessors.push(json!({"bufferView": k, "componentType": 5126, "count": points.len(), "type": "VEC3", "min": end(f32::min), "max": end(f32::max)}));
        primitives.push(json!({"attributes": {"POSITION": k}, "material": k}));
        let mode = if color[3] < 1.0 { "BLEND" } else { "OPAQUE" };
        materials
            .push(json!({"name": name, "alphaMode": mode, "pbrMetallicRoughness": {"baseColorFactor": color, "metallicFactor": 0.0, "roughnessFactor": 1.0}}));
    }
    let uri = format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(&data));
    json!({
        "asset": {"version": "2.0", "copyright": copyright},
        "buffers": [{"byteLength": data.len(), "uri": uri}], "bufferViews": views, "accessors": accessors, "materials": materials,
        "meshes": [{"primitives": primitives}], "nodes": [{"mesh": 0}], "scenes": [{"nodes": [0]}]
    })
    .to_string()
}

/// Puts those that are missing on the project's shelf. One that is there stays:
/// it may have been replaced by a better one of the same name.
pub fn make(shelf: &mut Shelf) -> Result<usize, String> {
    let mut made = 0;
    for (name, title, boxes) in all() {
        if shelf.find(name).is_some() {
            continue;
        }
        let model = gltf_in::from_bytes(gltf(&boxes, "").as_bytes(), None, &Options::default())?;
        let own = Own { name: name.into(), title: title.into(), author: "MapMaster Studio".into(), source: "Made by the program".into(), ..Default::default() };
        shelf.keep(own, &model)?;
        made += 1;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{Doorway, Flight, Form, Plan, Size};

    #[test]
    fn the_basic_pieces_fit_together_and_two_storeys_fit_into_a_property() {
        let dir = tempfile::tempdir().unwrap();
        let mut shelf = Shelf::load(dir.path());
        assert_eq!((make(&mut shelf).unwrap(), make(&mut shelf).unwrap()), (5, 0));
        assert_eq!(Shelf::load(dir.path()).all, shelf.all);
        let size = |name: &str| -> Option<Size> { shelf.find(name).map(|o| o.size.map(|x| (f64::from(x) * 1000.0).round() / 1000.0)) };
        assert_eq!(size(WALL), Some([1.0, 0.2, 0.7]));
        assert_eq!(size(WINDOW), Some([1.2, 0.08, 1.4]));
        let p = Plan {
            form: Form::Rectangle,
            width: 4.0,
            depth: 5.0,
            height: 2.8,
            doorways: vec![Doorway::door(0, 0.0, 1.0, 2.1), Doorway::window(2, 0.4, 1.2, 1.4, 0.7)],
            wall: size(WALL),
            floor: size(FLOOR),
            ceiling: size(FLOOR),
            turned: false,
            corners: true,
            without: Vec::new(),
            leaf: size(DOOR),
            right: false,
            pane: size(WINDOW),
            storeys: 2,
            flight: Some(Flight { at: [-1.45, 0.6], turns: 0, length: 3.4, rise: 0.2, landing: false }),
            step: size(STEP),
        };
        let b = p.build(crate::package::v2::MAX_PROPS).unwrap();
        assert!(b.notes.iter().all(|n| n.contains("beside the stairs") || n.contains("overlap")), "{:?}", b.notes);
    }
}

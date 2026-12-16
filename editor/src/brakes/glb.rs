//! A kit's models as one binary glTF 2.0 file, for other programs and for
//! whoever will one day bring them into a game: front and rear, each at three
//! levels of detail, the part that turns and the part that does not as nodes of
//! their own. glTF has y up: x stays, up is y, ahead is -z.

use super::shape::{self, Material, Part, LODS};
use super::Kit;
use serde_json::{json, Value};

const FLOAT: u32 = 5126;
const UINT: u32 = 5125;

#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

/// Colours in glTF are in proportion to light.
fn linear(v: f32) -> f32 {
    v.powf(2.2)
}

impl Out {
    fn view(&mut self, data: &[u8], target: Option<u32>) -> usize {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        let mut v = json!({ "buffer": 0, "byteOffset": self.bytes.len(), "byteLength": data.len() });
        if let Some(t) = target {
            v["target"] = t.into();
        }
        self.bytes.extend_from_slice(data);
        self.views.push(v);
        self.views.len() - 1
    }

    fn floats<const N: usize>(&mut self, rows: &[[f32; N]], bounds: bool) -> usize {
        let data: Vec<u8> = rows.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        let view = self.view(&data, Some(34962));
        let mut a = json!({ "bufferView": view, "componentType": FLOAT, "count": rows.len(), "type": if N == 2 { "VEC2" } else { "VEC3" } });
        if bounds {
            let of = |f: fn(f32, f32) -> f32| (0..N).map(|k| rows.iter().map(|r| r[k]).reduce(f).unwrap_or(0.0)).collect::<Vec<f32>>();
            a["min"] = json!(of(f32::min));
            a["max"] = json!(of(f32::max));
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    fn primitive(&mut self, p: &Part) -> Value {
        let up = |v: &[f32; 3]| [v[0], v[2], -v[1]];
        let at = self.floats(&p.mesh.positions.iter().map(up).collect::<Vec<_>>(), true);
        let normal = self.floats(&p.mesh.normals.iter().map(up).collect::<Vec<_>>(), false);
        let color = self.floats(&p.mesh.colors.iter().map(|c| c.map(linear)).collect::<Vec<_>>(), false);
        let mut attributes = json!({ "POSITION": at, "NORMAL": normal, "COLOR_0": color });
        if !p.mesh.uvs.is_empty() {
            attributes["TEXCOORD_0"] = self.floats(&p.mesh.uvs, false).into();
        }
        let data: Vec<u8> = p.mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let view = self.view(&data, Some(34963));
        self.accessors.push(json!({ "bufferView": view, "componentType": UINT, "count": p.mesh.indices.len(), "type": "SCALAR" }));
        json!({ "attributes": attributes, "indices": self.accessors.len() - 1, "material": p.material as usize })
    }

    fn node(&mut self, name: String, rest: Value) -> usize {
        let mut n = rest;
        n["name"] = name.into();
        self.nodes.push(n);
        self.nodes.len() - 1
    }
}

pub fn kit(k: &Kit) -> Result<Vec<u8>, String> {
    let mut o = Out::default();
    let mut roots = Vec::new();
    for (end, front) in [("front", true), ("rear", false)] {
        for lod in 0..LODS {
            let parts = shape::corner(k, front, 1.0, lod);
            let mut children = Vec::new();
            for (name, spins) in [("disc", true), ("caliper", false)] {
                let primitives: Vec<Value> = parts.iter().filter(|p| p.spins == spins).map(|p| o.primitive(p)).collect();
                o.meshes.push(json!({ "name": format!("{end}_{name}_lod{lod}"), "primitives": primitives }));
                let mesh = o.meshes.len() - 1;
                children.push(o.node(format!("{end}_{name}_lod{lod}"), json!({ "mesh": mesh, "extras": { "spins_about_x": spins } })));
            }
            // Beside each other, so that a viewer shows all of them.
            let place = [-(lod as f32) * 0.6, 0.0, if front { 0.0 } else { 0.6 }];
            roots.push(o.node(format!("{end}_lod{lod}"), json!({ "children": children, "translation": place })));
        }
    }
    let texture = shape::texture(k.look.surface);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(texture.width, texture.height, texture.data.clone())
        .ok_or("the texture has the wrong size")?
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let picture = o.view(png.get_ref(), None);

    // In the order of their numbers.
    let materials: Vec<Value> = [Material::Disc, Material::Hat, Material::Caliper, Material::Pads, Material::Steel]
        .into_iter()
        .map(|m| {
            let (rgb, metallic, rough) = shape::finish(k, m);
            let [r, g, b] = rgb.map(|v| linear(v as f32 / 255.0));
            let mut pbr = json!({ "baseColorFactor": [r, g, b, 1.0], "metallicFactor": metallic, "roughnessFactor": rough });
            if m == Material::Disc {
                pbr["baseColorTexture"] = json!({ "index": 0 });
            }
            json!({ "name": format!("{m:?}").to_lowercase(), "pbrMetallicRoughness": pbr })
        })
        .collect();
    while o.bytes.len() % 4 != 0 {
        o.bytes.push(0);
    }
    let doc = json!({
        "asset": { "version": "2.0", "generator": "MapMaster Studio", "extras": { "kit": k.id, "origin": "made by MapMaster Studio from sdk/data/brakes.json; not a model of the game or of any maker" } },
        "scene": 0,
        "scenes": [{ "nodes": roots }],
        "nodes": o.nodes,
        "meshes": o.meshes,
        "materials": materials,
        "textures": [{ "source": 0, "sampler": 0 }],
        "samplers": [{ "magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071 }],
        "images": [{ "bufferView": picture, "mimeType": "image/png" }],
        "bufferViews": o.views,
        "accessors": o.accessors,
        "buffers": [{ "byteLength": o.bytes.len() }],
    });
    let mut text = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let word = |n: usize| (n as u32).to_le_bytes();
    let mut file = Vec::with_capacity(28 + text.len() + o.bytes.len());
    file.extend(b"glTF");
    file.extend(word(2));
    file.extend(word(28 + text.len() + o.bytes.len()));
    file.extend(word(text.len()));
    file.extend(b"JSON");
    file.extend(text);
    file.extend(word(o.bytes.len()));
    file.extend(b"BIN\0");
    file.extend(o.bytes);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_says_what_is_in_it() {
        for k in &super::super::table().kits {
            let f = kit(k).unwrap();
            let u = |at: usize| u32::from_le_bytes(f[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!((&f[..4], u(4), u(8)), (&b"glTF"[..], 2, f.len()));
            let doc: Value = serde_json::from_slice(&f[20..20 + u(12)]).unwrap();
            let bin = 28 + u(12);
            assert_eq!((&f[16..20], &f[bin - 4..bin], u(bin - 8)), (&b"JSON"[..], &b"BIN\0"[..], f.len() - bin));
            let n = |v: &Value| v.as_u64().unwrap() as usize;
            for a in doc["accessors"].as_array().unwrap() {
                let v = &doc["bufferViews"][n(&a["bufferView"])];
                let width = 4 * match a["type"].as_str().unwrap() {
                    "SCALAR" => 1,
                    "VEC2" => 2,
                    _ => 3,
                };
                assert_eq!(n(&v["byteLength"]), width * n(&a["count"]));
                assert!(n(&v["byteOffset"]) % 4 == 0 && n(&v["byteOffset"]) + n(&v["byteLength"]) <= f.len() - bin);
            }
            let mut drawn = 0;
            for p in doc["meshes"].as_array().unwrap().iter().flat_map(|m| m["primitives"].as_array().unwrap()) {
                let points = n(&doc["accessors"][n(&p["attributes"]["POSITION"])]["count"]);
                for (_, a) in p["attributes"].as_object().unwrap() {
                    assert_eq!(n(&doc["accessors"][n(a)]["count"]), points);
                }
                let i = &doc["accessors"][n(&p["indices"])];
                let from = bin + n(&doc["bufferViews"][n(&i["bufferView"])]["byteOffset"]);
                assert!((0..n(&i["count"])).all(|k| u(from + k * 4) < points));
                assert!(n(&p["material"]) < doc["materials"].as_array().unwrap().len());
                drawn += n(&i["count"]) / 3;
            }
            let made: usize = [true, false].into_iter().flat_map(|e| (0..LODS).map(move |l| (e, l))).map(|(e, l)| shape::triangles(&shape::corner(k, e, 1.0, l))).sum();
            assert_eq!(drawn, made);
            let picture = &doc["bufferViews"][n(&doc["images"][0]["bufferView"])];
            let at = bin + n(&picture["byteOffset"]);
            assert!(image::load_from_memory(&f[at..at + n(&picture["byteLength"])]).is_ok());
        }
    }
}

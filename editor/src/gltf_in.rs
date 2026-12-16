//! Brings models in the open glTF 2.0 format (`.glb`, `.gltf`) into the
//! editor's own scene format, with their materials: colour, normal map,
//! roughness, metal, occlusion, glow, lacquer, cut-outs and glass.
//!
//! The file may come from anywhere, so nothing in it is trusted: every offset is
//! checked, and other files are read only from beside it. The structure is read
//! by the `gltf` crate, the textures are packed by `texpresso`, so a model takes
//! a quarter or an eighth of the memory its pictures would.

use crate::collision::{Solid, ALL_STOP};
use crate::meshopt_in::Packed;
use crate::worldscene::{PartOut, Rows, SceneOut};
use base64::Engine as _;
use gltf::accessor::{DataType, Dimensions};
use gltf::mesh::Mode;
use gltf::{material::AlphaMode, texture::Info, Accessor, Document, Gltf, Semantic};
use image::RgbaImage;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use vodka_view3d::scene::{TextureData, TextureFormat};
use vodka_view3d::{MeshData, Shine, Surface, Vec3};

/// Numbers of one accessor, and vertices of one model, at most.
const MAX_COUNT: usize = 8_000_000;
/// A picture's side, pixels, at most.
const MAX_SIDE: u32 = 16_384;
/// Nodes inside nodes, at most.
const MAX_DEPTH: usize = 256;
const MAX_PLACEMENTS: usize = 500_000;
/// More triangles than this are not made into something to bump into.
const MAX_SOLID: usize = 400_000;
/// Pictures up to this many pixels stay as they are: small ones are often
/// palettes, whose colours blocks would mix.
const PLAIN: u32 = 128 * 128;

/// What a file may require that is read, or only changes how it looks.
const KNOWN: [&str; 7] =
    ["EXT_texture_webp", "KHR_texture_transform", "KHR_mesh_quantization", "KHR_lights_punctual", "EXT_mesh_gpu_instancing", MESHOPT[0], MESHOPT[1]];
/// What packs data in a way that is not read here.
const PACKED: [&str; 3] = ["KHR_draco_mesh_compression", "KHR_texture_basisu", "EXT_texture_avif"];
/// What packs data in the two ways of [`crate::meshopt_in`].
const MESHOPT: [&str; 2] = ["KHR_meshopt_compression", "EXT_meshopt_compression"];
/// Bytes a file may have when all of it is unpacked.
const MAX_UNPACKED: usize = 4 << 30;

/// The parts of a vehicle that the editor can change, as they are numbered in
/// [`crate::vehicles`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Body,
    Trim,
    Wheels,
    /// Stays as it is.
    Other,
}

impl Role {
    pub const ALL: [(Role, &'static str); 4] = [(Role::Body, "Body paint"), (Role::Trim, "Trim"), (Role::Wheels, "Wheels"), (Role::Other, "As it is")];

    fn piece(self) -> Option<u8> {
        match self {
            Role::Body => Some(0),
            Role::Trim => Some(6),
            Role::Wheels => Some(35),
            Role::Other => None,
        }
    }

    /// By what the maker called it.
    fn guess(name: &str) -> Role {
        let n = name.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["glass", "window", "light", "interior", "seat", "steering", "license", "plate"]) {
            Role::Other
        } else if has(&["wheel", "tire", "tyre", "rim"]) && !n.contains("trim") {
            Role::Wheels
        } else if has(&["paint", "body", "chassis"]) {
            Role::Body
        } else if has(&["trim", "grill", "chrome", "handle"]) {
            Role::Trim
        } else {
            Role::Other
        }
    }
}

/// How a file is brought in.
#[derive(Clone, Debug)]
pub struct Options {
    /// The format's unit is the metre; not every maker keeps to it.
    pub scale: f32,
    /// To the left, degrees.
    pub turn: f32,
    /// The origin in the middle of its foot, instead of where the file has it.
    pub foot: bool,
    /// The longest side of a texture, pixels.
    pub side: u32,
    /// A vehicle: its materials get a role, by what is chosen here or else by
    /// their name.
    pub vehicle: bool,
    pub roles: BTreeMap<String, Role>,
    /// Whether one bumps into it.
    pub solid: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { scale: 1.0, turn: 0.0, foot: true, side: 2048, vehicle: false, roles: BTreeMap::new(), solid: true }
    }
}

/// What is known about a file.
#[derive(Clone, Debug, Default)]
pub struct About {
    pub title: String,
    pub author: String,
    pub license: String,
    pub source: String,
    pub size: [f32; 3],
    pub triangles: usize,
    pub textures: usize,
    /// Materials in use, and what each would be on a vehicle.
    pub materials: Vec<(String, Role)>,
    /// What is not shown as its maker meant it.
    pub notes: Vec<String>,
}

pub struct Imported {
    pub scene: SceneOut,
    pub about: About,
}

/// Reads a `.glb` or `.gltf`, with what lies beside it.
pub fn read(path: &Path, o: &Options) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    from_bytes(&bytes, path.parent(), o)
}

/// The same from memory; `beside` is the folder its other files may be in.
pub fn from_bytes(bytes: &[u8], beside: Option<&Path>, o: &Options) -> Result<Imported, String> {
    if !(o.scale.is_finite() && o.scale > 0.0 && o.turn.is_finite()) {
        return Err("the scale or the turn makes no sense".into());
    }
    // The crate trusts some of the numbers it is about to check, and panics.
    let (doc, mut blob) = std::panic::catch_unwind(|| open(bytes)).unwrap_or_else(|_| Err("the file names parts it does not have".into()))?;
    let mut r = Reader {
        doc: &doc,
        beside,
        side: o.side.clamp(64, MAX_SIDE),
        buffers: Vec::new(),
        unpacked: HashMap::new(),
        images: HashMap::new(),
        textures: Vec::new(),
        made: HashMap::new(),
        notes: BTreeSet::new(),
    };
    let packed = |v: &gltf::buffer::View| MESHOPT.iter().find_map(|e| v.extension_value(e)).cloned();
    for b in doc.buffers() {
        // Such a buffer holds the place of what is packed elsewhere.
        let own = b.index() == 0 && blob.is_some();
        let told = MESHOPT.iter().any(|e| b.extension_value(e).and_then(|v| v.get("fallback")?.as_bool()) == Some(true));
        let bare = matches!(b.source(), gltf::buffer::Source::Bin) && doc.views().filter(|v| v.buffer().index() == b.index()).all(|v| packed(&v).is_some());
        if !own && (told || bare) {
            r.buffers.push(Vec::new());
            continue;
        }
        let data = match b.source() {
            gltf::buffer::Source::Bin => blob.take().filter(|_| own).ok_or("the file's own data is missing")?,
            gltf::buffer::Source::Uri(uri) => r.fetch(uri)?,
        };
        if data.len() < b.length() {
            return Err(format!("buffer {} is cut short: {} of {} bytes", b.index(), data.len(), b.length()));
        }
        r.buffers.push(data);
    }
    let mut room = MAX_UNPACKED;
    for v in doc.views() {
        let Some(how) = packed(&v) else { continue };
        let bad = |e: &str| format!("view {}: {e}", v.index());
        let p = Packed::from_json(&how).ok_or_else(|| bad("it is packed in a way that is not known"))?;
        let number = |k: &str| how.get(k).and_then(|n| usize::try_from(n.as_u64()?).ok());
        let (at, long) = (number("byteOffset").unwrap_or(0), number("byteLength").unwrap_or(0));
        let data = number("buffer").and_then(|b| r.buffers.get(b)?.get(at..at.checked_add(long)?)).ok_or_else(|| bad("reaches outside its buffer"))?;
        room = p.bytes().and_then(|n| room.checked_sub(n)).filter(|_| p.count <= MAX_COUNT * 3).ok_or_else(|| bad("is too long"))?;
        let data = p.unpack(data).map_err(|e| bad(&e))?;
        r.unpacked.insert(v.index(), data);
    }
    r.build(o)
}

/// The structure, checked, and the data that came in the same file.
fn open(bytes: &[u8]) -> Result<(Document, Option<Vec<u8>>), String> {
    let wrong = |e: gltf::Error| match e {
        gltf::Error::Validation(all) => {
            let first = all.first().map(|(at, e)| format!("{at}: {e}")).unwrap_or_default();
            format!("the file breaks the format's rules at {} place(s); the first: {first}", all.len())
        }
        e => format!("this is no glTF file: {e}"),
    };
    let Gltf { document, blob } = Gltf::from_slice_without_validation(bytes).map_err(wrong)?;
    let mut json = document.into_json();
    for e in &json.extensions_required {
        if PACKED.contains(&e.as_str()) {
            return Err(format!("the file is packed with {e}, which this editor cannot unpack: export it again without compression"));
        }
        if !KNOWN.contains(&e.as_str()) && !e.starts_with("KHR_materials_") {
            return Err(format!("the file needs \"{e}\", which this editor does not know"));
        }
    }
    json.extensions_required.clear();
    Ok((Document::from_json(json).map_err(wrong)?, blob))
}

/// A matrix by columns, as the format has them.
type Mat = [[f32; 4]; 4];

fn times(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}

/// From a glTF scene (x to the left, y up, z to the front) into the editor's (x
/// to the right, y to the front, z up), and the turn and scale asked for.
fn into_editor(o: &Options) -> Mat {
    let (s, c) = o.turn.to_radians().sin_cos();
    let k = o.scale;
    let turned = |x: f32, y: f32, z: f32| [(x * c - y * s) * k, (x * s + y * c) * k, z * k, 0.0];
    // Where the file's x, y and z point here.
    [turned(-1.0, 0.0, 0.0), turned(0.0, 0.0, 1.0), turned(0.0, 1.0, 0.0), [0.0, 0.0, 0.0, 1.0]]
}

fn rows(m: &Mat) -> Rows {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}

fn place(rows: &Rows, p: [f32; 3]) -> [f32; 3] {
    rows.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
}

/// What a picture is for, and so how it is kept.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Use {
    /// The colour. 0: its alpha is not looked at; 255: it says how solid the
    /// surface is; else it cuts holes where it is under this.
    Color(u8),
    /// A normal map, leaning as much as this many hundredths.
    Bumps(i32),
    Glow,
}

/// What a texture was made from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    One(usize, Use),
    /// Roughness and metal, occlusion, and how much of the last, hundredths.
    Worn(Option<usize>, Option<usize>, i32),
}

/// The picture of a texture: as the format has it, or as WebP.
fn source<'a>(doc: &'a Document, t: &gltf::Texture<'a>) -> Option<gltf::Image<'a>> {
    t.source().or_else(|| doc.images().nth(usize::try_from(t.extension_value("EXT_texture_webp")?.get("source")?.as_u64()?).ok()?))
}

/// A picture of the file by its number.
type Picture = (usize, Arc<RgbaImage>);

struct Reader<'a> {
    doc: &'a Document,
    beside: Option<&'a Path>,
    buffers: Vec<Vec<u8>>,
    /// Views that were packed, by their number.
    unpacked: HashMap<usize, Vec<u8>>,
    /// Unpacked pictures of the file.
    images: HashMap<usize, Arc<RgbaImage>>,
    textures: Vec<Arc<TextureData>>,
    made: HashMap<Key, u32>,
    notes: BTreeSet<String>,
    side: u32,
}

/// A path a file may name: beside it or in a folder there, nowhere else.
fn path_beside(uri: &str) -> Result<PathBuf, String> {
    let wrong = || format!("\"{uri}\" is no file name");
    let mut name = Vec::new();
    let mut b = uri.bytes();
    while let Some(c) = b.next() {
        if c != b'%' {
            name.push(c);
            continue;
        }
        let mut digit = || b.next().and_then(|d| (d as char).to_digit(16)).ok_or_else(wrong);
        name.push((digit()? * 16 + digit()?) as u8);
    }
    let name = String::from_utf8(name).map_err(|_| wrong())?;
    let path = PathBuf::from(&name);
    let inside = path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if name.is_empty() || name.contains([':', '\0']) || !inside {
        return Err(format!("the file names \"{name}\", which does not lie beside it"));
    }
    Ok(path)
}

impl Reader<'_> {
    fn note(&mut self, text: impl Into<String>) {
        self.notes.insert(text.into());
    }

    fn fetch(&self, uri: &str) -> Result<Vec<u8>, String> {
        if let Some(data) = uri.strip_prefix("data:") {
            let (_, text) = data.split_once(";base64,").ok_or("data in the file is written in a way that is not known")?;
            return base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| format!("data in the file: {e}"));
        }
        let path = self.beside.ok_or("the file needs others beside it")?.join(path_beside(uri)?);
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Bytes of a view, from `offset` on.
    fn view(&self, v: &gltf::buffer::View, offset: usize) -> Result<&[u8], String> {
        let unpacked = self.unpacked.get(&v.index()).map(Vec::as_slice);
        let all = unpacked.or_else(|| self.buffers.get(v.buffer().index()).and_then(|b| b.get(v.offset()..v.offset().checked_add(v.length())?)));
        all.and_then(|b| b.get(offset..)).ok_or_else(|| format!("view {} reaches outside its buffer", v.index()))
    }

    /// The numbers of an accessor, `n` for each of its elements.
    fn numbers(&self, a: &Accessor, n: usize) -> Result<Vec<f32>, String> {
        let bad = |what: &str| format!("accessor {} {what}", a.index());
        let has = match a.dimensions() {
            Dimensions::Scalar => 1,
            Dimensions::Vec2 => 2,
            Dimensions::Vec3 => 3,
            Dimensions::Vec4 => 4,
            _ => return Err(bad("is a matrix")),
        };
        if has < n {
            return Err(bad(&format!("has {has} numbers where {n} are needed")));
        }
        if a.count() > MAX_COUNT {
            return Err(bad("is too long"));
        }
        let one = a.data_type().size();
        let read = |b: &[u8]| -> f32 {
            let part = |v: f32, most: f32| if a.normalized() { (v / most).max(-1.0) } else { v };
            match a.data_type() {
                DataType::I8 => part(f32::from(b[0] as i8), 127.0),
                DataType::U8 => part(f32::from(b[0]), 255.0),
                DataType::I16 => part(f32::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                DataType::U16 => part(f32::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                DataType::U32 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
                DataType::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            }
        };
        let mut out = vec![0.0; a.count() * n];
        if let Some(v) = a.view() {
            let data = self.view(&v, a.offset())?;
            let step = v.stride().unwrap_or(has * one).max(1);
            for (k, to) in out.chunks_exact_mut(n).enumerate() {
                let from = data.get(k * step..k * step + has * one).ok_or_else(|| bad("reaches outside its view"))?;
                to.iter_mut().zip(from.chunks_exact(one)).for_each(|(t, b)| *t = read(b));
            }
        }
        if let Some(s) = a.sparse() {
            let (which, values) = (s.indices(), s.values());
            let (at, data) = (self.view(&which.view(), which.offset())?, self.view(&values.view(), values.offset())?);
            let wide = match which.index_type() {
                gltf::accessor::sparse::IndexType::U8 => 1,
                gltf::accessor::sparse::IndexType::U16 => 2,
                gltf::accessor::sparse::IndexType::U32 => 4,
            };
            let each = has * one;
            for k in 0..s.count().min(a.count()) {
                let (i, from) = at.get(k * wide..(k + 1) * wide).zip(data.get(k * each..(k + 1) * each)).ok_or_else(|| bad("is cut short"))?;
                let i = i.iter().rev().fold(0usize, |v, b| v << 8 | usize::from(*b));
                let to = out.get_mut(i * n..(i + 1) * n).ok_or_else(|| bad("changes what it does not have"))?;
                to.iter_mut().zip(from.chunks_exact(one)).for_each(|(t, b)| *t = read(b));
            }
        }
        if out.iter().any(|v| !v.is_finite()) {
            return Err(bad("holds what is no number"));
        }
        Ok(out)
    }

    /// Corners of the triangles.
    fn indices(&self, p: &gltf::Primitive, vertices: usize) -> Result<Vec<u32>, String> {
        let list: Vec<u32> = match p.indices() {
            None => (0..vertices as u32).collect(),
            Some(a) => {
                let v = a.view().ok_or("the corners of a mesh are missing")?;
                let (data, one) = (self.view(&v, a.offset())?, a.data_type().size());
                if a.count() > MAX_COUNT * 3 || !matches!(a.data_type(), DataType::U8 | DataType::U16 | DataType::U32) {
                    return Err(format!("accessor {} is no list of corners", a.index()));
                }
                let all = data.get(..a.count() * one).ok_or_else(|| format!("accessor {} reaches outside its view", a.index()))?;
                all.chunks_exact(one).map(|b| b.iter().rev().fold(0u32, |v, b| v << 8 | u32::from(*b))).collect()
            }
        };
        if list.iter().any(|i| *i as usize >= vertices) {
            return Err("a mesh names a vertex it does not have".into());
        }
        Ok(match p.mode() {
            Mode::TriangleStrip => list.windows(3).enumerate().flat_map(|(k, t)| if k % 2 == 0 { [t[0], t[1], t[2]] } else { [t[1], t[0], t[2]] }).collect(),
            Mode::TriangleFan => list.windows(2).skip(1).flat_map(|t| [list[0], t[0], t[1]]).collect(),
            _ => list[..list.len() / 3 * 3].to_vec(),
        })
    }

    fn image(&mut self, t: &gltf::Texture) -> Result<Picture, String> {
        let image = source(self.doc, t).ok_or("a texture has no picture that can be read here")?;
        if let Some(i) = self.images.get(&image.index()) {
            return Ok((image.index(), i.clone()));
        }
        let fetched;
        let bytes = match image.source() {
            gltf::image::Source::View { view, .. } => self.view(&view, 0)?,
            gltf::image::Source::Uri { uri, .. } => {
                fetched = self.fetch(uri)?;
                &fetched
            }
        };
        let name = image.name().map_or_else(|| image.index().to_string(), |n| format!("\"{n}\""));
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
        reader.limits(limits);
        let mut picture = reader.decode().map_err(|e| format!("picture {name}: {e}"))?.to_rgba8();
        let longest = picture.width().max(picture.height());
        if longest > self.side {
            let to = |v: u32| (u64::from(v) * u64::from(self.side) / u64::from(longest)).max(1) as u32;
            picture = image::imageops::resize(&picture, to(picture.width()), to(picture.height()), image::imageops::FilterType::Triangle);
            let side = self.side;
            self.note(format!("Textures were made smaller, to {side} pixels."));
        }
        let picture = Arc::new(picture);
        self.images.insert(image.index(), picture.clone());
        Ok((image.index(), picture))
    }

    fn keep(&mut self, key: Key, make: impl FnOnce() -> TextureData) -> u32 {
        if let Some(t) = self.made.get(&key) {
            return *t;
        }
        self.textures.push(Arc::new(make()));
        let n = self.textures.len() as u32 - 1;
        self.made.insert(key, n);
        n
    }

    fn texture(&mut self, t: &gltf::Texture, what: Use) -> Result<u32, String> {
        let (index, picture) = self.image(t)?;
        Ok(self.keep(Key::One(index, what), || {
            let mut p = (*picture).clone();
            match what {
                Use::Color(0) | Use::Glow => p.pixels_mut().for_each(|p| p[3] = 255),
                Use::Color(255) | Use::Bumps(100) => {}
                // The view cuts at 0.4.
                Use::Color(cut) => p.pixels_mut().for_each(|p| p[3] = (f32::from(p[3]) * 102.0 / f32::from(cut)).min(255.0) as u8),
                Use::Bumps(lean) => p.pixels_mut().for_each(|p| {
                    for k in 0..2 {
                        p[k] = ((f32::from(p[k]) - 127.5) * lean as f32 / 100.0 + 127.5).clamp(0.0, 255.0) as u8;
                    }
                }),
            }
            let format = match what {
                Use::Color(0) | Use::Glow => TextureFormat::Bc1,
                Use::Color(_) => TextureFormat::Bc3,
                Use::Bumps(_) => TextureFormat::Bc5,
            };
            packed(p, format, !matches!(what, Use::Bumps(_)), matches!(what, Use::Color(1..=254)))
        }))
    }

    /// One picture for occlusion (red), roughness (green) and metal (blue).
    fn worn(&mut self, surface: Option<gltf::Texture>, shade: Option<(gltf::Texture, f32)>) -> Result<Option<u32>, String> {
        let percent = shade.as_ref().map_or(0, |s| (s.1.clamp(0.0, 1.0) * 100.0).round() as i32);
        let surface = surface.map(|t| self.image(&t)).transpose()?;
        let shade = shade.map(|t| self.image(&t.0)).transpose()?;
        let number = |p: &Option<Picture>| p.as_ref().map(|p| p.0);
        let key = Key::Worn(number(&surface), number(&shade), percent);
        let Some((w, h)) = surface.as_ref().or(shade.as_ref()).map(|p| p.1.dimensions()) else { return Ok(None) };
        Ok(Some(self.keep(key, || {
            let fit = |p: &Picture| {
                if p.1.dimensions() == (w, h) {
                    p.1.clone()
                } else {
                    Arc::new(image::imageops::resize(&*p.1, w, h, image::imageops::FilterType::Triangle))
                }
            };
            let (surface, shade) = (surface.as_ref().map(fit), shade.as_ref().map(fit));
            let p = RgbaImage::from_fn(w, h, |x, y| {
                let [_, rough, metal, _] = surface.as_ref().map_or([255; 4], |s| s.get_pixel(x, y).0);
                let dark = shade.as_ref().map_or(0.0, |s| (255.0 - f32::from(s.get_pixel(x, y)[0])) * percent as f32 / 100.0);
                image::Rgba([255 - dark as u8, rough, metal, 255])
            });
            packed(p, TextureFormat::Bc1, false, false)
        })))
    }

    /// Every mesh, whether it is on a wheel, and where it stands.
    fn stands(&mut self, o: &Options) -> Result<Vec<(usize, bool, Mat)>, String> {
        let doc = self.doc;
        let roots: Vec<gltf::Node> = match doc.default_scene().or_else(|| doc.scenes().next()) {
            Some(s) => s.nodes().collect(),
            None => {
                let inner: BTreeSet<usize> = doc.nodes().flat_map(|n| n.children().map(|c| c.index()).collect::<Vec<_>>()).collect();
                doc.nodes().filter(|n| !inner.contains(&n.index())).collect()
            }
        };
        let base = into_editor(o);
        let mut out = Vec::new();
        let mut todo: Vec<(gltf::Node, Mat, bool, usize)> = roots.into_iter().map(|n| (n, base, false, 0)).collect();
        while let Some((node, above, wheel, depth)) = todo.pop() {
            if depth > MAX_DEPTH || todo.len() > MAX_PLACEMENTS {
                return Err("the nodes of the file lie in each other without end".into());
            }
            let at = times(&above, &node.transform().matrix());
            let wheel = wheel || o.vehicle && node.name().is_some_and(|n| Role::guess(n) == Role::Wheels);
            if let Some(mesh) = node.mesh() {
                if node.skin().is_some() {
                    self.note("It is shown as it was modelled, not as its skeleton stands.");
                }
                match self.copies(&node)? {
                    Some(copies) => out.extend(copies.iter().map(|c| (mesh.index(), wheel, times(&at, c)))),
                    None => out.push((mesh.index(), wheel, at)),
                }
                if out.len() > MAX_PLACEMENTS {
                    return Err(format!("more than {MAX_PLACEMENTS} objects stand in it"));
                }
            }
            todo.extend(node.children().map(|c| (c, at, wheel, depth + 1)));
        }
        if out.iter().any(|(_, _, at)| !at.iter().flatten().all(|v| v.is_finite())) {
            return Err("something in it stands nowhere".into());
        }
        Ok(out)
    }

    fn build(mut self, o: &Options) -> Result<Imported, String> {
        let doc = self.doc;
        let placed = self.stands(o)?;
        if doc.animations().next().is_some() {
            self.note("It does not move: animations are left out.");
        }
        let mut out = SceneOut::default();
        let mut made: HashMap<(usize, bool), Option<u32>> = HashMap::new();
        let mut about = About::default();
        let mut materials: BTreeMap<String, Role> = BTreeMap::new();
        let meshes: Vec<gltf::Mesh> = doc.meshes().collect();
        for (mesh, wheel, at) in placed {
            let n = match made.get(&(mesh, wheel)) {
                Some(n) => *n,
                None => {
                    let mut parts = Vec::new();
                    for p in meshes[mesh].primitives() {
                        let m = p.material();
                        let name = m.name().map_or_else(|| m.index().map_or("(none)".into(), |i| format!("material {i}")), str::to_owned);
                        let chosen = o.roles.get(&name).copied();
                        let role = chosen.unwrap_or_else(|| if wheel { Role::Wheels } else { Role::guess(&name) });
                        materials.entry(name).or_insert(role);
                        let part = self.part(&p).map_err(|e| format!("{}: {e}", meshes[mesh].name().unwrap_or("a mesh")))?;
                        parts.extend(part.map(|part| PartOut { piece: role.piece().filter(|_| o.vehicle), ..part }));
                    }
                    let n = (!parts.is_empty()).then_some(out.models.len() as u32);
                    if n.is_some() {
                        out.models.push(parts);
                    }
                    made.insert((mesh, wheel), n);
                    n
                }
            };
            if let Some(n) = n {
                about.triangles += out.models[n as usize].iter().map(|p| p.data.indices.len() / 3).sum::<usize>();
                out.placements.push((n, rows(&at)));
            }
        }
        if out.placements.is_empty() {
            return Err("there is nothing to see in it".into());
        }

        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (m, rows) in &out.placements {
            for p in out.models[*m as usize].iter().flat_map(|p| &p.data.positions) {
                let w = place(rows, *p);
                for k in 0..3 {
                    (lo[k], hi[k]) = (lo[k].min(w[k]), hi[k].max(w[k]));
                }
            }
        }
        about.size = [0, 1, 2].map(|k| hi[k] - lo[k]);
        if !about.size.iter().all(|s| s.is_finite()) {
            return Err("it has no size".into());
        }
        if o.foot {
            let foot = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, lo[2]];
            for (_, r) in &mut out.placements {
                (0..3).for_each(|k| r[k][3] -= foot[k]);
            }
        }
        if o.solid {
            out.solids = self.solids(&out, about.triangles);
        }
        out.textures = std::mem::take(&mut self.textures);
        about.textures = out.textures.len();
        about.materials = materials.into_iter().collect();
        told(doc, &mut about);
        about.notes = self.notes.into_iter().collect();
        Ok(Imported { scene: out, about })
    }

    /// Many of the same at once (EXT_mesh_gpu_instancing).
    fn copies(&self, node: &gltf::Node) -> Result<Option<Vec<Mat>>, String> {
        let Some(of) = node.extension_value("EXT_mesh_gpu_instancing").and_then(|v| v.get("attributes")) else { return Ok(None) };
        let get = |name: &str, n: usize| -> Result<Option<Vec<f32>>, String> {
            let Some(i) = of.get(name).and_then(|v| v.as_u64()) else { return Ok(None) };
            let a = self.doc.accessors().nth(i as usize).ok_or("copies of a mesh name an accessor that is not there")?;
            self.numbers(&a, n).map(Some)
        };
        let (at, turn, size) = (get("TRANSLATION", 3)?, get("ROTATION", 4)?, get("SCALE", 3)?);
        let long = |v: &Option<Vec<f32>>, n: usize| v.as_ref().map(|v| v.len() / n);
        let count = [long(&at, 3), long(&turn, 4), long(&size, 3)].into_iter().flatten().min().unwrap_or(0);
        if count > MAX_PLACEMENTS {
            return Err(format!("more than {MAX_PLACEMENTS} objects stand in it"));
        }
        let three = |v: &Option<Vec<f32>>, k: usize, or: f32| v.as_ref().map_or([or; 3], |v| [v[k * 3], v[k * 3 + 1], v[k * 3 + 2]]);
        let one = |k: usize| {
            let rotation = turn.as_ref().map_or([0.0, 0.0, 0.0, 1.0], |v| std::array::from_fn(|j| v[k * 4 + j]));
            gltf::scene::Transform::Decomposed { translation: three(&at, k, 0.0), rotation, scale: three(&size, k, 1.0) }.matrix()
        };
        Ok(Some((0..count).map(one).collect()))
    }

    fn solids(&mut self, out: &SceneOut, triangles: usize) -> Vec<Solid> {
        if triangles > MAX_SOLID {
            self.note("It has too many triangles for something to bump into: people walk through it here.");
            return Vec::new();
        }
        let mut s = Solid { flags: ALL_STOP, material: 0, thing: false, verts: Vec::new(), indices: Vec::new() };
        for (m, rows) in &out.placements {
            for p in &out.models[*m as usize] {
                let first = s.verts.len() as u32;
                s.verts.extend(p.data.positions.iter().map(|v| place(rows, *v)));
                s.indices.extend(p.data.indices.iter().map(|i| i + first));
            }
        }
        vec![s]
    }

    /// One mesh of one material. `None`: there is nothing of it to see.
    fn part(&mut self, p: &gltf::Primitive) -> Result<Option<PartOut>, String> {
        if matches!(p.mode(), Mode::Points | Mode::Lines | Mode::LineLoop | Mode::LineStrip) {
            self.note("Points and lines are left out.");
            return Ok(None);
        }
        let at = p.get(&Semantic::Positions).ok_or("it has no vertices")?;
        if at.view().is_none() && at.sparse().is_none() {
            return Err("it is packed in a way this editor cannot unpack: export it again without compression".into());
        }
        if p.morph_targets().next().is_some() {
            self.note("It is shown without its morph targets.");
        }
        let positions = threes(&self.numbers(&at, 3)?);
        let count = positions.len();
        let mut d = MeshData { indices: self.indices(p, count)?, positions, ..Default::default() };
        if d.indices.is_empty() {
            return Ok(None);
        }
        let same = |len: usize, what: &str| if len == count { Ok(()) } else { Err(format!("it has {len} {what} for {count} vertices")) };
        if let Some(a) = p.get(&Semantic::Normals) {
            d.normals = threes(&self.numbers(&a, 3)?);
            same(d.normals.len(), "normals")?;
        }
        if let Some(a) = p.get(&Semantic::Colors(0)) {
            // The view multiplies colours as they are in files, the format has them linear.
            d.colors = threes(&self.numbers(&a, 3)?).into_iter().map(|c| c.map(to_file)).collect();
            same(d.colors.len(), "colours")?;
        }
        let (mut part, lies) = self.material(&p.material())?;
        if part.texture.is_some() || part.maps.iter().any(Option::is_some) {
            if let Some(a) = p.get(&Semantic::TexCoords(lies.set)) {
                d.uvs = self.numbers(&a, 2)?.chunks_exact(2).map(|v| lies.apply([v[0], v[1]])).collect();
                same(d.uvs.len(), "texture coordinates")?;
            } else {
                self.note("Some textures are left out: their mesh does not say where they go.");
                (part.texture, part.maps) = (None, [None; 3]);
            }
        }
        if d.normals.is_empty() {
            d = flat(&d);
        }
        d.validate()?;
        part.data = d;
        Ok(Some(part))
    }

    /// What a material is in the view, and how its textures lie.
    fn material(&mut self, m: &gltf::Material) -> Result<(PartOut, Lies), String> {
        const TRANSFORM: &str = "KHR_texture_transform";
        let pbr = m.pbr_metallic_roughness();
        let old = m.pbr_specular_glossiness();
        let (factor, color_map) = match &old {
            Some(s) => (s.diffuse_factor(), s.diffuse_texture()),
            None => (pbr.base_color_factor(), pbr.base_color_texture()),
        };
        let metal_map = if old.is_some() { None } else { pbr.metallic_roughness_texture() };
        let metal_map = metal_map.map(|i| (Lies::of(&i), i.texture()));
        let glow_map = m.emissive_texture().map(|i| (Lies::of(&i), i.texture()));
        let bumps = m.normal_texture().map(|n| (Lies::by(n.tex_coord(), n.extension_value(TRANSFORM)), (n.texture(), n.scale())));
        let shade = m.occlusion_texture().map(|n| (Lies::by(n.tex_coord(), n.extension_value(TRANSFORM)), (n.texture(), n.strength())));
        // The view has one set of coordinates for each mesh: that of the first
        // of these there is. What lies otherwise is left out.
        let all = [color_map.as_ref().map(Lies::of), bumps.as_ref().map(|b| b.0), metal_map.as_ref().map(|m| m.0), glow_map.as_ref().map(|g| g.0)];
        let lies = all.into_iter().flatten().next().or(shade.as_ref().map(|s| s.0)).unwrap_or_default();
        let mut left = Vec::new();
        let metal_map = fitting(metal_map, &lies, "roughness and metal", &mut left);
        let glow_map = fitting(glow_map, &lies, "glow", &mut left);
        let bumps = fitting(bumps, &lies, "bumps", &mut left);
        let shade = fitting(shade, &lies, "occlusion", &mut left);
        for what in left {
            self.note(format!("A map of {what} is left out: it lies on its surface in another way than the colour."));
        }

        let mut part = PartOut { surface: Surface::Solid, ..Default::default() };
        let mut alpha = factor[3].clamp(0.0, 1.0);
        let mut cut = 0;
        match m.alpha_mode() {
            AlphaMode::Opaque => alpha = 1.0,
            AlphaMode::Mask => {
                part.surface = Surface::Cutout;
                // The factor counts for the cut as well.
                cut = (m.alpha_cutoff().unwrap_or(0.5) / alpha.max(0.01) * 255.0).clamp(1.0, 254.0) as u8;
                alpha = 1.0;
            }
            AlphaMode::Blend => (part.surface, cut) = (Surface::Glass, 255),
        }
        if let Some(t) = m.transmission().map(|t| t.transmission_factor()).filter(|t| *t > 0.0) {
            part.surface = Surface::Glass;
            alpha *= 1.0 - 0.8 * t.min(1.0);
            self.note("Glass is seen through, but does not bend what is behind it.");
        }
        let color = [factor[0], factor[1], factor[2]];
        part.color = [to_file(color[0]), to_file(color[1]), to_file(color[2]), alpha].map(|v| (v * 255.0).round() as u8);
        part.texture = color_map.map(|i| self.texture(&i.texture(), Use::Color(cut))).transpose()?;
        if part.surface == Surface::Cutout && part.texture.is_none() {
            part.surface = Surface::Solid;
        }
        if m.unlit() {
            // As bright as it is, whatever falls on it.
            (part.glow, part.maps[2]) = (color, part.texture);
            part.color = [0, 0, 0, part.color[3]];
            return Ok((part, lies));
        }

        let (rough, metal) = match &old {
            Some(s) => {
                let most = s.specular_factor().into_iter().fold(0.0, f32::max);
                (1.0 - s.glossiness_factor(), if s.specular_glossiness_texture().is_none() && most > 0.5 { 1.0 } else { 0.0 })
            }
            None => (pbr.roughness_factor(), pbr.metallic_factor()),
        };
        let coat = m.extension_value("KHR_materials_clearcoat").and_then(|v| v.get("clearcoatFactor")?.as_f64()).unwrap_or(0.0) as f32;
        if metal_map.is_some() || rough < 0.999 || metal > 0.0 || coat > 0.0 {
            part.shine = Some(Shine { rough, metal, coat, turn: None }.clamped());
        }
        part.maps[0] = bumps.map(|(t, lean)| self.texture(&t, Use::Bumps((lean.clamp(-4.0, 4.0) * 100.0).round() as i32))).transpose()?;
        part.maps[1] = self.worn(metal_map, shade)?;
        let strong = m.emissive_strength().unwrap_or(1.0).clamp(0.0, 1000.0);
        part.glow = m.emissive_factor().map(|v| v.max(0.0) * strong);
        if part.glow != [0.0; 3] {
            part.maps[2] = glow_map.map(|t| self.texture(&t, Use::Glow)).transpose()?;
        }
        for (name, what) in [("sheen", "the sheen of cloth"), ("iridescence", "colours that turn with the eye"), ("anisotropy", "brushed metal")] {
            if m.extension_value(&format!("KHR_materials_{name}")).is_some() {
                self.note(format!("The view does not show {what}."));
            }
        }
        Ok((part, lies))
    }
}

/// The map if it lies on its surface as `lies` says; else its name goes to `left`.
fn fitting<T>(map: Option<(Lies, T)>, lies: &Lies, what: &'static str, left: &mut Vec<&'static str>) -> Option<T> {
    let (own, map) = map?;
    if own == *lies {
        return Some(map);
    }
    left.push(what);
    None
}

fn threes(v: &[f32]) -> Vec<[f32; 3]> {
    v.chunks_exact(3).map(|v| [v[0], v[1], v[2]]).collect()
}

/// A linear colour as it is in files; the view undoes exactly this.
fn to_file(v: f32) -> f32 {
    v.clamp(0.0, 1.0).powf(1.0 / 2.2)
}

/// How a texture lies on a mesh: by which coordinates, and how they are changed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lies {
    set: u32,
    shift: [f32; 2],
    turn: f32,
    scale: [f32; 2],
}

impl Default for Lies {
    fn default() -> Self {
        Lies { set: 0, shift: [0.0; 2], turn: 0.0, scale: [1.0; 2] }
    }
}

impl Lies {
    fn of(i: &Info) -> Lies {
        match i.texture_transform() {
            Some(t) => Lies { set: t.tex_coord().unwrap_or(i.tex_coord()), shift: t.offset(), turn: t.rotation(), scale: t.scale() },
            None => Lies { set: i.tex_coord(), ..Default::default() },
        }
    }

    /// For the textures whose transform the crate does not read.
    fn by(set: u32, transform: Option<&serde_json::Value>) -> Lies {
        let Some(v) = transform else { return Lies { set, ..Default::default() } };
        let two = |name: &str, or: f32| [0, 1].map(|k| v.get(name).and_then(|a| a.get(k)?.as_f64()).map_or(or, |v| v as f32));
        Lies {
            set: v.get("texCoord").and_then(|v| v.as_u64()).map_or(set, |v| v as u32),
            shift: two("offset", 0.0),
            turn: v.get("rotation").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            scale: two("scale", 1.0),
        }
    }

    fn apply(&self, uv: [f32; 2]) -> [f32; 2] {
        let (s, c) = self.turn.sin_cos();
        let [u, v] = [uv[0] * self.scale[0], uv[1] * self.scale[1]];
        [c * u + s * v + self.shift[0], c * v - s * u + self.shift[1]]
    }
}

/// Every triangle with three vertices of its own, facing as it lies.
fn flat(d: &MeshData) -> MeshData {
    let pick = |v: &[[f32; 3]]| -> Vec<[f32; 3]> { d.indices.iter().filter_map(|i| v.get(*i as usize).copied()).collect() };
    let positions = pick(&d.positions);
    let normals = positions.chunks_exact(3).flat_map(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(Vec3::from);
        [(b - a).cross(c - a).normalized().to_array(); 3]
    });
    MeshData {
        normals: normals.collect(),
        indices: (0..positions.len() as u32).collect(),
        colors: pick(&d.colors),
        uvs: d.indices.iter().filter_map(|i| d.uvs.get(*i as usize).copied()).collect(),
        positions,
        layers: None,
    }
}

/// The picture and its smaller copies, as blocks the GPU reads. `cut`: its alpha
/// cuts holes.
fn packed(p: RgbaImage, format: TextureFormat, colors: bool, cut: bool) -> TextureData {
    let (width, height) = p.dimensions();
    let format = if width * height <= PLAIN { TextureFormat::Rgba8 } else { format };
    let mut t = TextureData { width, height, format, levels: 32 - width.max(height).leading_zeros(), data: Vec::new() };
    let full = if cut { covered(&p) } else { 0.0 };
    let mut level = p;
    for (n, (w, h, at)) in t.level_ranges().into_iter().enumerate() {
        if level.dimensions() != (w, h) {
            level = half(&level, w, h, colors);
        }
        let cut = (cut && n > 0).then(|| as_covered(&level, full, n));
        let level = cut.as_ref().unwrap_or(&level);
        let pack = match format {
            TextureFormat::Bc1 => texpresso::Format::Bc1,
            TextureFormat::Bc3 => texpresso::Format::Bc3,
            TextureFormat::Bc5 => texpresso::Format::Bc5,
            _ => {
                t.data.extend_from_slice(level.as_raw());
                continue;
            }
        };
        t.data.resize(at.end, 0);
        let weights = if colors { texpresso::COLOUR_WEIGHTS_PERCEPTUAL } else { texpresso::COLOUR_WEIGHTS_UNIFORM };
        let how = texpresso::Params { algorithm: texpresso::Algorithm::ClusterFit, weights, weigh_colour_by_alpha: format == TextureFormat::Bc3 };
        pack.compress(level.as_raw(), w as usize, h as usize, how, &mut t.data[at]);
    }
    t
}

/// The alpha under which the view cuts.
const CUT: u8 = 102;

/// How much of a picture is not cut out.
fn covered(p: &RgbaImage) -> f32 {
    p.pixels().filter(|p| p[3] >= CUT).count() as f32 / p.pixels().len().max(1) as f32
}

/// A smaller copy with as much cut out of it as of the full picture: the mean of
/// leaves and holes would be one or the other. The view makes up for that by
/// itself, by three tenths for each level; that is taken back.
fn as_covered(p: &RgbaImage, full: f32, level: usize) -> RgbaImage {
    let mut alphas: Vec<u8> = p.pixels().map(|p| p[3]).collect();
    alphas.sort_unstable_by(|a, b| b.cmp(a));
    let keep = (full * alphas.len() as f32).round() as usize;
    let least = alphas.get(keep.saturating_sub(1)).copied().unwrap_or(CUT).max(1);
    let by = f32::from(CUT) / f32::from(least) / (1.0 + 0.3 * level as f32);
    let mut p = p.clone();
    // A whisker over the line, or rounding puts what is on it under it.
    p.pixels_mut().for_each(|p| p[3] = if p[3] == 0 || keep == 0 { 0 } else { (f32::from(p[3]) * by).ceil().min(255.0) as u8 });
    p
}

/// The picture half as large: the mean of four pixels, of light where they are colours.
fn half(p: &RgbaImage, w: u32, h: u32, colors: bool) -> RgbaImage {
    let light: [f32; 256] = std::array::from_fn(|v| (v as f32 / 255.0).powf(if colors { 2.2 } else { 1.0 }));
    let back = |v: f32| (v.powf(if colors { 1.0 / 2.2 } else { 1.0 }) * 255.0).round() as u8;
    let (last_x, last_y) = (p.width() - 1, p.height() - 1);
    RgbaImage::from_fn(w, h, |x, y| {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| p.get_pixel((x * 2 + i).min(last_x), (y * 2 + j).min(last_y)).0);
        let mean = |k: usize| back(four.iter().map(|q| light[usize::from(q[k])]).sum::<f32>() / 4.0);
        let alpha = four.iter().map(|q| u32::from(q[3])).sum::<u32>().div_ceil(4) as u8;
        image::Rgba([mean(0), mean(1), mean(2), alpha])
    })
}

/// The Creative Commons licence a text speaks of. Where it speaks of two, as
/// "CC BY, after a CC0 model", the one that asks for something is the one to keep.
fn named_license(text: &str) -> Option<String> {
    let t = text.to_ascii_uppercase().replace('-', " ");
    if !t.contains("CC BY") && t.contains("CC0") {
        return Some("CC0".into());
    }
    let mut name = "CC-BY".to_string();
    for word in t.split_once("CC BY")?.1.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric())) {
        match word {
            "NC" | "SA" | "ND" => name += &format!("-{word}"),
            "4.0" | "3.0" | "2.5" | "2.0" => return Some(format!("{name} {word}")),
            _ => break,
        }
    }
    Some(name)
}

/// What the file says about who made it: the format has one field for it, some
/// sites write more.
fn told(doc: &Document, about: &mut About) {
    let asset = &doc.as_json().asset;
    let more: serde_json::Value = asset.extras.as_ref().and_then(|e| serde_json::from_str(e.get()).ok()).unwrap_or_default();
    let clean = |t: &str| t.chars().filter(|c| !c.is_control()).take(300).collect::<String>();
    let text = |name: &str| clean(more.get(name).and_then(|v| v.as_str()).unwrap_or_default());
    (about.title, about.author, about.license, about.source) = (text("title"), text("author"), text("license"), text("source"));
    let held = clean(asset.copyright.as_deref().unwrap_or_default());
    if about.license.is_empty() {
        about.license = named_license(&held).unwrap_or_default();
    }
    if about.author.is_empty() {
        about.author = held;
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Puts a file together: its structure, and its data as the second chunk.
    fn glb(json: &Value, bin: &[u8]) -> Vec<u8> {
        let (mut json, mut bin) = (json.to_string().into_bytes(), bin.to_vec());
        json.resize(json.len().next_multiple_of(4), b' ');
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut b = b"glTF\x02\0\0\0".to_vec();
        b.extend((28 + json.len() as u32 + bin.len() as u32).to_le_bytes());
        for (kind, data) in [(b"JSON", json), (b"BIN\0", bin)] {
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(kind);
            b.extend(data);
        }
        b
    }

    /// Data put one after the other, and the views and accessors of it.
    #[derive(Default)]
    struct Data {
        bin: Vec<u8>,
        views: Vec<Value>,
        accessors: Vec<Value>,
    }

    impl Data {
        fn view(&mut self, bytes: &[u8]) -> usize {
            self.bin.resize(self.bin.len().next_multiple_of(4), 0);
            self.views.push(json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len()}));
            self.bin.extend(bytes);
            self.views.len() - 1
        }

        fn floats(&mut self, kind: &str, each: &[&[f32]]) -> usize {
            let bytes: Vec<u8> = each.iter().copied().flatten().flat_map(|v| v.to_le_bytes()).collect();
            let view = self.view(&bytes);
            let ends = |f: fn(f32, f32) -> f32| -> Vec<f32> { (0..each[0].len()).map(|k| each.iter().map(|v| v[k]).reduce(f).unwrap()).collect() };
            self.accessors
                .push(json!({"bufferView": view, "componentType": 5126, "count": each.len(), "type": kind, "min": ends(f32::min), "max": ends(f32::max)}));
            self.accessors.len() - 1
        }

        fn file(&self, mut rest: Value) -> Vec<u8> {
            rest["asset"] = json!({"version": "2.0", "copyright": "Made by hand, CC BY-SA 4.0"});
            rest["buffers"] = json!([{"byteLength": self.bin.len().next_multiple_of(4)}]);
            (rest["bufferViews"], rest["accessors"]) = (json!(self.views), json!(self.accessors));
            glb(&rest, &self.bin)
        }
    }

    const CORNERS: [&[f32]; 3] = [&[0.0, 0.0, 0.0], &[2.0, 0.0, 0.0], &[0.0, 3.0, 1.0]];

    /// The smallest file there is: one triangle.
    pub fn triangle() -> Vec<u8> {
        let mut d = Data::default();
        let at = d.floats("VEC3", &CORNERS);
        d.file(json!({"nodes": [{"mesh": 0}], "meshes": [{"primitives": [{"attributes": {"POSITION": at}}]}]}))
    }

    fn png(p: &RgbaImage) -> Vec<u8> {
        let mut b = std::io::Cursor::new(Vec::new());
        p.write_to(&mut b, image::ImageFormat::Png).unwrap();
        b.into_inner()
    }

    /// A square with every kind of map, on a wheel and turned.
    fn rich() -> Vec<u8> {
        let mut d = Data::default();
        let at = d.floats("VEC3", &[&[0.0, 0.0, 0.0], &[1.0, 0.0, 0.0], &[1.0, 1.0, 0.0], &[0.0, 1.0, 0.0]]);
        let uv = d.floats("VEC2", &[&[0.0, 1.0], &[1.0, 1.0], &[1.0, 0.0], &[0.0, 0.0]]);
        let corners = d.view(&[0, 1, 2, 3]);
        d.accessors.push(json!({"bufferView": corners, "componentType": 5121, "count": 4, "type": "SCALAR"}));
        let strip = d.accessors.len() - 1;
        let images: Vec<Value> = [[200, 100, 50, 255], [128, 128, 255, 255], [40, 90, 160, 255], [0, 255, 0, 255]]
            .map(|c| {
                let v = d.view(&png(&RgbaImage::from_pixel(256, 256, image::Rgba(c))));
                json!({"bufferView": v, "mimeType": "image/png"})
            })
            .into();
        let t = |i: usize| json!({"index": i, "extensions": {"KHR_texture_transform": {"scale": [2.0, 2.0], "offset": [0.5, 0.0]}}});
        d.file(json!({
            "extensionsUsed": ["KHR_texture_transform", "KHR_materials_clearcoat", "KHR_materials_emissive_strength"],
            "extensionsRequired": ["KHR_texture_transform", "KHR_materials_clearcoat"],
            "images": images, "textures": [{"source": 0}, {"source": 1}, {"source": 2}, {"source": 3}],
            "materials": [{
                "name": "Rim metal",
                "pbrMetallicRoughness": {"baseColorTexture": t(0), "metallicRoughnessTexture": t(2), "roughnessFactor": 0.5},
                "normalTexture": t(1), "occlusionTexture": t(2), "emissiveTexture": t(3), "emissiveFactor": [1.0, 0.5, 0.0],
                "extensions": {"KHR_materials_clearcoat": {"clearcoatFactor": 0.7}, "KHR_materials_emissive_strength": {"emissiveStrength": 2.0}}
            }],
            "meshes": [{"primitives": [{"attributes": {"POSITION": at, "TEXCOORD_0": uv}, "indices": strip, "mode": 6, "material": 0}]}],
            "nodes": [{"name": "car", "children": [1, 2], "translation": [0.0, 5.0, 0.0]}, {"name": "Wheel_FL", "mesh": 0, "translation": [1.0, 0.0, 2.0]}, {"mesh": 0}],
            "scenes": [{"nodes": [0]}]
        }))
    }

    /// Reads what was imported the way the view gets it.
    fn shown(model: &Imported) -> crate::worldscene::WorldScene {
        crate::worldscene::load_mmscene(&model.scene.to_bytes()).unwrap()
    }

    #[test]
    fn a_triangle_stands_the_right_way_round() {
        let keep = Options { foot: false, ..Default::default() };
        let w = shown(&from_bytes(&triangle(), None, &keep).unwrap());
        // To its left is west, up is up, its front is north.
        let (lo, hi) = w.bounds.unwrap();
        assert_eq!((lo, hi), ([-2.0, 0.0, 0.0], [0.0, 1.0, 3.0]));
        assert!(w.solids.len() == 1 && w.solids[0].flags == ALL_STOP);
        // It has no normals of its own: they come from how it lies.
        let i = &w.instances[0];
        let n = i.normal_model().transform_vector(Vec3::from(i.data.normals[0])).normalized();
        assert!((n - Vec3::new(0.0, 3.0, -1.0).normalized()).length() < 1e-4, "{n:?}");

        let m = from_bytes(&triangle(), None, &Options { scale: 0.5, turn: 90.0, ..Default::default() }).unwrap();
        assert_eq!((m.about.license.as_str(), m.about.triangles), ("CC-BY-SA 4.0", 1));
        let (lo, hi) = shown(&m).bounds.unwrap();
        // Half as large, its front to the west, on the middle of its foot.
        for (a, b) in lo.iter().chain(&hi).zip([-0.25, -0.5, 0.0, 0.25, 0.5, 1.5]) {
            assert!((a - b).abs() < 1e-5, "{lo:?} {hi:?}");
        }
    }

    #[test]
    fn materials_come_with_all_their_maps() {
        let m = from_bytes(&rich(), None, &Options { vehicle: true, ..Default::default() }).unwrap();
        assert_eq!(m.about.materials, [("Rim metal".to_string(), Role::Wheels)]);
        assert!(m.about.notes.is_empty(), "{:?}", m.about.notes);
        let w = shown(&m);
        assert_eq!((w.instances.len(), w.textures, w.solids[0].indices.len()), (2, 4, 12));
        let i = &w.instances[0];
        assert_eq!(i.material.shine, Some(Shine { rough: 0.5, metal: 1.0, coat: 0.7, turn: None }));
        let glow = i.material.glow.as_ref().unwrap();
        assert_eq!((glow.color, glow.texture.is_some()), ([2.0, 1.0, 0.0], true));
        let format = |t: &Option<Arc<TextureData>>| t.as_ref().map(|t| (t.format, t.width, t.levels));
        assert_eq!(format(&i.texture), Some((TextureFormat::Bc1, 256, 9)));
        assert_eq!(format(&i.material.bumps), Some((TextureFormat::Bc5, 256, 9)));
        assert_eq!(format(&i.material.worn), Some((TextureFormat::Bc1, 256, 9)));
        // Moved as the transform says.
        assert_eq!(i.data.uvs[0], [0.5, 2.0]);
        // Both are of the wheels by the name of the material; with the role chosen by hand, neither.
        assert_eq!(w.pieces, [(0, 35), (1, 35)]);
        let roles = BTreeMap::from([("Rim metal".to_string(), Role::Body)]);
        let m = from_bytes(&rich(), None, &Options { vehicle: true, roles, ..Default::default() }).unwrap();
        assert_eq!(shown(&m).pieces, [(0, 0), (1, 0)]);
    }

    #[test]
    fn small_copies_keep_as_much_as_the_large_one() {
        // A leaf in eight pixels of each sixteen.
        let p = RgbaImage::from_fn(512, 512, |x, y| image::Rgba([0, 255, 0, if x % 4 < 2 && y % 4 < 2 { 255 } else { 0 }]));
        assert!((covered(&p) - 0.25).abs() < 1e-6);
        let mut level = p.clone();
        for n in 1..6 {
            level = half(&level, 512 >> n, 512 >> n, true);
            let c = as_covered(&level, 0.25, n);
            // As the view reads it.
            let kept = c.pixels().filter(|p| f32::from(p[3]) * (1.0 + 0.3 * n as f32) >= 102.0).count() as f32 / c.pixels().len() as f32;
            // Where everything is equal it can only be all or nothing.
            assert!((kept - 0.25).abs() < 0.01 || kept == 1.0, "level {n}: {kept}");
        }
        let steps = RgbaImage::from_fn(256, 256, |x, _| image::Rgba([0, 0, 0, x as u8]));
        let small = half(&steps, 128, 128, false);
        let c = as_covered(&small, covered(&steps), 1);
        let cut = (0..128).find(|x| f32::from(c.get_pixel(*x, 0)[3]) * 1.3 >= 102.0).unwrap();
        assert!((50..=52).contains(&cut), "{cut}");
    }

    #[test]
    fn licences_are_read_out_of_the_one_field_there_is() {
        let of = |t: &str| named_license(t).unwrap_or_default();
        assert_eq!(of("Copyright 2018 Somebody, Inc, CC-BY 4.0 https://x - Model by E."), "CC-BY 4.0");
        assert_eq!(of("Asset is CC BY 4.0 International, created by E."), "CC-BY 4.0");
        assert_eq!(of("CC BY 4.0 International, changes by E. Original by F, CC0 x.com"), "CC-BY 4.0");
        assert_eq!((of("Public domain (CC0). A car."), of("CC-BY-NC-4.0"), of("All rights reserved")), ("CC0".into(), "CC-BY-NC 4.0".into(), String::new()));
    }

    #[test]
    fn a_file_reaches_for_nothing_but_what_lies_beside_it() {
        assert_eq!(path_beside("textures/a%20b.png").unwrap(), PathBuf::from("textures/a b.png"));
        for bad in ["../x.png", "a/../../x", "/etc/x", "\\\\server\\x.png", "C:/x.png", "http://x/y.png", "%2e%2e/x", "", "%zz"] {
            assert!(path_beside(bad).is_err(), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        let bytes: Vec<u8> = CORNERS.iter().copied().flatten().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.path().join("data.bin"), &bytes).unwrap();
        let file = |uri: &str| {
            json!({
                "asset": {"version": "2.0"}, "buffers": [{"byteLength": 36, "uri": uri}], "bufferViews": [{"buffer": 0, "byteLength": 36}],
                "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [2.0, 3.0, 1.0]}],
                "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}], "nodes": [{"mesh": 0}]
            })
            .to_string()
        };
        let read = |uri: &str| from_bytes(file(uri).as_bytes(), Some(dir.path()), &Options::default()).map(|m| m.about.triangles);
        assert_eq!(read("data.bin"), Ok(1));
        assert_eq!(read(&format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes))), Ok(1));
        assert!(read("../data.bin").unwrap_err().contains("does not lie beside it"));
        assert!(read("gone.bin").is_err());
    }

    #[test]
    fn what_cannot_be_shown_is_said() {
        let o = Options::default();
        let with = |change: &dyn Fn(&mut Value)| {
            let mut d = Data::default();
            let at = d.floats("VEC3", &CORNERS);
            let mut v = json!({"nodes": [{"mesh": 0}], "meshes": [{"primitives": [{"attributes": {"POSITION": at}}]}]});
            change(&mut v);
            from_bytes(&d.file(v), None, &o).map(|m| m.about.notes).map_err(|e| e.to_string())
        };
        let packed = with(&|v| v["extensionsRequired"] = json!(["KHR_draco_mesh_compression"])).unwrap_err();
        assert!(packed.contains("KHR_draco_mesh_compression") && packed.contains("without compression"), "{packed}");
        assert!(with(&|v| v["extensionsRequired"] = json!(["XX_secret"])).unwrap_err().contains("XX_secret"));
        assert_eq!(with(&|v| v["nodes"] = json!([])), Err("there is nothing to see in it".into()));
        assert!(with(&|v| v["meshes"][0]["primitives"][0]["mode"] = json!(1)).unwrap_err().contains("nothing to see"));
        // Nodes that hold each other.
        assert!(with(&|v| {
            v["nodes"] = json!([{"mesh": 0, "children": [1]}, {"children": [0]}]);
            v["scenes"] = json!([{"nodes": [0]}]);
        })
        .unwrap_err()
        .contains("without end"));
    }

    /// A triangle whose corners and vertices are packed, in a buffer that only holds their place.
    fn packed_triangle() -> Vec<u8> {
        use meshopt_rs::{index, vertex};
        let corners: Vec<[f32; 3]> = CORNERS.iter().map(|c| [c[0], c[1], c[2]]).collect();
        let (mut a, mut b) = (vec![0; vertex::buffer::encode_vertex_buffer_bound(3, 12)], vec![0; 64]);
        let n = vertex::buffer::encode_vertex_buffer(&mut a, &corners, vertex::VertexEncodingVersion::V0).unwrap();
        let m = index::buffer::encode_index_buffer(&mut b, &[0, 1, 2], index::IndexEncodingVersion::V1).unwrap();
        a.truncate(n);
        a.extend(&b[..m]);
        let view = |at: usize, long: usize, stride: usize, packed: Value| {
            let mut v = json!({"buffer": 1, "byteOffset": at, "byteLength": long, "extensions": {"EXT_meshopt_compression": packed}});
            v.as_object_mut().unwrap().extend((stride > 2).then(|| ("byteStride".to_owned(), json!(stride))));
            v
        };
        let v = json!({
            "asset": {"version": "2.0"},
            "extensionsUsed": ["EXT_meshopt_compression"], "extensionsRequired": ["EXT_meshopt_compression"],
            "buffers": [{"byteLength": a.len().next_multiple_of(4)}, {"byteLength": 44, "extensions": {"EXT_meshopt_compression": {"fallback": true}}}],
            "bufferViews": [
                view(0, 36, 12, json!({"buffer": 0, "byteOffset": 0, "byteLength": n, "byteStride": 12, "count": 3, "mode": "ATTRIBUTES"})),
                view(36, 6, 2, json!({"buffer": 0, "byteOffset": n, "byteLength": m, "byteStride": 2, "count": 3, "mode": "TRIANGLES"})),
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [2.0, 3.0, 1.0]},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"},
            ],
            "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        });
        glb(&v, &a)
    }

    #[test]
    fn packed_files_show_the_same() {
        let o = Options::default();
        let (plain, packed) = (from_bytes(&triangle(), None, &o).unwrap(), from_bytes(&packed_triangle(), None, &o).unwrap());
        let (a, b) = (&plain.scene.models[0][0].data, &packed.scene.models[0][0].data);
        let corners = |d: &MeshData| d.indices.iter().map(|i| d.positions[*i as usize]).collect::<Vec<_>>();
        assert_eq!(corners(a), corners(b));
    }

    #[test]
    fn broken_files_are_refused_and_never_crash() {
        for (n, good) in [triangle(), rich(), packed_triangle()].into_iter().enumerate() {
            let o = Options { side: 64, ..Default::default() };
            for cut in (0..good.len()).step_by(if n == 0 { 1 } else { 97 }) {
                assert!(from_bytes(&good[..cut], None, &o).is_err(), "cut at {cut}");
            }
            // One byte at a time is something else.
            for at in (0..good.len()).step_by(if n == 0 { 1 } else { 41 }) {
                for to in [0, b'9', 255] {
                    let mut b = good.clone();
                    b[at] = to;
                    let _ = from_bytes(&b, None, &o);
                }
            }
        }
    }
}

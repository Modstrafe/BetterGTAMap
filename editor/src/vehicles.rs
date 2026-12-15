//! The vehicles of the installed game: which there are, small pictures of all
//! of them to choose from, and their models.
//!
//! The game's files name no vehicle: one is known by the hash of its name. It
//! is written as `0x` and 16 digits where a name goes, and a name somebody types
//! is hashed to find it here.

use crate::gamedetect;
use crate::photo;
use crate::propmodels::PropModels;
use eframe::egui::{self, Color32};
use image::RgbaImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use vodka_view3d::MeshInstance;

/// A folder to take the vehicles from instead of the game: [`LIST_FILE`] and a
/// `<0x…>.mmscene` for each.
pub const VEHICLES_ENV: &str = "VODKA_VEHICLES";
pub const LIST_FILE: &str = "vehicles.list";

/// One small picture, pixels.
pub const CELL: [u32; 2] = [176, 110];
const COLUMNS: u32 = 16;
/// Behind the vehicles: they are white or black, most of them.
const BACKDROP: Color32 = Color32::from_rgb(66, 74, 86);

/// What a vehicle is painted when nobody chose a paint.
pub const WHITE: [u8; 3] = [255; 3];

/// Whether a part wears the paint of the body: the shell, bonnet, bumpers, roof
/// and boot, the doors and the wings. The numbers are the same for all vehicles;
/// what they are is known from the bones that carry them.
pub fn is_body(piece: u8) -> bool {
    matches!(piece, 0..=5 | 59..=64)
}

/// The colour of a part. The game keeps what its vehicles are made of outside
/// their models: but for the paint, these are our own greys by what a part is.
fn tone(piece: u8, paint: [u8; 3]) -> Color32 {
    match piece {
        p if is_body(p) => Color32::from_rgb(paint[0], paint[1], paint[2]),
        35 => Color32::from_gray(52),        // tyres
        42..=57 => Color32::from_gray(96),   // seats, panels and the like inside
        _ => Color32::from_gray(150),
    }
}

/// Colour the parts of a vehicle.
pub fn paint(parts: &mut [MeshInstance], pieces: &[(usize, u8)], paint: [u8; 3]) {
    for (i, piece) in pieces {
        if let Some(p) = parts.get_mut(*i) {
            p.color = tone(*piece, paint);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub key: u64,
    /// Number in [`List::kinds`].
    pub kind: usize,
    /// Width, length and height, metres.
    pub size: [f32; 3],
}

impl Listed {
    /// What goes into a file where the name of the model belongs.
    pub fn name(&self) -> String {
        format!("0x{:016x}", self.key)
    }
}

#[derive(Debug, Default)]
pub struct List {
    pub kinds: Vec<String>,
    pub all: Vec<Listed>,
    by: HashMap<u64, usize>,
}

impl List {
    /// "MMVEHIC2"; u32 count of kinds, each a u8 length and that much text; u32
    /// count of vehicles, for each u64 model, u32 kind, f32 lo[3], hi[3].
    pub fn parse(bytes: &[u8]) -> Result<List, String> {
        let short = || "the list of vehicles is cut short".to_string();
        let mut rest = bytes.strip_prefix(b"MMVEHIC2").ok_or("not a list of vehicles")?;
        let mut take = |n: usize| {
            let (a, b) = rest.split_at_checked(n).ok_or_else(short)?;
            rest = b;
            Ok::<&[u8], String>(a)
        };
        let u32_of = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let mut list = List::default();
        for _ in 0..u32_of(take(4)?) {
            let n = take(1)?[0] as usize;
            list.kinds.push(String::from_utf8_lossy(take(n)?).into_owned());
        }
        for _ in 0..u32_of(take(4)?) {
            let b = take(36)?;
            let key = u64::from_le_bytes(b[..8].try_into().map_err(|_| short())?);
            let kind = u32_of(&b[8..]) as usize;
            let f = |k: usize| f32::from_le_bytes([b[12 + k * 4], b[13 + k * 4], b[14 + k * 4], b[15 + k * 4]]);
            let size = [0, 1, 2].map(|k| f(k + 3) - f(k));
            if kind >= list.kinds.len() || !size.iter().all(|s| s.is_finite() && *s >= 0.0) {
                return Err("the list of vehicles makes no sense".into());
            }
            list.by.insert(key, list.all.len());
            list.all.push(Listed { key, kind, size });
        }
        Ok(list)
    }

    /// The vehicle a file means by `model`: a name, or `0x` and 16 digits.
    pub fn find(&self, model: &str) -> Option<usize> {
        self.by.get(&model_key(model)).copied()
    }
}

/// The number the game knows a model by (`model_key` in `sdk/src/native.cpp`),
/// or the number itself when written as `0x` and 16 digits.
pub fn model_key(name: &str) -> u64 {
    let name = name.trim().to_ascii_lowercase();
    match name.strip_prefix("0x").filter(|d| d.len() == 16).map(|d| u64::from_str_radix(d, 16)) {
        Some(Ok(k)) => k,
        _ => murmur3(name.as_bytes()),
    }
}

/// The first half of MurmurHash3 x64_128 with seed 0.
fn murmur3(data: &[u8]) -> u64 {
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;
    let mix1 = |k: u64| k.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    let mix2 = |k: u64| k.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
    let end = |mut k: u64| {
        for m in [0xff51_afd7_ed55_8ccd, 0xc4ce_b9fe_1a85_ec53] {
            k = (k ^ (k >> 33)).wrapping_mul(m);
        }
        k ^ (k >> 33)
    };
    // Up to 8 bytes as a number; nothing is 0 and leaves the state alone.
    let word = |b: &[u8]| b.iter().rev().fold(0u64, |w, &c| w << 8 | c as u64);
    let (mut h1, mut h2) = (0u64, 0u64);
    let blocks = data.chunks_exact(16);
    let tail = blocks.remainder();
    for b in blocks {
        h1 = (h1 ^ mix1(word(&b[..8]))).rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52dc_e729);
        h2 = (h2 ^ mix2(word(&b[8..]))).rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }
    h1 ^= mix1(word(&tail[..tail.len().min(8)]));
    h2 ^= mix2(word(&tail[tail.len().min(8)..]));
    h1 ^= data.len() as u64;
    h2 ^= data.len() as u64;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    (h1, h2) = (end(h1), end(h2));
    h1.wrapping_add(h2)
}

enum News {
    List(List),
    /// Pictures of them all in one, or why there are none.
    Sheet(Result<RgbaImage, String>),
}

/// What the vehicles screen has of the game.
#[derive(Default)]
pub struct Garage {
    pub models: PropModels,
    pub list: Option<List>,
    sheet: Option<egui::TextureHandle>,
    pub sheet_error: Option<String>,
    job: Option<Receiver<Result<News, String>>>,
    pub error: Option<String>,
    started: bool,
}

impl Garage {
    /// From the folder [`VEHICLES_ENV`] names, else from the installed game when
    /// `game` allows it. Nothing is read before the first [`Garage::update`].
    pub fn new(game: bool) -> Garage {
        let folder = std::env::var_os(VEHICLES_ENV).map(PathBuf::from);
        if folder.is_none() && !game {
            return Garage { started: true, ..Default::default() };
        }
        Garage { models: PropModels::vehicles(folder), ..Default::default() }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some() || self.models.busy()
    }

    /// Once per frame while the screen is open, with the model it shows.
    pub fn update(&mut self, shown: Option<&str>, ctx: &egui::Context) {
        if !self.started {
            self.started = true;
            let (tx, rx) = std::sync::mpsc::channel();
            let (ctx, folder) = (ctx.clone(), std::env::var_os(VEHICLES_ENV).map(PathBuf::from));
            std::thread::spawn(move || {
                let send = |n| {
                    let _ = tx.send(n);
                    ctx.request_repaint();
                };
                match read_list(folder.as_deref()) {
                    Ok((list, at)) => {
                        let names: Vec<String> = list.all.iter().map(Listed::name).collect();
                        send(Ok(News::List(list)));
                        send(Ok(News::Sheet(pictures(&names, folder.as_deref(), &at))));
                    }
                    Err(e) => send(Err(e)),
                }
            });
            self.job = Some(rx);
        }
        while let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(Ok(News::List(l))) => self.list = Some(l),
                Ok(Ok(News::Sheet(Ok(img)))) => {
                    self.sheet = Some(to_texture(img, ctx));
                    self.job = None;
                }
                Ok(Ok(News::Sheet(Err(e)))) => {
                    self.sheet_error = Some(e);
                    self.job = None;
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    self.job = None;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.error.get_or_insert_with(|| "reading the list of vehicles stopped unexpectedly".into());
                    self.job = None;
                }
            }
        }
        self.models.update(shown.into_iter(), ctx);
    }

    /// The small picture of vehicle `i` of the list: the texture and what part of it.
    pub fn picture(&self, i: usize) -> Option<(egui::TextureId, egui::Rect)> {
        let t = self.sheet.as_ref()?;
        let rows = (self.list.as_ref()?.all.len() as u32).div_ceil(COLUMNS).max(1);
        let i = i as u32;
        let (w, h) = (1.0 / COLUMNS as f32, 1.0 / rows as f32);
        let min = egui::pos2((i % COLUMNS) as f32 * w, (i / COLUMNS) as f32 * h);
        Some((t.id(), egui::Rect::from_min_size(min, egui::vec2(w, h))))
    }
}

fn read_list(folder: Option<&Path>) -> Result<(List, PathBuf), String> {
    let path = match folder {
        Some(d) => d.join(LIST_FILE),
        None => gamedetect::ensure_vehicle_list()?,
    };
    let list = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| List::parse(&b)).map_err(|e| {
        if folder.is_none() {
            // Written anew the next time.
            let _ = std::fs::remove_file(&path);
        }
        format!("{}: {e}", path.display())
    })?;
    Ok((list, path))
}

/// The pictures of all vehicles in one, from the cache beside the list or taken
/// now of their coarse models.
fn pictures(names: &[String], folder: Option<&Path>, list: &Path) -> Result<RgbaImage, String> {
    let kept = folder.is_none().then(|| list.with_file_name("vehicles_v2.png"));
    let size = (COLUMNS * CELL[0], (names.len() as u32).div_ceil(COLUMNS) * CELL[1]);
    if let Some(img) = kept.as_ref().filter(|p| p.is_file()).and_then(|p| image::open(p).ok()) {
        if (img.width(), img.height()) == size {
            return Ok(img.to_rgba8());
        }
    }
    let made;
    let dir = match folder {
        Some(d) => d,
        None => {
            made = tempfile::tempdir().map_err(|e| format!("no temporary folder: {e}"))?;
            gamedetect::coarse_vehicles(names, made.path())?;
            made.path()
        }
    };
    let scenes = names.iter().map(|n| {
        let scene = std::fs::read(dir.join(format!("{n}.mmscene"))).map_err(|e| e.to_string()).and_then(|b| crate::worldscene::load_mmscene(&b));
        let meshes = scene.map(|s| painted(s, WHITE)).unwrap_or_else(|e| {
            eprintln!("{n}: {e}");
            Vec::new()
        });
        vodka_view3d::Scene { meshes, hide_grid: true, ..Default::default() }
    });
    let style = vodka_view3d::Style { sky: BACKDROP, horizon: BACKDROP, ground: BACKDROP, ..Default::default() };
    let sheet = photo::sheet(&photo::portraits(scenes, &photo::FRONT_QUARTER, &style, CELL)?, CELL, COLUMNS);
    if let Some(p) = kept {
        gamedetect::drop_older(&p);
        // Without it they are taken again the next time.
        if let Err(e) = sheet.save(&p) {
            eprintln!("{}: {e}", p.display());
        }
    }
    Ok(sheet)
}

/// The parts of a vehicle's scene in its colours.
pub fn painted(scene: crate::worldscene::WorldScene, color: [u8; 3]) -> Vec<MeshInstance> {
    let mut parts = scene.instances;
    paint(&mut parts, &scene.pieces, color);
    parts
}

fn to_texture(img: RgbaImage, ctx: &egui::Context) -> egui::TextureHandle {
    let most = ctx.input(|i| i.max_texture_side) as u32;
    let img = if img.width().max(img.height()) > most {
        image::imageops::thumbnail(&img, img.width().min(most), img.height().min(most))
    } else {
        img
    };
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture("vehicles", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
}

/// A list as the reader writes it, for tests and the check of the interface.
pub fn list_file(kinds: &[&str], vehicles: &[(u64, u32, [f32; 3], [f32; 3])]) -> Vec<u8> {
    let mut b = b"MMVEHIC2".to_vec();
    b.extend((kinds.len() as u32).to_le_bytes());
    for k in kinds {
        b.push(k.len() as u8);
        b.extend(k.as_bytes());
    }
    b.extend((vehicles.len() as u32).to_le_bytes());
    for (key, kind, lo, hi) in vehicles {
        b.extend(key.to_le_bytes());
        b.extend(kind.to_le_bytes());
        b.extend(lo.iter().chain(hi).flat_map(|f| f.to_le_bytes()));
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_keys_are_those_of_the_mod() {
        // The same as in tests/unit/world_tests.cpp.
        assert_eq!(model_key("player_story000_00"), 0x6B13_B6B4_3F95_9856);
        assert_eq!(model_key("PROP_AM_GURNEY_01A"), 0x69A9_0EE1_8852_48A2);
        assert_eq!(model_key(" 0x69a90ee1885248A2 "), 0x69A9_0EE1_8852_48A2);
        // Not a number of 16 digits: a name like any other.
        assert_ne!(model_key("0x12"), 0x12);
        assert_ne!(model_key("0x69a90ee1885248zz"), 0);
    }

    #[test]
    fn paint_goes_on_the_body_only() {
        let scene = |piece| crate::worldscene::load_mmscene(&crate::propmodels::box_scene([0.0; 3], [1.0; 3], [9, 8, 7, 255], piece)).unwrap();
        let color = |piece| painted(scene(piece), [200, 30, 10])[0].color;
        assert_eq!((color(Some(0)), color(Some(59))), (Color32::from_rgb(200, 30, 10), Color32::from_rgb(200, 30, 10)));
        assert_ne!(color(Some(35)), color(Some(0)), "a tyre");
        assert_eq!(color(None), Color32::from_rgb(9, 8, 7), "what is no part of a vehicle keeps its colour");
        assert_eq!(scene(Some(255)).pieces, [(0, 255)]);
    }

    #[test]
    fn a_list_is_read_and_searched() {
        let key = model_key("made_up_car");
        let file = list_file(&["Boats", "Cars"], &[(7, 0, [-1.0, -4.0, -0.5], [1.0, 4.0, 1.5]), (key, 1, [-1.0, -2.0, 0.0], [1.0, 2.5, 1.5])]);
        let l = List::parse(&file).unwrap();
        assert_eq!(l.kinds, ["Boats", "Cars"]);
        assert_eq!(l.all[0], Listed { key: 7, kind: 0, size: [2.0, 8.0, 2.0] });
        assert_eq!((l.find("Made_Up_Car"), l.find("0x0000000000000007"), l.find("made_up"), l.find("")), (Some(1), Some(0), None, None));
        assert_eq!(l.find(&l.all[1].name()), Some(1));
        for cut in [0, 7, 11, 13, 25, file.len() - 1] {
            assert!(List::parse(&file[..cut]).is_err(), "{cut}");
        }
        assert!(List::parse(&list_file(&[], &[(7, 0, [0.0; 3], [1.0; 3])])).is_err(), "a kind that is not there");
        assert!(List::parse(&list_file(&["Cars"], &[(7, 0, [f32::NAN; 3], [1.0; 3])])).is_err());
    }

    #[test]
    fn nothing_is_read_unless_allowed() {
        let mut g = Garage { started: true, ..Default::default() };
        g.update(Some("made_up_car"), &egui::Context::default());
        assert!(!g.busy() && g.list.is_none() && g.error.is_none());
    }
}

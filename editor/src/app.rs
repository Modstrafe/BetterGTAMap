//! The editor window: premises list, top-down plan, properties, library,
//! checks and the vehicles screen.

use crate::capability::Status;
use crate::checks::{check_premises, check_vehicle, Issue, Picture, Severity, Target};
use crate::folder;
use crate::gamedetect::Region;
use crate::geom::{self, View};
use crate::library::{self, LibProp, Library, CATEGORIES};
use crate::live;
use crate::mapscan;
use crate::model::{self, Door, Premises, Prop, Vehicle, KINDS, POCKET_LIMIT};
use crate::overview;
use crate::preview::{self, PropReport, PropState};
use crate::scene3d;
use crate::settings::{self, user_library_file, Settings};
use crate::store::{import_picture, picture_state, Doc, Store};
use crate::templates::TEMPLATES;
use crate::theme::{apply_theme, ACCENT, AMBER, GREEN, RED, WEAK};
use crate::worldload::World;
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use vodka_view3d::{Click, DragPhase, View3d};

// ---------------------------------------------------------------------------
// Colours

const DOOR: Color32 = Color32::from_rgb(214, 140, 80);
const CANVAS_BG: Color32 = Color32::from_rgb(20, 22, 26);
const PROP_FILL: Color32 = Color32::from_rgba_premultiplied(40, 62, 84, 150);
const PROP_STROKE: Color32 = Color32::from_rgb(118, 160, 204);

const NOT_USED_YET: &str = "Stored in the file; the mod does not use it yet.";
const HEADING_NOTE: &str = "Degrees, counter-clockwise from north (0 = north, 90 = west).";
const GAME_NOT_RUNNING: &str = "Start the game with the mod: live.json must be fresh";

pub fn run(folder_arg: Option<PathBuf>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("MapMaster Studio").with_inner_size([1300.0, 740.0]).with_min_inner_size([960.0, 600.0]),
        // The 3D view needs a depth buffer.
        depth_buffer: 24,
        ..Default::default()
    };
    eframe::run_native(
        "VodkaEdit",
        options,
        Box::new(move |cc| {
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(EditorApp::new(folder_arg)))
        }),
    )
}

// ---------------------------------------------------------------------------
// State

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Premises,
    Vehicles,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sel {
    None,
    Prop(usize),
    Door(usize),
}

struct Drag {
    what: Sel,
    /// Pointer position minus the item's offset, in metres.
    grab: [f64; 2],
}

#[derive(Clone)]
enum Pending {
    Close,
    OpenFolder(PathBuf),
    Reload,
}

enum Dialog {
    DeletePremises(usize),
    DeleteVehicle(usize),
    Template,
    Folder {
        text: String,
    },
    AddModel {
        model: String,
        label: String,
        category: usize,
        w: f64,
        d: f64,
        tried: bool,
    },
    Import {
        text: String,
    },
    Unsaved(Pending),
    /// "Scan the whole map": asks first, because the game cannot be played meanwhile.
    ScanAll,
    /// What the mod can do in the game, and how sure that is.
    Capabilities {
        filter: String,
    },
}

struct PicCache {
    checked: Instant,
    modified: Option<SystemTime>,
    state: Option<Picture>,
    tex: Option<egui::TextureHandle>,
    tex_failed: bool,
}

struct LibDrag(String);

pub struct EditorApp {
    map_source: &'static str,
    creator: String,
    /// What the mod can do: the built-in table, with the last run's report
    /// of the mod in the open folder laid over it.
    caps: crate::capability::Table,
    /// Where `caps` comes from, for the Capabilities window.
    caps_note: Option<String>,
    /// What the last export said (kept until the next one).
    export: export::Export,
    /// The text of "Go to…" in the 3D view: a position in the world.
    goto_text: String,
    inspection: scene3d::Inspection,
    geom: scene3d::GeomInspect,
    settings: Settings,
    picture_of_window: Option<picture::Saved>,
    lib: Library,
    store: Option<Store>,
    tab: Tab,
    cur: Option<usize>,
    cur_vehicle: Option<usize>,
    sel: Sel,
    view: View,
    fit_pending: bool,
    /// Where the plan was in the last frame.
    canvas: Rect,
    drag: Option<Drag>,
    live: live::Status,
    live_polled: Option<Instant>,
    search: String,
    lib_search: String,
    lib_cat: Option<&'static str>,
    dialog: Option<Dialog>,
    status: Option<(String, bool, Instant)>,
    pictures: HashMap<PathBuf, PicCache>,
    close_ok: bool,
    focus_field: Option<&'static str>,
    entrances: entrances::Entrances,
    site: build::Site,
    title: String,
    welcome_text: String,
    /// The "Live preview" switch.
    preview_on: bool,
    /// Writes preview.json into the open folder; made on the first write.
    preview: Option<preview::Writer>,
    /// The "go" counter of preview.json ("Go there").
    preview_go: u64,
    /// The last readable preview-state.json.
    preview_state: Option<preview::State>,
    /// The last write error, so it is reported once.
    preview_error: Option<String>,
    /// The 3D view in the centre (the plan is the other choice).
    view3d: View3d,
    /// Frame the 3D view on the place after the next frame is shown.
    frame3d_pending: bool,
    /// The prop being moved in the 3D view; holds back undo steps until the drag ends.
    drag3d: Option<usize>,
    /// The selected prop whose properties were brought into view.
    shown_prop: Option<(usize, usize, bool)>,
    /// The egui id of the 3D view once it had the keyboard focus.
    view3d_focus: Option<egui::Id>,
    /// Map scan tiles around the 3D camera, in full detail.
    map: mapscan::TileStore,
    /// The coarse overview of every tile, for the rest of the map.
    overview: overview::OverviewStore,
    /// "Top view" is on: the camera as it was before.
    top_view: Option<vodka_view3d::Camera>,
    /// "Move place here" waits for a click on the ground.
    move_place: bool,
    /// The map's ground in the scene of the place shown last in 3D.
    ground: Option<vodka_view3d::Ground>,
    /// Writes scan.json into the open folder; made on the first scan.
    scan: Option<mapscan::ScanRequest>,
    /// The last readable scan-state.json.
    scan_state: Option<mapscan::ScanState>,
    /// A region of the world's own geometry (see [`load_world`]), drawn at its
    /// place in the world. The only meshes with walls and doors: the map scan
    /// has none.
    world: Option<World>,
    /// Its instances in the scene of the place they were last shown at.
    world_placed: Option<([f64; 3], Arc<Vec<vodka_view3d::MeshInstance>>)>,
    world_loader: crate::worldload::Loader,
    /// Load the surroundings of the open place without being asked.
    world_auto: bool,
    /// The game's own models of the props, loaded in the background.
    models: crate::propmodels::PropModels,
    /// What the project brought in itself.
    bring: bringin::Bring,
    worlds: worlds::Worlds,
    /// `world` is one of these, not the game's.
    world_is_own: bool,
    /// The one shown last is to come back, once there is a window.
    world_wanted: bool,
    /// Its doors were looked for since it changed last.
    worlds_doors: bool,
    showroom: garage::Showroom,
    /// Whole rooms of the game, for the library.
    rooms: crate::rooms::Rooms,
    /// What one sees of the world, while a room is chosen.
    sight: Option<crate::rooms::Sight>,
    /// The property is to be photographed with the next picture of the view.
    take_picture: Option<studio::Shoot>,
    studio: studio::Studio,
    paint: paint::Paint,
    /// What would be on the picture is to be framed in the view.
    frame_picture: bool,
    /// The last answer of it, and for which rooms, where and how turned, and
    /// how many of its openings.
    fit_of: Option<((Vec<(String, [f64; 3], f64)>, usize), crate::rooms::Fit)>,
    /// X-ray, wires, storeys: how the meshes are looked at.
    look: scene3d::Look,
    /// What the next click in the 3D view does.
    tool: Tool,
    /// The door inspected last in the 3D view.
    door: Option<DoorLook>,
    /// The doors found in the loaded world.
    around: crate::surroundings::Search,
    /// The interior of the loaded world whose rooms are drawn.
    interior: Option<usize>,
    packages: packages::Screen,
    group: group::Group,
    safety: group::Safety,
}

mod bringin;
mod build;
mod entrances;
mod export;
mod garage;
mod group;
mod leaf;
mod looks;
mod packages;
mod paint;
mod picture;
mod roombook;
pub mod snapshot;
mod studio;
mod uicheck;
mod worlds;
pub use uicheck::{fly_world, run as ui_check, run_world as ui_world};

/// What a click in the 3D view means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Select,
    /// Measure the door or wall that is clicked.
    Door,
    /// Put the probe of "Geometry inspection" above the surface clicked.
    Probe,
    /// Choose the surface that is clicked, to give it a colour.
    Paint,
    /// Say where a spot of an entrance is; of a new one without a number.
    Spot(Option<usize>, entrances::Spot),
}

/// What was chosen under "Doors and rooms".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GoIn {
    Nothing,
    Door(usize),
    Interior(usize),
}

/// A door measured with the "Inspect door" tool.
struct DoorLook {
    survey: vodka_view3d::doorway::Survey,
    record: crate::doors::Record,
    /// The place its coordinates are relative to.
    place: [f64; 3],
}

/// The scene file given by `VODKA_WORLD_SCENE`, for engineering and tests. With
/// it set the editor loads no other part of the world. Normally it is not set,
/// and the surroundings of the open place are loaded by themselves.
fn world_by_hand() -> Option<World> {
    let path = std::path::PathBuf::from(std::env::var_os(WORLD_SCENE_ENV)?);
    crate::worldload::read(&path, None).map_err(|e| eprintln!("world scene: {e}")).ok()
}

const WORLD_SCENE_ENV: &str = "VODKA_WORLD_SCENE";

impl EditorApp {
    fn new(folder_arg: Option<PathBuf>) -> Self {
        let settings = Settings::load();
        let (lib, lib_err) = Library::load(user_library_file().as_deref());
        let mut app = EditorApp {
            map_source: if mapscan::map_dir().is_some_and(|p| p.join(".synthetic").is_file()) {
                "Synthetic fixture"
            } else if std::env::var_os(mapscan::MAP_DIR_ENV).is_some() {
                "Custom map · unverified"
            } else {
                "Height scan · approximate"
            },
            creator: "Anonymous".into(),
            caps: crate::capability::Table::built_in(),
            caps_note: None,
            export: Default::default(),
            goto_text: String::new(),
            inspection: Default::default(),
            geom: Default::default(),
            // Connecting to a running game must be an explicit per-session action.
            preview_on: false,
            preview: None,
            preview_go: 0,
            preview_state: None,
            preview_error: None,
            view3d: View3d::new(),
            frame3d_pending: true,
            drag3d: None,
            group: Default::default(),
            safety: Default::default(),
            shown_prop: None,
            view3d_focus: None,
            map: {
                let mut m = mapscan::TileStore::new(mapscan::map_dir());
                m.radius = settings.detail_radius();
                m
            },
            overview: overview::OverviewStore::new(mapscan::map_dir()),
            top_view: None,
            move_place: false,
            ground: None,
            scan: None,
            scan_state: None,
            world: world_by_hand(),
            world_placed: None,
            world_loader: Default::default(),
            world_auto: settings.load_world && std::env::var_os(WORLD_SCENE_ENV).is_none(),
            models: crate::propmodels::PropModels::new(settings.load_world && std::env::var_os(WORLD_SCENE_ENV).is_none()),
            bring: Default::default(),
            worlds: Default::default(),
            world_is_own: false,
            world_wanted: false,
            worlds_doors: false,
            showroom: garage::Showroom::new(settings.load_world && std::env::var_os(WORLD_SCENE_ENV).is_none()),
            sight: None,
            take_picture: None,
            studio: studio::Studio::remembered(settings.studio.as_ref()),
            paint: paint::Paint::new(),
            frame_picture: false,
            fit_of: None,
            rooms: crate::rooms::Rooms::new(settings.load_world && std::env::var_os(WORLD_SCENE_ENV).is_none()),
            look: Default::default(),
            tool: Tool::Select,
            door: None,
            around: Default::default(),
            interior: None,
            packages: Default::default(),
            settings,
            lib,
            store: None,
            tab: Tab::Premises,
            cur: None,
            cur_vehicle: None,
            sel: Sel::None,
            view: View::default(),
            fit_pending: true,
            canvas: Rect::ZERO,
            drag: None,
            live: live::Status::Missing,
            live_polled: None,
            search: String::new(),
            lib_search: String::new(),
            lib_cat: None,
            dialog: None,
            status: None,
            pictures: HashMap::new(),
            close_ok: false,
            focus_field: None,
            entrances: Default::default(),
            site: Default::default(),
            picture_of_window: None,
            title: String::new(),
            welcome_text: String::new(),
        };
        #[cfg(debug_assertions)]
        if std::env::var_os("VODKAEDIT_QA_SCREENSHOT").is_some() && std::env::var_os("VODKAEDIT_QA_SLICE").is_some() {
            app.inspection.cut = true;
            app.inspection.axis = 0;
            app.inspection.offset = 0.0;
            app.inspection.labels = false;
        }
        let folder = folder_arg.or_else(|| app.settings.mod_folder.clone());
        if let Some(f) = folder {
            if f.is_dir() {
                app.open_folder(f, false);
            } else {
                app.welcome_text = f.display().to_string();
                app.say_error(format!("The folder {} does not exist", f.display()));
            }
        }
        if let Some(e) = lib_err {
            app.say_error(e);
        }
        app
    }

    fn say(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), false, Instant::now()));
    }

    fn say_error(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), true, Instant::now()));
    }

    fn open_folder(&mut self, picked: PathBuf, remember: bool) {
        // The game's folder picked instead of the mod's: open the mod inside.
        let resolved = folder::resolve(&picked);
        let folder = resolved.folder;
        // A saved setting that pointed at the game's folder is corrected.
        let remember = remember || (resolved.moved && self.settings.mod_folder.as_deref() == Some(picked.as_path()));
        // Another folder: the game stops showing the old place. A reload of
        // the same folder keeps the preview going.
        if self.preview.as_ref().is_some_and(|w| w.folder() != folder.as_path()) {
            self.preview_finish();
            self.preview = None;
            self.preview_state = None;
        }
        // The same for a map scan asked of the old folder's game.
        if self.scan.as_ref().is_some_and(|r| r.folder() != folder.as_path()) {
            self.scan_stop();
            self.scan = None;
            self.scan_state = None;
        }
        let (caps, caps_note) = crate::capabilities_for(Some(&folder));
        self.caps = caps;
        self.caps_note = caps_note;
        let store = Store::load(&folder);
        let n = store.premises.len();
        let v = store.vehicles.len();
        let broken = store.broken.len();
        self.store = Some(store);
        self.showroom.tunings = Default::default();
        self.bring = bringin::Bring::default();
        self.bring.shelf = crate::ownmodels::Shelf::load(&folder);
        self.own_models_changed();
        self.own_worlds_opened(&folder);
        self.group = Default::default();
        self.safety_open(&folder);
        self.cur = if n > 0 { Some(0) } else { None };
        self.cur_vehicle = if v > 0 { Some(0) } else { None };
        self.sel = Sel::None;
        self.drag = None;
        self.drag3d = None;
        self.request_fit();
        self.pictures.clear();
        self.live_polled = None;
        self.welcome_text = folder.display().to_string();
        if remember {
            self.settings.mod_folder = Some(folder.clone());
            if let Err(e) = self.settings.save() {
                self.say_error(format!("Could not save the settings: {e}"));
                return;
            }
        }
        let mut msg = if resolved.moved {
            format!("Opened the mod folder {} (found in {}): {n} premises, {v} vehicles", folder.display(), picked.display())
        } else {
            format!("Opened {}: {n} premises, {v} vehicles", folder.display())
        };
        if broken > 0 {
            msg.push_str(&format!(", {broken} file(s) could not be read"));
            self.say_error(msg);
        } else {
            self.say(msg);
        }
    }

    /// Runs `action` now, or first asks about unsaved changes.
    fn guarded(&mut self, action: Pending) {
        let dirty = self.store.as_ref().map(|s| s.dirty_count()).unwrap_or(0);
        if dirty > 0 {
            self.dialog = Some(Dialog::Unsaved(action));
        } else {
            self.do_pending(action, None);
        }
    }

    fn do_pending(&mut self, action: Pending, ctx: Option<&egui::Context>) {
        // Everything is saved by now, or was thrown away on purpose.
        self.safety_forget();
        match action {
            Pending::Close => {
                self.close_ok = true;
                if let Some(ctx) = ctx {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Pending::OpenFolder(f) => self.open_folder(f, true),
            Pending::Reload => {
                if let Some(f) = self.store.as_ref().map(|s| s.folder.clone()) {
                    let keep_cur = self.cur;
                    self.open_folder(f, false);
                    if let (Some(c), Some(s)) = (keep_cur, &self.store) {
                        if c < s.premises.len() {
                            self.cur = Some(c);
                        }
                    }
                }
            }
        }
    }

    fn cur_doc(&mut self) -> Option<&mut Doc<Premises>> {
        let i = self.cur?;
        self.store.as_mut()?.premises.get_mut(i)
    }

    fn picture(&mut self, dir: &Path, name: &str) -> Option<Picture> {
        if name.trim().is_empty() {
            return None;
        }
        let path = dir.join(name);
        let now = Instant::now();
        if let Some(c) = self.pictures.get_mut(&path) {
            if now.duration_since(c.checked) < Duration::from_secs(2) {
                return c.state;
            }
            let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            c.checked = now;
            if modified == c.modified {
                return c.state;
            }
        }
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let state = picture_state(dir, name);
        self.pictures.insert(path, PicCache { checked: now, modified, state, tex: None, tex_failed: false });
        state
    }

    fn picture_texture(&mut self, ctx: &egui::Context, dir: &Path, name: &str) -> Option<egui::TextureHandle> {
        self.picture(dir, name)?;
        let path = dir.join(name);
        let c = self.pictures.get_mut(&path)?;
        if c.tex.is_none() && !c.tex_failed {
            match image::open(&path) {
                Ok(img) => {
                    let small = img.thumbnail(256, 256).to_rgba8();
                    let size = [small.width() as usize, small.height() as usize];
                    let ci = egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw());
                    c.tex = Some(ctx.load_texture(path.display().to_string(), ci, egui::TextureOptions::LINEAR));
                }
                Err(_) => c.tex_failed = true,
            }
        }
        c.tex.clone()
    }

    fn premises_issues(&mut self, i: usize) -> Vec<Issue> {
        let Some(store) = self.store.as_ref() else { return Vec::new() };
        let dir = store.premises_dir();
        let pic_name = store.premises[i].data.picture.clone();
        let pic = self.picture(&dir, &pic_name);
        let store = self.store.as_ref().unwrap();
        let place = &store.premises[i].data;
        let mut issues = check_premises(place, &store.other_premises_ids(i), &self.lib, pic);
        for issue in &mut issues {
            let Target::Prop(k) = issue.target else { continue };
            if issue.text.ends_with("is not in the library") && place.props.get(k).is_some_and(|p| self.bring.shelf.find(&p.model).is_some()) {
                issue.text = issue.text.replace("is not in the library", "is your own: the game does not have it");
            }
        }
        issues
    }

    fn vehicle_issues(&mut self, i: usize) -> Vec<Issue> {
        let Some(store) = self.store.as_ref() else { return Vec::new() };
        let dir = store.vehicles_dir();
        let pic_name = store.vehicles[i].data.picture.clone();
        let pic = self.picture(&dir, &pic_name);
        let store = self.store.as_ref().unwrap();
        check_vehicle(&store.vehicles[i].data, &store.other_vehicle_ids(i), pic)
    }

    fn poll_live(&mut self) {
        let due = self.live_polled.map(|t| t.elapsed() >= Duration::from_millis(500)).unwrap_or(true);
        if !due {
            return;
        }
        self.live_polled = Some(Instant::now());
        self.live = match &self.store {
            Some(s) => live::read(&s.folder, SystemTime::now()),
            None => live::Status::Missing,
        };
        match (&self.store, self.preview_on) {
            (Some(s), true) => {
                // Half-written or broken: keep what we had, try again later.
                if let Ok(st) = preview::read_state(&s.folder) {
                    self.preview_state = st;
                }
            }
            _ => self.preview_state = None,
        }
        // The map scan's answer; new tiles are looked for when it says more
        // are done.
        if let Some(r) = self.scan.as_ref().filter(|r| r.seq() > 0) {
            if let Ok(st) = mapscan::read_state(r.folder()) {
                let done = |s: &Option<mapscan::ScanState>| s.as_ref().map(|s| (s.seq, s.tiles_done));
                if done(&st) != done(&self.scan_state) {
                    self.map.refresh();
                    self.overview.refresh();
                }
                self.scan_state = st;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Map scan

    fn scan_start(&mut self, center: [f64; 2]) {
        let Some(folder) = self.store.as_ref().map(|s| s.folder.clone()) else { return };
        let Some(cache) = self.map.dir().map(Path::to_path_buf) else {
            self.say_error("Map scan: there is no folder for map tiles on this PC");
            return;
        };
        let _ = std::fs::create_dir_all(&cache);
        let r = self.scan.get_or_insert_with(|| mapscan::ScanRequest::new(&folder));
        match r.start(&cache, center) {
            Ok(()) => {
                self.scan_state = None;
                self.live_polled = None;
                self.say("Asked the game to scan the area around the place. New map tiles show up as they come.");
            }
            Err(e) => self.say_error(format!("Map scan: {e}")),
        }
    }

    /// "Scan the whole map" (after the confirmation): starts where the
    /// player stands, else at the selected place.
    fn scan_start_all(&mut self) {
        let Some(folder) = self.store.as_ref().map(|s| s.folder.clone()) else { return };
        let Some(cache) = self.map.dir().map(Path::to_path_buf) else {
            self.say_error("Map scan: there is no folder for map tiles on this PC");
            return;
        };
        let center = match (self.live.player(), self.cur.and_then(|i| self.store.as_ref()?.premises.get(i))) {
            (Some(pl), _) => [pl.position[0], pl.position[1]],
            (None, Some(d)) => [d.data.position[0], d.data.position[1]],
            (None, None) => [0.0, 0.0],
        };
        let _ = std::fs::create_dir_all(&cache);
        let r = self.scan.get_or_insert_with(|| mapscan::ScanRequest::new(&folder));
        match r.start_all(&cache, center) {
            Ok(()) => {
                self.scan_state = None;
                self.live_polled = None;
                self.say("Asked the game to scan the whole map. The game cannot be played until it is done or stopped.");
            }
            Err(e) => self.say_error(format!("Map scan: {e}")),
        }
    }

    /// Tells the game to stop scanning, if it was asked to scan.
    fn scan_stop(&mut self) {
        if let Some(Err(e)) = self.scan.as_mut().map(|r| r.stop()) {
            self.say_error(format!("Map scan: {e}"));
        }
    }

    fn scan_status(&self) -> mapscan::ScanStatus {
        let (seq, active) = self.scan.as_ref().map(|r| (r.seq(), r.active())).unwrap_or((0, false));
        mapscan::combine(&self.live, self.scan_state.as_ref(), seq, active)
    }

    // -----------------------------------------------------------------------
    // Live preview

    /// Writes preview.json if the selected place changed (or one last
    /// inactive file when the switch is off or no place is selected).
    fn preview_tick(&mut self, ctx: &egui::Context) {
        let Some(store) = self.store.as_ref() else { return };
        let place = if self.preview_on { self.cur.and_then(|i| store.premises.get(i)).map(|d| &d.data) } else { None };
        let now = Instant::now();
        if place.is_some() && self.preview.is_none() {
            self.preview = Some(preview::Writer::new(&store.folder));
        }
        let Some(w) = self.preview.as_mut() else { return };
        let res = w.update(place, self.preview_go, now);
        match res {
            Ok(preview::Outcome::Later(d)) => ctx.request_repaint_after(d),
            Ok(_) => self.preview_error = None,
            Err(e) => {
                if self.preview_error.as_ref() != Some(&e) {
                    self.say_error(format!("Live preview: {e}"));
                    self.preview_error = Some(e);
                }
            }
        }
    }

    /// One last inactive preview.json, if the game was shown something.
    fn preview_finish(&mut self) {
        let go = self.preview_go;
        if let Some(Err(e)) = self.preview.as_mut().map(|w| w.finish(go)) {
            self.say_error(format!("Live preview: {e}"));
        }
    }

    fn set_preview(&mut self, on: bool) {
        self.preview_on = on;
        self.preview_state = None;
        self.live_polled = None;
        if on {
            self.say("Live preview requested. Game autosaves may persist player changes.");
        } else {
            self.say("Live preview off");
        }
    }

    fn preview_status(&self) -> preview::Status {
        let (seq, n) = self.preview.as_ref().map(|w| (w.seq(), w.sent_props())).unwrap_or((0, 0));
        preview::combine(&self.live, self.preview_state.as_ref(), seq, n)
    }

    /// Whether the game's report answers the last (active) file written.
    fn preview_is_current(&self) -> bool {
        self.preview_on && self.cur.is_some() && self.preview.as_ref().is_some_and(|w| w.active()) && self.preview_status().is_current()
    }

    /// What the game reports for each prop of the selected place, by key.
    /// Empty unless the report belongs to the last file written.
    fn preview_marks(&self) -> HashMap<u64, PropReport> {
        let mut out = HashMap::new();
        if !self.preview_is_current() {
            return out;
        }
        let (Some(st), Some(d)) = (self.preview_state.as_ref(), self.cur.and_then(|i| self.store.as_ref()?.premises.get(i))) else {
            return out;
        };
        for pr in &d.data.props {
            if let Some(r) = st.prop(&pr.key.to_string()) {
                out.insert(pr.key, r.clone());
            }
        }
        out
    }

    // -----------------------------------------------------------------------
    // Document actions

    fn save_current(&mut self) {
        let Some(store) = self.store.as_mut() else { return };
        let res = match self.tab {
            Tab::Premises => self.cur.map(|i| store.save_premises(i)),
            Tab::Vehicles => self.cur_vehicle.map(|i| store.save_vehicle(i)),
        };
        match res {
            Some(Ok(p)) => self.say(format!("Saved {}", p.display())),
            Some(Err(e)) => self.say_error(format!("Not saved: {e}")),
            None => {}
        }
    }

    fn save_all(&mut self) -> bool {
        let Some(store) = self.store.as_mut() else { return true };
        let n = store.dirty_count();
        let errors = store.save_all();
        if errors.is_empty() {
            self.say(format!("Saved {n} file(s)"));
            true
        } else {
            self.say_error(format!("Not everything was saved: {}", errors.join("; ")));
            false
        }
    }

    fn undo(&mut self) {
        let done = match self.tab {
            Tab::Premises => self.cur_doc().map(|d| d.undo()).unwrap_or(false),
            Tab::Vehicles => self.cur_vehicle_doc().map(|d| d.undo()).unwrap_or(false),
        };
        if done {
            self.fix_selection();
        }
    }

    fn redo(&mut self) {
        let done = match self.tab {
            Tab::Premises => self.cur_doc().map(|d| d.redo()).unwrap_or(false),
            Tab::Vehicles => self.cur_vehicle_doc().map(|d| d.redo()).unwrap_or(false),
        };
        if done {
            self.fix_selection();
        }
    }

    fn cur_vehicle_doc(&mut self) -> Option<&mut Doc<Vehicle>> {
        let i = self.cur_vehicle?;
        self.store.as_mut()?.vehicles.get_mut(i)
    }

    fn fix_selection(&mut self) {
        let (np, nd) = self.cur_doc().map(|d| (d.data.props.len(), d.data.doors.len())).unwrap_or((0, 0));
        self.sel = match self.sel {
            Sel::Prop(i) if i < np => Sel::Prop(i),
            Sel::Door(i) if i < nd => Sel::Door(i),
            _ => Sel::None,
        };
        self.drag = None;
    }

    fn select_premises(&mut self, i: usize) {
        if self.cur != Some(i) {
            if let Some(d) = self.cur_doc() {
                d.commit();
            }
            self.cur = Some(i);
            self.sel = Sel::None;
            self.drag = None;
            self.drag3d = None;
            self.request_fit();
        }
    }

    /// Fits the plan and frames the 3D view on the place.
    fn request_fit(&mut self) {
        self.fit_pending = true;
        self.frame3d_pending = true;
    }

    fn add_premises(&mut self, mut p: Premises) {
        let Some(store) = self.store.as_mut() else { return };
        let ids: Vec<String> = store.premises.iter().map(|d| d.data.id.clone()).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        p.id = model::unique_id(&p.id, &refs);
        store.premises.push(Doc::new_unsaved(p));
        let i = store.premises.len() - 1;
        self.cur = Some(i);
        self.sel = Sel::None;
        self.request_fit();
        self.tab = Tab::Premises;
    }

    fn new_premises(&mut self, template: usize) {
        let mut p = (TEMPLATES[template].build)(&self.lib);
        if p.position == [0.0; 3] {
            if let Some(pl) = self.live.player() {
                p.position = round3(pl.position);
            }
        }
        let name = p.name.clone();
        self.add_premises(p);
        self.say(format!("New premises '{name}' (not saved yet)"));
    }

    fn duplicate_premises(&mut self) {
        let Some(d) = self.cur_doc() else { return };
        let mut p = d.data.clone();
        p.props = p.props.iter().map(Prop::duplicate).collect();
        p.id = format!("{}_copy", p.id);
        p.name = format!("{} (copy)", p.name);
        self.add_premises(p);
        self.say("Duplicated (not saved yet)");
    }

    fn new_vehicle(&mut self) {
        let Some(store) = self.store.as_mut() else { return };
        let ids: Vec<String> = store.vehicles.iter().map(|d| d.data.id.clone()).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let v = Vehicle { id: model::unique_id("car.new_car", &refs), name: "New car".into(), ..Default::default() };
        store.vehicles.push(Doc::new_unsaved(v));
        self.cur_vehicle = Some(store.vehicles.len() - 1);
    }

    fn duplicate_vehicle(&mut self) {
        let Some(i) = self.cur_vehicle else { return };
        let Some(store) = self.store.as_mut() else { return };
        let mut v = store.vehicles[i].data.clone();
        let ids: Vec<String> = store.vehicles.iter().map(|d| d.data.id.clone()).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        v.id = model::unique_id(&format!("{}_copy", v.id), &refs);
        v.name = format!("{} (copy)", v.name);
        store.vehicles.push(Doc::new_unsaved(v));
        self.cur_vehicle = Some(store.vehicles.len() - 1);
    }

    /// Adds a library prop at `at` (metres from the position), on the ground.
    fn add_prop(&mut self, model: &str, at: [f64; 2]) {
        self.add_prop_at(model, [at[0], at[1], -1.0]);
    }

    /// Adds a library prop at the offset `o` (`o[2]` as in the files: -1.0
    /// is the ground at the place).
    /// Adds a library prop standing on the point `at` of the scene.
    fn add_prop_standing(&mut self, model: &str, at: [f32; 3]) {
        let own = self.anchor(model);
        self.add_prop_at(model, scene3d::drop_offset([0, 1, 2].map(|k| at[k] - own[k])));
    }

    fn add_prop_at(&mut self, model: &str, o: [f64; 3]) {
        let at = [o[0], o[1]];
        let own = self.bring.shelf.find(model).map(|o| o.label().to_owned());
        let label = self.lib.find(model).map(|l| l.label.clone()).or(own).or_else(|| self.rooms.find(model).map(|r| r.label())).unwrap_or_default();
        let Some(d) = self.cur_doc() else { return };
        let mut x = geom::snap(at[0], 0.1);
        let y = geom::snap(at[1], 0.1);
        // Do not drop it exactly onto another prop.
        for _ in 0..20 {
            if d.data.props.iter().any(|p| geom::dist2([p.offset[0], p.offset[1]], [x, y]) < 0.3 && (p.offset[2] - o[2]).abs() < 0.1) {
                x = geom::snap(x + 0.5, 0.1);
            } else {
                break;
            }
        }
        d.data.props.push(Prop::new(model, &label, [x, y, o[2]]));
        let i = d.data.props.len() - 1;
        self.sel = Sel::Prop(i);
    }

    fn delete_selected(&mut self) {
        let sel = self.sel;
        let Some(d) = self.cur_doc() else { return };
        match sel {
            Sel::Prop(_) => return self.delete_chosen(),
            Sel::Door(i) if i < d.data.doors.len() => {
                d.data.doors.remove(i);
            }
            _ => return,
        }
        self.sel = Sel::None;
    }

    fn duplicate_selected(&mut self) {
        let sel = self.sel;
        let Some(d) = self.cur_doc() else { return };
        match sel {
            Sel::Prop(_) => self.duplicate_chosen(),
            Sel::Door(i) if i < d.data.doors.len() => {
                let mut p = d.data.doors[i].clone();
                p.offset[0] = geom::snap(p.offset[0] + 0.5, 0.1);
                d.data.doors.push(p);
                self.sel = Sel::Door(d.data.doors.len() - 1);
            }
            _ => {}
        }
    }

    fn nudge_selected(&mut self, dx: f64, dy: f64) {
        let sel = self.sel;
        if matches!(sel, Sel::Prop(_)) {
            return self.shift_chosen([dx, dy, 0.0]);
        }
        if let Some(d) = self.cur_doc() {
            if let Some(o) = offset_of(&mut d.data, sel) {
                o[0] = geom::snap(o[0] + dx, 0.01);
                o[1] = geom::snap(o[1] + dy, 0.01);
            }
        }
    }

    fn rotate_selected(&mut self, deg: f64) {
        self.turn_chosen(deg);
    }

    fn fit_view(&mut self, size: Vec2) {
        let Some(d) = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)) else { return };
        let mut min = [0.0f64, 0.0];
        let mut max = [0.0f64, 0.0];
        let pts = d.data.props.iter().map(|p| p.offset).chain(d.data.doors.iter().map(|p| p.offset));
        for o in pts {
            min = [min[0].min(o[0] - 1.0), min[1].min(o[1] - 1.0)];
            max = [max[0].max(o[0] + 1.0), max[1].max(o[1] + 1.0)];
        }
        self.view.fit(min, max, [size.x as f64, size.y as f64]);
    }

    fn import_names_from_text(&mut self, text: &str) {
        let (added, skipped) = self.lib.import_text(text);
        if added > 0 {
            if let Err(e) = self.save_user_library() {
                self.say_error(e);
                return;
            }
        }
        self.say(format!("Imported {added} model(s) as 'not tried in the game'; {skipped} line(s) skipped (known models or not a model name)"));
    }

    fn save_user_library(&self) -> Result<(), String> {
        let path = user_library_file().ok_or("no settings folder on this system")?;
        self.lib.save_user(&path).map_err(|e| format!("Could not save your library: {e}"))
    }

    // -----------------------------------------------------------------------
    // Keyboard

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let save = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        if save {
            self.save_current();
        }
        if ctx.text_edit_focused() {
            return;
        }
        let redo = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y));
        let undo = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
        if self.tab != Tab::Premises || self.cur.is_none() {
            return;
        }
        let dup = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::D));
        if dup {
            self.duplicate_selected();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            self.choose_all();
        }
        // The clipboard comes as events of its own, not as keys.
        let clipboard: Vec<egui::Event> =
            ctx.input(|i| i.events.iter().filter(|e| matches!(e, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))).cloned().collect());
        for e in clipboard {
            match e {
                egui::Event::Paste(text) => self.paste(&text, ctx),
                cut => {
                    self.copy(ctx);
                    if cut == egui::Event::Cut {
                        self.delete_selected();
                    }
                }
            }
        }
        let (shift, cmd, alt) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command, i.modifiers.alt));
        if cmd || alt {
            return;
        }
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_selected();
        }
        if pressed(Key::End) {
            self.put_down();
        }
        if pressed(Key::R) {
            self.rotate_selected(if shift { -15.0 } else { 15.0 });
        }
        if pressed(Key::Escape) {
            self.sel = Sel::None;
        }
        if pressed(Key::F) {
            // The selection when there is one, else the whole place.
            match self.sel {
                Sel::Prop(i) if !self.settings.plan_view => self.go_to(Target::Prop(i)),
                _ => self.request_fit(),
            }
        }
        let step = if shift { 1.0 } else { 0.1 };
        if pressed(Key::ArrowLeft) {
            self.nudge_selected(-step, 0.0);
        }
        if pressed(Key::ArrowRight) {
            self.nudge_selected(step, 0.0);
        }
        if pressed(Key::ArrowUp) {
            self.nudge_selected(0.0, step);
        }
        if pressed(Key::ArrowDown) {
            self.nudge_selected(0.0, -step);
        }
    }
}

fn round3(v: [f64; 3]) -> [f64; 3] {
    v.map(|x| (x * 100.0).round() / 100.0)
}

fn offset_of(p: &mut Premises, sel: Sel) -> Option<&mut [f64; 3]> {
    match sel {
        Sel::Prop(i) => p.props.get_mut(i).map(|x| &mut x.offset),
        Sel::Door(i) => p.doors.get_mut(i).map(|x| &mut x.offset),
        Sel::None => None,
    }
}

// ---------------------------------------------------------------------------
// Frame

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame_ui(ui);
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if self.safety.found.is_none() && self.store.as_ref().is_some_and(|s| s.dirty_count() == 0) {
            self.safety_forget();
        }
        self.preview_finish();
        self.scan_stop();
        if let Some(gl) = gl {
            self.view3d.destroy(gl);
            self.showroom.view.destroy(gl);
        }
    }
}

impl EditorApp {
    /// One frame of the whole editor. Needs no window: `uicheck` runs the same
    /// code off screen.
    fn frame_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // Not in the middle of a drag: a size that changes would move the prop.
        if self.drag3d.is_none() {
            let open = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c));
            let dragged = egui::DragAndDrop::payload::<LibDrag>(&ctx);
            // A name being typed is not asked for letter by letter.
            let typed = if ctx.text_edit_focused() { self.sel } else { Sel::None };
            let props = open.into_iter().flat_map(|d| d.data.props.iter().enumerate()).filter(|(i, _)| typed != Sel::Prop(*i)).map(|(_, p)| p.model.as_str());
            // Wheels and parts of the vehicle on the vehicles screen.
            let vehicle = self.cur_vehicle.filter(|_| self.tab == Tab::Vehicles && !ctx.text_edit_focused());
            let worn = vehicle.and_then(|i| self.store.as_ref()?.vehicles.get(i)).into_iter().flat_map(|d| crate::dress::models_of(&d.data.look));
            self.models.update(props.chain(dragged.as_ref().map(|d| d.0.as_str())).chain(worn), &ctx);
            // Which of a place's models are rooms is asked once there is one
            // known by number only.
            if self.lib_cat == Some(roombook::ROOMS) || open.is_some_and(|d| d.data.props.iter().any(|p| p.model.starts_with("0x"))) {
                self.rooms.update(&ctx);
            }
        }
        #[cfg(debug_assertions)]
        if let Some(path) = std::env::var_os("VODKAEDIT_QA_SCREENSHOT") {
            if ctx.cumulative_frame_nr() < 12 {
                ctx.request_repaint();
            } else if ctx.cumulative_frame_nr() == 12 {
                let window = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let pixels: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
                    let result = std::fs::File::create_new(path).and_then(|file| {
                        image::write_buffer_with_format(
                            &mut std::io::BufWriter::new(file),
                            &pixels,
                            img.width() as u32,
                            img.height() as u32,
                            image::ColorType::Rgba8,
                            image::ImageFormat::Png,
                        )
                        .map_err(std::io::Error::other)
                    });
                    if let Err(e) = result {
                        eprintln!("Screenshot failed: {e}");
                    }
                    window.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        }
        self.poll_live();
        if self.store.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        // Closing with unsaved changes asks first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_ok {
            let dirty = self.store.as_ref().map(|s| s.dirty_count()).unwrap_or(0);
            if dirty > 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Unsaved(Pending::Close));
            }
        }

        if !self.packages.open {
            self.shortcuts(&ctx);
        }
        self.update_title(&ctx);
        self.window_picture(&ctx);

        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));

        if self.packages.open {
            egui::CentralPanel::default().show(ui, |ui| self.packages_screen(ui));
        } else if self.store.is_none() {
            egui::CentralPanel::default().show(ui, |ui| self.welcome(ui));
        } else {
            egui::Panel::left("list").resizable(true).default_size(250.0).size_range(200.0..=420.0).show(ui, |ui| {
                if self.tab == Tab::Premises && !self.cur_props().is_empty() {
                    egui::Panel::bottom("contents").resizable(true).default_size(280.0).size_range(110.0..=600.0).show(ui, |ui| self.contents_panel(ui));
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.left_panel(ui));
            });
            match self.tab {
                Tab::Premises if self.cur.is_some() => {
                    egui::Panel::right("props").resizable(true).default_size(340.0).size_range(290.0..=520.0).show(ui, |ui| self.right_panel(ui));
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                        egui::Panel::bottom("checks").resizable(true).default_size(120.0).size_range(60.0..=320.0).show(ui, |ui| self.checks_panel(ui));
                        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.centre(ui));
                    });
                }
                Tab::Premises => {
                    egui::CentralPanel::default().show(ui, |ui| self.empty_premises(ui));
                }
                Tab::Vehicles => self.vehicles_screen(ui),
            }
        }

        self.dialogs(&ctx);
        self.site_window(&ctx);
        self.bring_window(&ctx);
        self.studio_window(&ctx);
        self.export_window(&ctx);
        self.paint_window(&ctx);
        self.safety_question(&ctx);
        self.safety_tick(Instant::now());

        // Undo steps are recorded once an edit has settled.
        if !ctx.egui_is_using_pointer() && !ctx.text_edit_focused() && self.drag.is_none() && self.drag3d.is_none() {
            if let Some(d) = self.cur_doc() {
                d.commit();
            }
            if let Some(d) = self.cur_vehicle_doc() {
                d.commit();
            }
        }

        // The game follows every change of the selected place.
        self.preview_tick(&ctx);
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let dirty = self.store.as_ref().map(|s| s.dirty_count()).unwrap_or(0);
        let mut t = String::from("MapMaster Studio");
        if let Some(s) = &self.store {
            t.push_str(" - ");
            t.push_str(&s.folder.display().to_string());
        }
        if dirty > 0 {
            t.push_str(&format!("  ({dirty} unsaved)"));
        }
        if t != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.title = t;
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("MapMaster Studio").strong().size(16.0).color(ACCENT));
            ui.separator();
            let folder = self.store.as_ref().map(|s| s.folder.display().to_string()).unwrap_or_else(|| "No mod folder".into());
            let width = (ui.available_width() - 880.0).clamp(72.0, 340.0);
            ui.add_sized([width, 20.0], egui::Label::new(egui::RichText::new(&folder).color(WEAK)).truncate()).on_hover_text(&folder);
            if ui.button("Folder...").on_hover_text("Open another mod folder").clicked() {
                let text = self.store.as_ref().map(|s| s.folder.display().to_string()).unwrap_or_default();
                self.dialog = Some(Dialog::Folder { text });
            }
            if self.store.is_some() && ui.button("Reload").on_hover_text("Read the files again from the disk").clicked() {
                self.guarded(Pending::Reload);
            }
            if ui.button("Capabilities").on_hover_text("What the mod can do in the game, and how sure that is").clicked() {
                self.dialog = Some(Dialog::Capabilities { filter: String::new() });
            }
            if ui.selectable_label(self.packages.open, "Packages").on_hover_text("What is installed for the mod: install, update, switch off, remove").clicked()
            {
                self.toggle_packages(ui.ctx());
            }
            if self.store.is_none() || self.packages.open {
                return;
            }
            ui.separator();
            let (can_undo, can_redo, dirty) = match self.tab {
                Tab::Premises => self
                    .cur
                    .and_then(|i| self.store.as_ref()?.premises.get(i))
                    .map(|d| (d.can_undo(), d.can_redo(), d.is_dirty()))
                    .unwrap_or((false, false, false)),
                Tab::Vehicles => self
                    .cur_vehicle
                    .and_then(|i| self.store.as_ref()?.vehicles.get(i))
                    .map(|d| (d.can_undo(), d.can_redo(), d.is_dirty()))
                    .unwrap_or((false, false, false)),
            };
            if ui.add_enabled(dirty, egui::Button::new("Save")).on_hover_text("Save this file (Ctrl+S)").clicked() {
                self.save_current();
            }
            let any_dirty = self.store.as_ref().map(|s| s.dirty_count()).unwrap_or(0) > 0;
            if ui.add_enabled(any_dirty, egui::Button::new("Save all")).clicked() {
                self.save_all();
            }
            if ui.add_enabled(can_undo, egui::Button::new("Undo")).on_hover_text("Ctrl+Z").clicked() {
                self.undo();
            }
            if ui.add_enabled(can_redo, egui::Button::new("Redo")).on_hover_text("Ctrl+Y").clicked() {
                self.redo();
            }
            ui.separator();
            self.preview_controls(ui);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let (color, text, tip) = match &self.live {
                    live::Status::Fresh(l) if l.in_world => (
                        GREEN,
                        format!("Game: player at {:.1}, {:.1}, {:.1}", l.position[0], l.position[1], l.position[2]),
                        "live.json is fresh: the player is shown in the view",
                    ),
                    live::Status::Fresh(_) => (AMBER, "Game: running, not in the world".to_string(), "Loading or in a menu"),
                    live::Status::Unreadable => (AMBER, "Game: live.json unreadable".to_string(), "The file is fresh but could not be read"),
                    live::Status::Stale => (WEAK, "Game: not running".to_string(), "live.json is older than 5 s"),
                    live::Status::Missing => (WEAK, "Game: not running".to_string(), "No live.json in the mod folder"),
                };
                ui.label(egui::RichText::new(text).color(color)).on_hover_text(tip);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.5, color);
            });
        });
        ui.add_space(2.0);
    }

    /// The "Live preview" switch, its status chip and "Go there".
    fn preview_controls(&mut self, ui: &mut Ui) {
        const ABOUT: &str = "Shows the selected place in the running game as you edit it, saved or not. \
            Use a disposable profile. Game autosaves may persist player changes.";
        let usable = self.cur.is_some() || self.preview_on;
        let mut on = self.preview_on;
        ui.add_enabled_ui(usable, |ui| {
            let r = toggle(ui, &mut on, "Live preview");
            if usable {
                r.on_hover_text(ABOUT);
            } else {
                r.on_disabled_hover_text("Select a place first");
            }
            ui.label("Live preview").on_hover_text(ABOUT);
        });
        if on != self.preview_on {
            self.set_preview(on);
        }
        if !self.preview_on {
            return;
        }
        let status = self.preview_status();
        let (text, color, tip) = if self.cur.is_none() {
            ("No place selected".to_string(), WEAK, "Pick a place on the left to show it in the game.".to_string())
        } else {
            let tip = match &status {
                preview::Status::GameNotRunning => "live.json is missing or older than 5 s. Start the game with the mod.".to_string(),
                preview::Status::Waiting => "The game has not answered the last change yet. If this stays, check that \
                    \"live_preview\" is not false in shop.json."
                    .to_string(),
                preview::Status::NotInWorld => "The game has the place and shows it once the player is in the world.".to_string(),
                preview::Status::Showing { failed, .. } if *failed > 0 => {
                    "Some props failed: they are marked red in the view. Hover one to see why.".to_string()
                }
                preview::Status::Showing { .. } => "What the game shows now.".to_string(),
            };
            let color = match &status {
                preview::Status::GameNotRunning => WEAK,
                preview::Status::Waiting => WEAK,
                preview::Status::NotInWorld => AMBER,
                preview::Status::Showing { failed, .. } if *failed > 0 => RED,
                preview::Status::Showing { loading, .. } if *loading > 0 => AMBER,
                preview::Status::Showing { .. } => GREEN,
            };
            (status.text(), color, tip)
        };
        egui::Frame::new()
            .fill(color.gamma_multiply(0.16))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(text).color(color).small());
            })
            .response
            .on_hover_text(tip);
        let game_up = matches!(self.live, live::Status::Fresh(_) | live::Status::Unreadable);
        let b = ui.add_enabled(game_up && self.cur.is_some(), egui::Button::new("Go there"));
        let b = if game_up {
            b.on_hover_text("Move the player in the game to this place's position")
        } else {
            b.on_disabled_hover_text("Start the game with the mod: live.json must be fresh")
        };
        if b.clicked() {
            self.preview_go += 1;
            self.say("Moving the player to the place");
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some((text, error, at)) = &self.status {
                if at.elapsed() < Duration::from_secs(12) || *error {
                    let c = if *error { RED } else { WEAK };
                    ui.label(egui::RichText::new(text).color(c).small());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let dirty = self.store.as_ref().map(|s| s.dirty_count()).unwrap_or(0);
                if dirty > 0 {
                    ui.label(egui::RichText::new(format!("{dirty} unsaved")).color(AMBER).small());
                } else if self.store.is_some() {
                    ui.label(egui::RichText::new("All saved").color(WEAK).small());
                }
                // The mod's one-line note about the preview.
                if self.preview_on && self.preview_status().is_current() {
                    if let Some(note) = self.preview_state.as_ref().map(|s| s.note.trim()).filter(|n| !n.is_empty()) {
                        ui.separator();
                        ui.label(egui::RichText::new(format!("Game: {note}")).color(AMBER).small()).on_hover_text("A note from the mod about the live preview");
                    }
                }
            });
        });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.2);
            ui.heading("Choose the mod folder");
            ui.add_space(6.0);
            ui.label("It is the folder that holds premises\\ and vehicles\\, for example ...\\mods\\VodkaShop.");
            ui.label(egui::RichText::new("Any folder works for trying things out; the two subfolders are made on the first save.").color(WEAK));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let w = 460.0f32.min(ui.available_width() - 200.0);
                ui.add_space(((ui.available_width() - w - 180.0) / 2.0).max(0.0));
                let r = ui.add(egui::TextEdit::singleline(&mut self.welcome_text).desired_width(w).hint_text("Folder path"));
                ui.ctx().accesskit_node_builder(r.id, |n| n.set_label("Folder of the mod"));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button("Browse...").clicked() {
                    if let Some(f) = rfd::FileDialog::new().pick_folder() {
                        self.welcome_text = f.display().to_string();
                    }
                }
                if ui.button("Open").clicked() || enter {
                    let f = PathBuf::from(self.welcome_text.trim());
                    if f.is_dir() {
                        self.open_folder(f, true);
                    } else {
                        self.say_error(format!("{} is not a folder", f.display()));
                    }
                }
            });
        });
    }

    // -----------------------------------------------------------------------
    // Left: lists

    fn left_panel(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        let (np, nv) = self.store.as_ref().map(|s| (s.premises.len(), s.vehicles.len())).unwrap_or((0, 0));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Premises, format!("Premises ({np})"));
            ui.selectable_value(&mut self.tab, Tab::Vehicles, format!("Vehicles ({nv})"));
        });
        let r = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search").desired_width(f32::INFINITY));
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label("Search"));
        ui.horizontal_wrapped(|ui| match self.tab {
            Tab::Premises => {
                if ui.button("New").on_hover_text("An empty place (at the player's position when the game runs)").clicked() {
                    self.new_premises(2);
                }
                if ui.button("Template...").clicked() {
                    self.dialog = Some(Dialog::Template);
                }
                let has = self.cur.is_some();
                if ui.add_enabled(has, egui::Button::new("Duplicate")).clicked() {
                    self.duplicate_premises();
                }
                if ui.add_enabled(has, egui::Button::new("Delete")).clicked() {
                    if let Some(i) = self.cur {
                        self.dialog = Some(Dialog::DeletePremises(i));
                    }
                }
            }
            Tab::Vehicles => {
                if ui.button("New").clicked() {
                    self.new_vehicle();
                }
                let has = self.cur_vehicle.is_some();
                if ui.add_enabled(has, egui::Button::new("Duplicate")).clicked() {
                    self.duplicate_vehicle();
                }
                if ui.add_enabled(has, egui::Button::new("Delete")).clicked() {
                    if let Some(i) = self.cur_vehicle {
                        self.dialog = Some(Dialog::DeleteVehicle(i));
                    }
                }
            }
        });
        ui.separator();

        if self.tab == Tab::Premises {
            egui::CollapsingHeader::new("Property packages").default_open(true).show(ui, |ui| {
                let (text, color) = match self.caps.find("package.v2").map(|c| c.status) {
                    Some(Status::Verified) => ("The mod reads packages itself: verified in the game.", GREEN),
                    _ if self.caps.usable("package.v2") => ("The mod reads packages itself. Tested without the game; not yet seen in the game.", AMBER),
                    _ => ("This version of the mod cannot read packages.", RED),
                };
                ui.label(egui::RichText::new(text).small().color(color));
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(self.cur.is_some(), egui::Button::new("Export…"))
                        .on_hover_text("Makes one .mmgta file of one or more properties, or the next version of it")
                        .clicked()
                    {
                        self.open_export();
                    }
                    if ui
                        .add_enabled(!self.preview_on, egui::Button::new("Import…"))
                        .on_disabled_hover_text("Turn off live preview before importing")
                        .on_hover_text("Unpacks a package into this folder so that it can be edited. Use an offline project.")
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new().add_filter("MapMaster package", &["mmgta", "vodka"]).pick_file() {
                            match crate::package::import(self.store.as_mut().unwrap(), &path) {
                                Ok(added) => {
                                    self.search.clear();
                                    if let Some(&i) = added.first() {
                                        self.select_premises(i);
                                    }
                                    self.say(format!(
                                        "{} propert{} added to this folder for editing.",
                                        added.len(),
                                        if added.len() == 1 { "y" } else { "ies" }
                                    ));
                                }
                                Err(e) => self.say_error(e),
                            }
                        }
                    }
                });
            });
        }
        let needle = self.search.trim().to_lowercase();
        let rows: Vec<(usize, String, String, bool, bool, usize, usize)> = match self.tab {
            Tab::Premises => (0..np)
                .filter_map(|i| {
                    let issues = self.premises_issues(i);
                    let d = &self.store.as_ref()?.premises[i];
                    let p = &d.data;
                    let hay = format!("{} {} {} {}", p.name, p.id, p.kind, p.place).to_lowercase();
                    if !needle.is_empty() && !hay.contains(&needle) {
                        return None;
                    }
                    let e = issues.iter().filter(|x| x.severity == Severity::Error).count();
                    Some((
                        i,
                        if p.name.is_empty() { "(no name)".into() } else { p.name.clone() },
                        format!("{} - {}", p.kind, p.id),
                        p.for_sale,
                        d.is_dirty(),
                        e,
                        issues.len() - e,
                    ))
                })
                .collect(),
            Tab::Vehicles => (0..nv)
                .filter_map(|i| {
                    let issues = self.vehicle_issues(i);
                    let d = &self.store.as_ref()?.vehicles[i];
                    let v = &d.data;
                    let hay = format!("{} {} {} {}", v.name, v.id, v.model, v.category).to_lowercase();
                    if !needle.is_empty() && !hay.contains(&needle) {
                        return None;
                    }
                    let e = issues.iter().filter(|x| x.severity == Severity::Error).count();
                    Some((
                        i,
                        if v.name.is_empty() { "(no name)".into() } else { v.name.clone() },
                        format!("{} - {}", if v.model.is_empty() { "no model" } else { &v.model }, v.id),
                        v.for_sale,
                        d.is_dirty(),
                        e,
                        issues.len() - e,
                    ))
                })
                .collect(),
        };
        let current = match self.tab {
            Tab::Premises => self.cur,
            Tab::Vehicles => self.cur_vehicle,
        };

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if rows.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(if needle.is_empty() { "Nothing here yet." } else { "No match." }).color(WEAK));
            }
            for (i, title, sub, for_sale, dirty, errors, warnings) in rows {
                if list_row(ui, current == Some(i), &title, &sub, for_sale, dirty, errors, warnings).clicked() {
                    match self.tab {
                        Tab::Premises => self.select_premises(i),
                        Tab::Vehicles => {
                            self.cur_vehicle = Some(i);
                            self.showroom.look_at = None;
                        }
                    }
                }
            }
            if let Some(s) = &self.store {
                if !s.broken.is_empty() {
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Could not be read (left untouched):").color(RED).small());
                    for b in &s.broken {
                        let name = b.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        ui.label(egui::RichText::new(name).small()).on_hover_text(&b.error);
                    }
                }
            }
        });
    }

    fn empty_premises(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            ui.heading("No premises selected");
            ui.label(egui::RichText::new("Make a new one, start from a template, or pick one on the left.").color(WEAK));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 260.0).max(0.0) / 2.0);
                if ui.button("New premises").clicked() {
                    self.new_premises(2);
                }
                if ui.button("New from template...").clicked() {
                    self.dialog = Some(Dialog::Template);
                }
            });
        });
    }

    // -----------------------------------------------------------------------
    // Right: properties and library

    fn right_panel(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("library").resizable(true).default_size(300.0).size_range(150.0..=600.0).show(ui, |ui| self.library_panel(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(6.0);
                self.place_properties(ui);
                ui.add_space(4.0);
                self.selected_properties(ui);
                self.preview_problems(ui);
                ui.add_space(4.0);
                self.entrances_panel(ui);
                self.doors_panel(ui);
                ui.add_space(8.0);
            });
        });
    }

    fn focus(&mut self, key: &'static str, r: &egui::Response) {
        if self.focus_field == Some(key) {
            r.request_focus();
            r.scroll_to_me(Some(Align::Center));
            self.focus_field = None;
        }
    }

    fn place_properties(&mut self, ui: &mut Ui) {
        let player = self.live.player().cloned();
        let Some(i) = self.cur else { return };
        let ctx = ui.ctx().clone();
        let Some(dir) = self.store.as_ref().map(|s| s.premises_dir()) else { return };
        let Some(p) = self.store.as_ref().map(|s| s.premises[i].data.clone()) else { return };
        let mut p2 = p.clone();
        let pic_state = self.picture(&dir, &p.picture);
        let tex = if p.picture.trim().is_empty() { None } else { self.picture_texture(&ctx, &dir, &p.picture) };
        let mut pick_picture = false;
        let mut studio = false;
        let file_name = self.store.as_ref().map(|s| s.premises[i].file_name()).unwrap_or_default();

        section(ui, "Place", Some(&file_name));
        egui::Grid::new("place_grid").num_columns(2).spacing([10.0, 6.0]).striped(false).show(ui, |ui| {
            ui.label("Name");
            let r = ui.add(egui::TextEdit::singleline(&mut p2.name).desired_width(f32::INFINITY).hint_text("Shown in the phone app"));
            self.focus("name", &r);
            ui.end_row();

            ui.label("ID").on_hover_text("Unique among all files. Letters, digits, '.', '_' and '-'.");
            let r = ui.add(egui::TextEdit::singleline(&mut p2.id).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
            self.focus("id", &r);
            ui.end_row();

            ui.label("Kind");
            let r = egui::ComboBox::from_id_salt("kind")
                .selected_text(p2.kind.clone())
                .width(160.0)
                .show_ui(ui, |ui| {
                    for k in KINDS {
                        ui.selectable_value(&mut p2.kind, k.to_string(), k);
                    }
                })
                .response;
            self.focus("kind", &r);
            ui.end_row();

            ui.label("For sale");
            ui.horizontal(|ui| {
                toggle(ui, &mut p2.for_sale, "For sale");
                ui.label(egui::RichText::new(if p2.for_sale { "Request Real Estate listing" } else { "Not for sale" }).color(WEAK));
            });
            ui.end_row();

            ui.label("Price");
            ui.vertical(|ui| {
                let r = ui.add(egui::DragValue::new(&mut p2.price).range(0..=10_000_000).speed(10.0).prefix("$ "));
                self.focus("price", &r);
                if p2.price > POCKET_LIMIT {
                    ui.label(egui::RichText::new("Over the pocket limit: the pocket holds at most $20,000 and must hold more than the price.").color(RED).small());
                }
            });
            ui.end_row();

            ui.label("Area").on_hover_text("The district or area shown in the app (the 'place' key)");
            ui.add(egui::TextEdit::singleline(&mut p2.place).desired_width(f32::INFINITY).hint_text("e.g. Bayside"));
            ui.end_row();

            ui.label("Description");
            ui.add(egui::TextEdit::multiline(&mut p2.description).desired_rows(2).desired_width(f32::INFINITY));
            ui.end_row();

            ui.label("Picture");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut p2.picture).desired_width(92.0).hint_text("file beside the json"));
                    self.focus("picture", &r);
                    if ui.button("Choose...").on_hover_text("Pick a PNG or JPG; it is copied beside the json").clicked() {
                        pick_picture = true;
                    }
                    let shown = !self.settings.plan_view;
                    let b = ui.add_enabled(shown, egui::Button::new("Take"))
                        .on_hover_text("Photographs what the 3D view shows in the frame, 512 x 512, without labels and outlines. It shows the game's own models: it is for your game and is left out of packages.")
                        .on_disabled_hover_text("Only of the 3D view");
                    self.frame_picture |= shown && b.hovered();
                    if b.clicked() {
                        self.take_picture = Some(studio::Shoot::Listing);
                    }
                    studio |= ui.button("Studio...").on_hover_text("Pictures in any size and light, for yourself or for the listing").clicked();
                });
                picture_preview(ui, tex.as_ref(), pic_state, &p2.picture);
            });
            ui.end_row();

            ui.label("Position").on_hover_text("World metres: x east, y north, z = ground + 1.0 (the middle of a standing character)");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::DragValue::new(&mut p2.position[0]).speed(0.1).fixed_decimals(2).prefix("x "));
                    self.focus("position", &r);
                    ui.add(egui::DragValue::new(&mut p2.position[1]).speed(0.1).fixed_decimals(2).prefix("y "));
                    ui.add(egui::DragValue::new(&mut p2.position[2]).speed(0.05).fixed_decimals(2).prefix("z "));
                });
                let b = ui.add_enabled(player.is_some(), egui::Button::new("Set place to player's position"));
                let b = if player.is_some() {
                    b.on_hover_text("Props keep their offsets, so they move with the place")
                } else {
                    b.on_disabled_hover_text("Start the game with the mod: live.json must be fresh")
                };
                if b.clicked() {
                    if let Some(pl) = &player {
                        p2.position = round3(pl.position);
                        p2.heading = (pl.heading * 10.0).round() / 10.0;
                    }
                }
            });
            ui.end_row();

            ui.label("Heading").on_hover_text(HEADING_NOTE);
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut p2.heading).range(0.0..=360.0).speed(1.0).suffix(" deg"))
                    .on_hover_text(HEADING_NOTE);
            });
            ui.end_row();

            ui.label("Notes").on_hover_text(NOT_USED_YET);
            ui.add(egui::TextEdit::multiline(&mut p2.notes).desired_rows(1).desired_width(f32::INFINITY).hint_text("for you; not used by the mod yet"))
                .on_hover_text(NOT_USED_YET);
            ui.end_row();
        });

        if studio {
            self.open_studio();
        }
        if pick_picture {
            if let Some(src) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_file() {
                match import_picture(&src, &dir) {
                    Ok(name) => {
                        p2.picture = name.clone();
                        self.pictures.remove(&dir.join(&name));
                        self.say(format!("Picture {name} is beside the json"));
                    }
                    Err(e) => self.say_error(format!("Picture not added: {e}")),
                }
            }
        }
        if p2 != p {
            if let Some(s) = self.store.as_mut() {
                s.premises[i].data = p2;
            }
        }
    }

    /// The props the game reports as failed or still loading; click one to
    /// select it.
    fn preview_problems(&mut self, ui: &mut Ui) {
        let marks = self.preview_marks();
        let Some(d) = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)) else { return };
        let rows: Vec<(usize, String, PropReport)> = d
            .data
            .props
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let r = marks.get(&p.key)?;
                if !matches!(r.state, PropState::Failed | PropState::Loading) {
                    return None;
                }
                let name = if p.label.is_empty() { p.model.clone() } else { p.label.clone() };
                Some((i, name, r.clone()))
            })
            .collect();
        if rows.is_empty() {
            return;
        }
        ui.add_space(4.0);
        section(ui, "In the game", Some("live preview"));
        for (i, name, r) in rows {
            let (text, c) = match r.state {
                PropState::Failed if r.error.is_empty() => (format!("Prop {} - {name}: failed", i + 1), RED),
                PropState::Failed => (format!("Prop {} - {name}: failed ({})", i + 1, r.error), RED),
                _ => (format!("Prop {} - {name}: loading", i + 1), AMBER),
            };
            let l = ui.add(egui::Label::new(egui::RichText::new(text).color(c).small()).sense(Sense::click()));
            if l.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Select this prop").clicked() {
                self.go_to(Target::Prop(i));
            }
        }
    }

    fn selected_properties(&mut self, ui: &mut Ui) {
        let player = self.live.player().cloned();
        let marks = self.preview_marks();
        let preview_current = self.preview_is_current();
        let sel = self.sel;
        let Some(i) = self.cur else { return };
        if self.group_panel(ui) {
            self.shown_prop = None;
            return;
        }
        let top = ui.cursor().min;
        let room = self.room_fit();
        let mut look_in = false;
        let mut clear = false;
        let mut join = None;
        let joints = match sel {
            Sel::Prop(pi) if room.is_some() => self.joints(pi),
            _ => Default::default(),
        };
        let Sel::Prop(pi) = sel else {
            self.shown_prop = None;
            if matches!(sel, Sel::None) {
                section(ui, "Selected prop", None);
                ui.label(egui::RichText::new("Click a prop in the view, or add one from the library below.").color(WEAK));
            }
            return;
        };
        let Some(store) = self.store.as_mut() else { return };
        let place = &mut store.premises[i].data;
        let position = place.position;
        let count = place.props.len();
        let Some(prop) = place.props.get_mut(pi) else { return };
        let mut delete = false;
        let mut duplicate = false;
        let mut down = false;
        section(ui, &format!("Selected prop ({} of {count})", pi + 1), None);
        let lib_entry = self.lib.find(&prop.model).cloned();
        egui::Grid::new("prop_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Model");
            ui.vertical(|ui| {
                ui.add(egui::TextEdit::singleline(&mut prop.model).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                match &lib_entry {
                    Some(l) if l.tried => {
                        ui.label(egui::RichText::new(format!("{} - {}", l.label, l.category)).color(WEAK).small());
                    }
                    Some(l) => {
                        ui.label(egui::RichText::new(format!("{} - not tried in the game", l.label)).color(AMBER).small());
                    }
                    None if room.is_some() => {
                        ui.label(egui::RichText::new("A room of the game - not tried in the game").color(AMBER).small());
                    }
                    None => {
                        ui.label(egui::RichText::new("Not in the library").color(AMBER).small());
                    }
                }
            });
            ui.end_row();
            if let Some(s) = self.models.shape(&prop.model) {
                ui.label("Size").on_hover_text("Width, depth and height of the game's own model");
                ui.label(format!("{:.2} x {:.2} x {:.2} m", s.size[0], s.size[1], s.size[2]));
                ui.end_row();
            }
            if let Some(m) = self.models.get(&prop.model) {
                ui.label("Solid").on_hover_text("Whether the game's own model has collision that stops people");
                ui.label(if m.collision.as_ref().is_some_and(|c| c.stops_people()) { "Yes" } else { "No, one walks through it" });
                ui.end_row();
            }
            if let Some((r, fit)) = &room {
                ui.label("Room");
                ui.label(format!("{:.0} m² of floor, {:.2} m high", r.area, r.height));
                ui.end_row();
                let [inside, way] = roombook::describe(*fit, &joints);
                ui.label("Stands").on_hover_text("Whether walls, trees or ground of the world are in the room: in the game one would see and bump into them. Looked at from the middle and from each doorway.");
                ui.add(egui::Label::new(egui::RichText::new(inside.1).color(inside.0)).wrap());
                ui.end_row();
                ui.label("Way in").on_hover_text("The best of its doorways: whether one can walk through it, and how high the floor is over the ground before it");
                ui.add(egui::Label::new(egui::RichText::new(way.1).color(way.0)).wrap());
                ui.end_row();
                for (name, of) in &joints.with {
                    ui.label("Joined to");
                    let (color, text) = if *of != roombook::Of::Room { (AMBER, format!("{name}, which the mod cannot open yet")) } else { (GREEN, name.clone()) };
                    ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
                    ui.end_row();
                }
            }
            ui.label("Label");
            ui.add(egui::TextEdit::singleline(&mut prop.label).desired_width(f32::INFINITY));
            ui.end_row();
            ui.label("Offset").on_hover_text("Metres from the place's position along the world axes: x east, y north");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut prop.offset[0]).speed(0.05).fixed_decimals(2).prefix("x "));
                ui.add(egui::DragValue::new(&mut prop.offset[1]).speed(0.05).fixed_decimals(2).prefix("y "));
            });
            ui.end_row();
            ui.label("Height").on_hover_text("Height above the ground at the place's position. 0 = standing on the ground. Stored as dz = height - 1.0. Props do not fall by themselves.");
            let mut h = prop.height_above_ground();
            if ui.add(egui::DragValue::new(&mut h).speed(0.02).fixed_decimals(2).suffix(" m above ground")).changed() {
                prop.set_height_above_ground(h);
            }
            ui.end_row();
            ui.label("Heading").on_hover_text(HEADING_NOTE);
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut prop.heading).range(0.0..=360.0).speed(1.0).suffix(" deg")).on_hover_text(HEADING_NOTE);
            });
            ui.end_row();
            if preview_current {
                ui.label("In the game").on_hover_text("What the live preview reports for this prop");
                let (text, c) = match marks.get(&prop.key) {
                    Some(r) => match &r.state {
                        PropState::Shown => ("Shown".to_string(), GREEN),
                        PropState::Loading => ("Loading".to_string(), AMBER),
                        PropState::Failed if r.error.is_empty() => ("Failed".to_string(), RED),
                        PropState::Failed => (format!("Failed: {}", r.error), RED),
                        PropState::Other(s) => (s.clone(), WEAK),
                    },
                    None => ("Not reported by the game".to_string(), WEAK),
                };
                ui.add(egui::Label::new(egui::RichText::new(text).color(c)).wrap());
                ui.end_row();
            }
        });
        if room.is_none() {
            let known = self.models.shape(&prop.model);
            let shape = known.unwrap_or_else(|| scene3d::prop_shape(&self.lib, &self.models, &prop.model));
            leaf::fields(ui, prop, &shape, known.is_some());
        }
        ui.horizontal_wrapped(|ui| {
            let b = ui.add_enabled(player.is_some(), egui::Button::new("Put at player's position"));
            let b = if player.is_some() { b } else { b.on_disabled_hover_text("Start the game with the mod: live.json must be fresh") };
            if b.clicked() {
                if let Some(pl) = &player {
                    prop.offset = [
                        geom::snap(pl.position[0] - position[0], 0.01),
                        geom::snap(pl.position[1] - position[1], 0.01),
                        // On the ground at the player's feet.
                        geom::snap(pl.position[2] - 1.0 - position[2], 0.01),
                    ];
                }
            }
            if room.is_some() && ui.button("Look inside").on_hover_text("Puts the camera into the room").clicked() {
                look_in = true;
            }
            let loaded = room.as_ref().is_some_and(|r| r.1.is_some());
            if room.is_some()
                && ui
                    .add_enabled(loaded, egui::Button::new("Find a clear spot"))
                    .on_hover_text(
                        "Moves and turns the room to the nearest place where nothing of the world is in it and its doorway leads out onto the ground",
                    )
                    .clicked()
            {
                clear = true;
            }
            if room.is_some() {
                ui.add_enabled_ui(loaded && !joints.offers.is_empty(), |ui| {
                    ui.menu_button("Join to…", |ui| {
                        for o in &joints.offers {
                            if ui.button(&o.label).clicked() {
                                join = Some(o.clone());
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text("Moves and turns the room so that its doorway leads into another room, or is behind a door of a building")
                    .on_disabled_hover_text(
                        "Nothing to join it to: add another room with a doorway, or a door with \"Inspect door\" and \"Add to this property\"",
                    );
                });
            }
            if ui.button("Put down").on_hover_text("Lets it down on the floor, table or ground under it (End key)").clicked() {
                down = true;
            }
            if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
                duplicate = true;
            }
            if ui.button("Delete").on_hover_text("Delete key").clicked() {
                delete = true;
            }
        });
        // A prop chosen in the view has its properties under the fold.
        // Those of a room grow once it is known to be one.
        let shown = (i, pi, room.is_some());
        if self.shown_prop.replace(shown) != Some(shown) {
            ui.scroll_to_rect(Rect::from_min_max(top, Pos2::new(ui.max_rect().right(), ui.cursor().top())), None);
        }
        if let (true, Some((r, _))) = (clear, &room) {
            self.clear_the_room(pi, r);
        }
        if let (Some(o), Some((r, _))) = (join, &room) {
            self.join_room(pi, r, &o);
        }
        if let (true, Some((r, _))) = (look_in, &room) {
            self.look_into_room(pi, r);
        }
        if down {
            self.put_down();
        }
        if duplicate {
            self.duplicate_selected();
        }
        if delete {
            self.delete_selected();
        }
        self.repeat_panel(ui);
    }

    fn doors_panel(&mut self, ui: &mut Ui) {
        let player = self.live.player().cloned();
        let Some(i) = self.cur else { return };
        let sel = self.sel;
        let mut new_sel = None;
        let Some(store) = self.store.as_mut() else { return };
        let place = &mut store.premises[i].data;
        let position = place.position;
        let n = place.doors.len();
        let caps = &self.caps;
        let mut measure = None;
        egui::CollapsingHeader::new(format!("Doors ({n}) - planned: not used by the mod yet"))
            .id_salt("doors")
            .default_open(matches!(sel, Sel::Door(_)))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Plans are stored in the file. The mod does not carry them out yet: no way to open a door of this game is proven. \"Inspect door\" in the 3D view measures a real one.").color(WEAK).small());
                let mut remove = None;
                for (di, d) in place.doors.iter_mut().enumerate() {
                    let selected = sel == Sel::Door(di);
                    egui::Frame::group(ui.style())
                        .stroke(Stroke::new(1.0, if selected { DOOR } else { Color32::from_rgb(50, 55, 63) }))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut d.label).desired_width(120.0).hint_text("Label"));
                                ui.checkbox(&mut d.locked, "locked");
                                if ui.small_button("Select").clicked() {
                                    new_sel = Some(Sel::Door(di));
                                }
                                if ui.small_button("Remove").clicked() {
                                    remove = Some(di);
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut d.offset[0]).speed(0.05).fixed_decimals(2).prefix("x "));
                                ui.add(egui::DragValue::new(&mut d.offset[1]).speed(0.05).fixed_decimals(2).prefix("y "));
                                ui.add(egui::DragValue::new(&mut d.offset[2]).speed(0.05).fixed_decimals(2).prefix("dz "));
                            });
                            if door_details(ui, di, d, position, caps) {
                                measure = Some(di);
                            }
                        });
                }
                if let Some(r) = remove {
                    place.doors.remove(r);
                    new_sel = Some(Sel::None);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add door").clicked() {
                        let off = match &player {
                            Some(pl) => [
                                geom::snap(pl.position[0] - position[0], 0.01),
                                geom::snap(pl.position[1] - position[1], 0.01),
                                geom::snap(pl.position[2] - position[2], 0.01),
                            ],
                            None => [0.0; 3],
                        };
                        place.doors.push(Door::new(&format!("Door {}", place.doors.len() + 1), off));
                        new_sel = Some(Sel::Door(place.doors.len() - 1));
                    }
                    if player.is_some() {
                        ui.label(egui::RichText::new("added at the player's position").color(WEAK).small());
                    }
                });
            });
        if let Some(s) = new_sel {
            self.sel = s;
        }
        if let Some(di) = measure {
            self.measure_door(i, di);
        }
    }

    /// Measures the world's geometry where the property's door `di` is.
    fn measure_door(&mut self, ci: usize, di: usize) {
        let Some(world) = &self.world else {
            self.say_error("No world geometry is loaded: there is nothing to measure. The height map has no walls.");
            return;
        };
        let Some(doc) = self.store.as_mut().and_then(|s| s.premises.get_mut(ci)) else { return };
        let place = doc.data.position;
        let Some(d) = doc.data.doors.get_mut(di) else { return };
        let survey = crate::doors::measure(&world.scene.placed(place), d, place, &world.source);
        if let (Some(record), Some(survey)) = (d.survey(place), survey) {
            self.door = Some(DoorLook { survey, record, place });
        }
    }

    fn library_panel(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Library").strong());
            ui.label(egui::RichText::new("click to add in the middle of the view, or drag onto the view").color(WEAK).small());
        });
        ui.add(egui::TextEdit::singleline(&mut self.lib_search).hint_text("Search models").desired_width(f32::INFINITY));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            if ui.selectable_label(self.lib_cat.is_none(), "all").clicked() {
                self.lib_cat = None;
            }
            for c in CATEGORIES.into_iter().chain([roombook::ROOMS, bringin::YOURS]) {
                if ui.selectable_label(self.lib_cat == Some(c), c).clicked() {
                    self.lib_cat = if self.lib_cat == Some(c) { None } else { Some(c) };
                }
            }
        });
        let rooms = self.lib_cat == Some(roombook::ROOMS);
        ui.horizontal_wrapped(|ui| {
            if rooms {
                return;
            }
            if ui.button("Add model...").on_hover_text("Add a model name by hand to your own library").clicked() {
                self.dialog = Some(Dialog::AddModel { model: String::new(), label: String::new(), category: 7, w: 0.8, d: 0.8, tried: false });
            }
            if ui.button("Import names...").on_hover_text("One model per line; a line may be: name | what it is | anything").clicked() {
                self.dialog = Some(Dialog::Import { text: String::new() });
            }
            let tip = "A model in the open glTF format (.glb, .gltf), with its materials. The game does not have it: it is seen here only.";
            if ui.add_enabled(self.store.is_some(), egui::Button::new("Import a model...")).on_hover_text(tip).clicked() {
                self.bring_in(None, bringin::What::Model, &ui.ctx().clone());
            }
            if ui
                .add_enabled(self.cur.is_some(), egui::Button::new("Build a room..."))
                .on_hover_text("Walls, floor and ceiling of your own size, or stairs, from models of this library")
                .clicked()
            {
                self.open_site();
            }
        });
        ui.separator();
        if rooms {
            if let Some(m) = self.room_book(ui) {
                self.add_in_view(&m);
            }
            return;
        }
        let needle = self.lib_search.trim().to_lowercase();
        let own = self.own_in_library();
        let items: Vec<(LibProp, bool)> = own
            .iter()
            .map(|p| (p, false))
            .chain(self.lib.all())
            .filter(|(p, _)| self.lib_cat.map(|c| p.category == c).unwrap_or(true))
            .filter(|(p, _)| {
                needle.is_empty() || p.model.to_lowercase().contains(&needle) || p.label.to_lowercase().contains(&needle) || p.category.contains(&needle)
            })
            .map(|(p, u)| (p.clone(), u))
            .collect();
        let mut add: Option<String> = None;
        let mut remove_user: Option<String> = None;
        let mut toggle_tried: Option<String> = None;
        let mut delete: Option<String> = None;
        egui::ScrollArea::vertical().id_salt("lib_scroll").auto_shrink([false, false]).show(ui, |ui| {
            if items.is_empty() {
                ui.label(egui::RichText::new("No model matches.").color(WEAK));
            }
            for (p, user) in &items {
                let r = library_row(ui, p, *user, &mut self.models);
                if r.clicked() {
                    add = Some(p.model.clone());
                }
                if r.drag_started() {
                    r.dnd_set_drag_payload(LibDrag(p.model.clone()));
                }
                if p.category == bringin::YOURS {
                    r.context_menu(|ui| {
                        if ui.button("Delete this model").on_hover_text("Its file is deleted from the disk").clicked() {
                            delete = Some(p.model.clone());
                            ui.close();
                        }
                    });
                } else if *user {
                    r.context_menu(|ui| {
                        let flip = if p.tried { "Mark as not tried in the game" } else { "Mark as tried in the game" };
                        if ui.button(flip).clicked() {
                            toggle_tried = Some(p.model.clone());
                            ui.close();
                        }
                        if ui.button("Remove from my library").clicked() {
                            remove_user = Some(p.model.clone());
                            ui.close();
                        }
                    });
                }
            }
        });
        if let Some(m) = add {
            self.add_in_view(&m);
        }
        if let Some(m) = delete {
            self.delete_own_model(&m);
        }
        if let Some(m) = toggle_tried {
            if let Some(p) = self.lib.user.iter_mut().find(|p| p.model == m) {
                p.tried = !p.tried;
            }
            if let Err(e) = self.save_user_library() {
                self.say_error(e);
            }
        }
        if let Some(m) = remove_user {
            self.lib.user.retain(|p| p.model != m);
            match self.save_user_library() {
                Ok(()) => self.say(format!("Removed {m} from your library")),
                Err(e) => self.say_error(e),
            }
        }
    }

    /// Adds a model of the library where the middle of the view is.
    fn add_in_view(&mut self, model: &str) {
        // In 3D: where it meets the ground.
        let in_3d = if self.settings.plan_view {
            None
        } else {
            let place = self.cur.and_then(|c| Some(self.store.as_ref()?.premises.get(c)?.data.position));
            place.and_then(|p| self.stand(&self.view3d.ray(self.view3d.rect().center()), p))
        };
        let [x, y] = self.view.center;
        self.add_prop_standing(model, in_3d.unwrap_or([x as f32, y as f32, 0.0]));
    }

    // -----------------------------------------------------------------------
    // Checks

    fn checks_panel(&mut self, ui: &mut Ui) {
        let Some(i) = self.cur else { return };
        let issues = self.premises_issues(i);
        ui.add_space(4.0);
        let e = issues.iter().filter(|x| x.severity == Severity::Error).count();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Checks").strong());
            if issues.is_empty() {
                ui.label(egui::RichText::new("No problems found").color(GREEN));
            } else {
                ui.label(egui::RichText::new(format!("{e} error(s), {} warning(s) - click one to go there", issues.len() - e)).color(WEAK));
            }
        });
        if let Some(t) = issues_list(ui, &issues) {
            self.go_to(t);
        }
    }

    fn go_to(&mut self, t: Target) {
        let Some(d) = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)) else { return };
        match t {
            Target::Prop(i) => {
                if let Some(p) = d.data.props.get(i) {
                    self.view.center = [p.offset[0], p.offset[1]];
                    if !self.settings.plan_view {
                        let shape = scene3d::prop_shape(&self.lib, &self.models, &p.model);
                        let heading = p.heading as f32;
                        self.view3d.frame_box(scene3d::prop_center(p.offset, shape.shift(heading)), shape.size, heading);
                    }
                    self.sel = Sel::Prop(i);
                }
            }
            Target::Door(i) => {
                if let Some(p) = d.data.doors.get(i) {
                    self.view.center = [p.offset[0], p.offset[1]];
                    self.sel = Sel::Door(i);
                }
            }
            Target::Field(f) => self.focus_field = Some(f),
        }
    }

    // -----------------------------------------------------------------------
    // Geometry inspection: measured space analysis over the live scene meshes.

    /// Controls and a colour-coded readout for the geometry inspector. The run
    /// itself happens after the scene meshes are built (see `centre`), because
    /// it needs the merged world/map geometry, not just the prop boxes.
    fn geom_inspect_ui(&mut self, ui: &mut Ui) {
        let picking = self.tool == Tool::Probe;
        let mut pick = false;
        let g = &mut self.geom;
        egui::CollapsingHeader::new("Geometry inspection").id_salt("geom_inspect").default_open(g.show).show(ui, |ui| {
            g.show = true;
            ui.horizontal_wrapped(|ui| {
                ui.label("Probe");
                for (i, axis) in ["x", "y", "z"].iter().enumerate() {
                    ui.add(egui::DragValue::new(&mut g.probe[i]).speed(0.25).prefix(format!("{axis} ")).suffix(" m"));
                }
                if ui.button("Analyze").clicked() {
                    g.run = true;
                }
                if ui.selectable_label(picking, "Pick in the view").on_hover_text("Then click a floor: the probe goes 1.2 m above it").clicked() {
                    pick = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Slider::new(&mut g.clearance, 0.1..=2.0).text("clearance"))
                    .on_hover_text("Half-size of the box tested around the probe for obstructions.");
                ui.add(egui::Slider::new(&mut g.slope_deg, 0.0..=60.0).text("walk slope°"));
                ui.add(egui::Slider::new(&mut g.region_radius, 5.0..=120.0).text("region"))
                    .on_hover_text("Only geometry within this distance of the probe is analysed.");
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut g.confirmed, "Known interior").on_hover_text(
                    "External metadata confirms a real interior here. Geometry alone cannot \
                         establish this, so leave it off unless you know.",
                );
                ui.checkbox(&mut g.marker, "Show probe");
                ui.checkbox(&mut g.section, "Show cut").on_hover_text("The walls cut at the probe's height, as on a floor plan");
                ui.checkbox(&mut g.occupied, "Show occupied cells");
                ui.add(egui::DragValue::new(&mut g.cell).range(0.25..=5.0).speed(0.05).prefix("cell ").suffix(" m"));
            });
            match g.result {
                Some(r) => {
                    let (label, color) = scene3d::space_label(r.class);
                    ui.colored_label(color, label);
                    ui.small(format!(
                        "{} triangles · walkable floor {:.1} m² · occupancy {:.0}% · enclosed {:.1} m³{}",
                        r.triangles,
                        r.walkable_floor_area,
                        r.occupancy_fill * 100.0,
                        r.enclosed_volume,
                        match r.headroom {
                            Some(h) => format!(" · headroom {h:.2} m"),
                            None => String::new(),
                        },
                    ));
                }
                None => {
                    ui.small("Set a probe point and press Analyze to classify and measure the space.");
                }
            }
        });
        if pick {
            self.tool = if picking { Tool::Select } else { Tool::Probe };
        }
    }

    // -----------------------------------------------------------------------
    // Centre: "3D | Plan" and the 3D view

    fn centre(&mut self, ui: &mut Ui) {
        // The panel has no frame, so that the view reaches its edges; the bars above it need a background.
        ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, ui.visuals().panel_fill);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(AMBER, if self.world.is_some() { self.map_source.to_string() } else { format!("{}  ·  Interiors unknown", self.map_source) })
                .on_hover_text("Height scans and prop boxes cannot establish what is behind a door.");
            if !self.settings.plan_view {
                let inspect = &mut self.inspection;
                ui.checkbox(&mut inspect.labels, "Labels");
                if !matches!(self.sel, Sel::Prop(_)) {
                    inspect.solo = false;
                }
                ui.add_enabled_ui(matches!(self.sel, Sel::Prop(_)), |ui| {
                    ui.checkbox(&mut inspect.solo, "Solo prop");
                });
                ui.checkbox(&mut inspect.cut, "Slice map").on_hover_text("Visual cut only. Ground placement still uses the full height scan.");
                self.world_state(ui);
            }
        });
        if self.inspection.cut && !self.settings.plan_view {
            let inspect = &mut self.inspection;
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.selectable_value(&mut inspect.axis, i, *label);
                }
                ui.add(egui::Slider::new(&mut inspect.offset, -50.0..=50.0).suffix(" m"));
                ui.checkbox(&mut inspect.flip, "Reverse");
                ui.small("Visual only · ground unchanged");
            });
        }
        if !self.settings.plan_view {
            // With ids of their own: what appears here must not close an open
            // menu of the bar below.
            ui.push_id("geometry inspection", |ui| self.geom_inspect_ui(ui));
            ui.push_id("inspected door", |ui| self.door_look_ui(ui));
        }
        let mut plan = self.settings.plan_view;
        let player = self.live.player().cloned();
        let mut frame_all = false;
        let mut look = false;
        let place_pos = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)).map(|d| d.data.position);
        let game_up = matches!(self.live, live::Status::Fresh(_) | live::Status::Unreadable);
        let scan_status = self.scan_status();
        // "Stop" only while there is something to stop: not once the mod says done.
        let scanning = self.scan.as_ref().is_some_and(|r| r.active()) && !scan_status.done();
        let scan_note = self.scan_state.as_ref().map(|s| s.note.clone()).unwrap_or_default();
        let map_tiles = self.overview.overview().tile_count().max(self.map.count());
        let mut scan_click = false;
        let mut scan_all_click = false;
        let mut stop_click = false;
        let mut top_click = false;
        let mut move_click = false;
        let mut goto_click = false;
        let mut go_in = None;
        let top_on = self.top_view.is_some();
        let move_on = self.move_place;
        let mut radius = self.settings.detail_radius();
        let mut load_click = false;
        let mut world_auto = self.settings.load_world;
        let mut world_radius = self.settings.world_radius() as u32;
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            // Wrapped: what does not fit would widen the view under the panel
            // on the right, and its middle would not be where one sees it.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui.selectable_label(!plan, "3D").on_hover_text("The place in 3D").clicked() {
                    plan = false;
                }
                if ui.selectable_label(plan, "Plan").on_hover_text("The place seen from above, north up").clicked() {
                    plan = true;
                }
                ui.spacing_mut().item_spacing.x = 8.0;
                if plan {
                    return;
                }
                ui.separator();
                if ui.button("Go to place").on_hover_text("Fly back to the place and show all of it (F)").clicked() {
                    frame_all = true;
                }
                self.look_menu(ui);
                let door_on = self.tool == Tool::Door;
                if ui
                    .selectable_label(door_on, "Inspect door")
                    .on_hover_text("Then click a door or a wall of the world's geometry: what it is, how big, and what is behind it")
                    .clicked()
                {
                    self.tool = if door_on { Tool::Select } else { Tool::Door };
                }
                go_in = self.around_menu(ui, place_pos);
                if ui.selectable_label(top_on, "Top view").on_hover_text("Look straight down from high up; click the ground to go there (T)").clicked() {
                    top_click = true;
                }
                ui.menu_button("Go to…", |ui| {
                    ui.label("A position in the world: x y, or x y z");
                    let r = ui.add(egui::TextEdit::singleline(&mut self.goto_text).hint_text("-461, 1223.5, 3.1").desired_width(190.0));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    let ok = scene3d::parse_coordinates(&self.goto_text).is_some();
                    if !ok && !self.goto_text.trim().is_empty() {
                        ui.label(egui::RichText::new("Two or three numbers").color(AMBER).small());
                    }
                    if (ui.add_enabled(ok, egui::Button::new("Go")).clicked() || enter) && ok {
                        goto_click = true;
                        ui.close();
                    }
                })
                .response
                .on_hover_text("Fly the camera to a position in the world");
                let b = ui.add_enabled(player.is_some(), egui::Button::new("Look from the player"));
                let b = if player.is_some() {
                    b.on_hover_text("Put the camera where the player stands in the game, facing the same way")
                } else {
                    b.on_disabled_hover_text(GAME_NOT_RUNNING)
                };
                if b.clicked() {
                    look = true;
                }
                if ui
                    .selectable_label(move_on, "Move place here")
                    .on_hover_text("Then click the ground in the view: the place's position goes there (1 m above the ground). Esc cancels.")
                    .clicked()
                {
                    move_click = true;
                }
                ui.separator();
                ui.menu_button("Map", |ui| {
                    let b = ui.add_enabled(game_up && place_pos.is_some(), egui::Button::new("Scan this area"));
                    let b = if game_up {
                        b.on_hover_text(
                            "Ask the game to measure the ground and buildings within 192 m of the place. \
                             The mod may move the player around while it scans.",
                        )
                    } else {
                        b.on_disabled_hover_text(GAME_NOT_RUNNING)
                    };
                    if b.clicked() {
                        scan_click = true;
                        ui.close();
                    }
                    let b = ui.add_enabled(game_up, egui::Button::new("Scan the whole map..."));
                    let b = if game_up {
                        b.on_hover_text("Ask the game to measure the whole map. It takes long and the game cannot be played meanwhile.")
                    } else {
                        b.on_disabled_hover_text(GAME_NOT_RUNNING)
                    };
                    if b.clicked() {
                        scan_all_click = true;
                        ui.close();
                    }
                    if ui.add_enabled(scanning, egui::Button::new("Stop the scan")).clicked() {
                        stop_click = true;
                        ui.close();
                    }
                    let region = self.world.as_ref().and_then(|w| Some((w.scene.middle()?, w.scene.instances.len(), w.scene.textured)));
                    let b = ui.add_enabled(region.is_some() && place_pos.is_some(), egui::Button::new("Go to the loaded world region"));
                    let b = match region {
                        Some((_, n, t)) => b.on_hover_text(format!("{n} objects of the game's own geometry are loaded, {t} of them with textures")),
                        None => b.on_disabled_hover_text("No world geometry is loaded"),
                    };
                    if b.clicked() {
                        if let Some(([x, y, z], _, _)) = region {
                            self.goto_text = format!("{x:.1}, {y:.1}, {z:.1}");
                            goto_click = true;
                        }
                        ui.close();
                    }
                    ui.separator();
                    self.own_worlds_menu(ui, place_pos);
                    ui.separator();
                    let busy = self.world_loader.busy() || self.world_is_own;
                    if ui
                        .add_enabled(!busy && place_pos.is_some(), egui::Button::new("Load the world at the camera"))
                        .on_hover_text(
                            "Read the game's own buildings, roads, terrain and objects around the camera from the installed game. \
                             The first time takes about a minute; a place seen before comes from the cache.",
                        )
                        .on_disabled_hover_text("A part of the world is being loaded, or one of your own is shown")
                        .clicked()
                    {
                        load_click = true;
                        ui.close();
                    }
                    if ui
                        .checkbox(&mut world_auto, "Load the world around the open place")
                        .on_hover_text("Without it the map scan stands in for the world")
                        .changed()
                    {
                        self.world_auto = world_auto;
                        self.models = crate::propmodels::PropModels::new(world_auto);
                        self.showroom.garage = crate::vehicles::Garage::new(world_auto);
                        self.own_models_changed();
                        self.rooms = crate::rooms::Rooms::new(world_auto);
                    }
                    ui.horizontal(|ui| {
                        ui.label("World within");
                        let (lo, hi) = (*crate::gamedetect::REGION_RADIUS.start(), *crate::gamedetect::REGION_RADIUS.end());
                        ui.add(egui::DragValue::new(&mut world_radius).range(lo..=hi).speed(1.0).suffix(" m"))
                            .on_hover_text("For the next region loaded. A dense street of 60 m needs about 1.5 GB of memory");
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Full detail within");
                        let (lo, hi) = (*settings::DETAIL_RADIUS_RANGE.start(), *settings::DETAIL_RADIUS_RANGE.end());
                        ui.add(egui::DragValue::new(&mut radius).range(lo..=hi).speed(5.0).suffix(" m"))
                            .on_hover_text("Map tiles and parts of your own world this close to the camera are drawn in full detail; the rest is coarse");
                    });
                });
                if scanning && ui.button("Stop").on_hover_text("Stop the map scan").clicked() {
                    stop_click = true;
                }
                let text = scan_status.text();
                let shown = if !text.is_empty() {
                    Some(text)
                } else if map_tiles > 0 {
                    Some(format!("Map: {map_tiles} tiles"))
                } else {
                    None
                };
                if let Some(t) = shown {
                    let color = if scan_status.running() || scan_status == mapscan::ScanStatus::NotInWorld {
                        AMBER
                    } else if scan_status.done() {
                        GREEN
                    } else {
                        WEAK
                    };
                    let hover = if scan_note.is_empty() {
                        "The shape of the world, measured in the game: ground and buildings as blocks, no textures".to_string()
                    } else {
                        format!("The mod says: {scan_note}")
                    };
                    ui.label(egui::RichText::new(t).color(color).small()).on_hover_text(hover);
                }
                ui.separator();
                ui.add(
                    egui::Label::new(egui::RichText::new("Right mouse button: look   W A S D: move   Shift: faster   Wheel: speed").color(WEAK).small())
                        .truncate(),
                )
                .on_hover_text(
                    "Click a prop to select it. Drag a selected prop to move it along the ground; Shift+drag changes its height. \
                     E or Space: up, Q: down. Higher up you fly faster. T: top view.",
                );
            });
        });
        if load_click {
            if let Some(p) = place_pos {
                self.load_world_at_camera(p, ui.ctx());
            }
        }
        let new_radius = world_radius != self.settings.world_radius() as u32;
        if new_radius || world_auto != self.settings.load_world || (radius - self.settings.detail_radius()).abs() > 1e-9 {
            self.settings.load_world = world_auto;
            if new_radius {
                self.settings.world_radius = Some(world_radius);
            }
            if (radius - self.settings.detail_radius()).abs() > 1e-9 {
                self.settings.map_detail_radius = Some(radius);
            }
            self.map.radius = self.settings.detail_radius();
            if let Err(e) = self.settings.save() {
                self.say_error(format!("Could not save the settings: {e}"));
            }
        }
        if scan_all_click {
            self.dialog = Some(Dialog::ScanAll);
        }
        if top_click {
            self.toggle_top_view();
        }
        if move_click {
            self.move_place = !self.move_place;
            if self.move_place {
                self.say("Click the ground in the 3D view where the place should be (Esc cancels)");
            }
        }
        if plan != self.settings.plan_view {
            self.settings.plan_view = plan;
            self.drag = None;
            self.drag3d = None;
            if let Err(e) = self.settings.save() {
                self.say_error(format!("Could not save the settings: {e}"));
            }
        }
        if frame_all {
            // A view of the place is not the top view: leave it first (the camera
            // as it was before, so the place is not framed from straight above).
            if let Some(saved) = self.top_view.take() {
                self.view3d.camera = saved;
            }
            self.frame3d_pending = true;
        }
        if scan_click {
            if let Some(p) = place_pos {
                self.scan_start([p[0], p[1]]);
            }
        }
        if let Some(g) = go_in {
            self.go_in(g);
        }
        if goto_click {
            if let (Some(([x, y], z)), Some(place)) = (scene3d::parse_coordinates(&self.goto_text), place_pos) {
                // Without a height: the ground there when the map knows it, else the place's own level.
                let mut at = scene3d::world_to_scene(place, [x, y, z.unwrap_or(place[2])]);
                if z.is_none() {
                    at[2] = self.ground.as_ref().and_then(|g| g.height(at[0], at[1])).unwrap_or(0.0);
                }
                let (p, heading, pitch) = scene3d::arrive_at(at);
                self.top_view = None;
                let cam = &mut self.view3d.camera;
                cam.position = p.into();
                cam.heading = heading;
                cam.pitch = pitch;
                self.say(format!("The camera looks at x {x}, y {y}"));
            }
        }
        if stop_click {
            let whole = self.scan.as_ref().is_some_and(|r| r.whole_map());
            self.scan_stop();
            self.say(if whole {
                "Asked the game to stop the whole-map scan; the mod puts the player back where they stood"
            } else {
                "Asked the game to stop the map scan"
            });
        }
        if look {
            let pos = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)).map(|d| d.data.position);
            if let (Some(pl), Some(pos)) = (&player, pos) {
                // Looking from the player ends the top view (it would keep the camera pointing down).
                if let Some(saved) = self.top_view.take() {
                    self.view3d.camera = saved;
                }
                self.view3d.look_from(scene3d::player_eye(pos, pl.position), pl.heading as f32);
            }
        }
        if plan {
            self.canvas(ui);
        } else {
            self.view_3d(ui);
        }
    }

    /// Where something put under the mouse would stand, in the scene of the
    /// place at `place`: on the game's own floors, shelves and roofs where they
    /// are loaded, elsewhere on the map scan; and on the place's own props.
    fn stand(&self, ray: &vodka_view3d::Ray, place: [f64; 3]) -> Option<[f32; 3]> {
        self.stand_but_for(None, ray, place)
    }

    /// As [`App::stand`], as if the place had no prop `but`.
    fn stand_but_for(&self, but: Option<usize>, ray: &vodka_view3d::Ray, place: [f64; 3]) -> Option<[f32; 3]> {
        let top = self.world.as_ref().filter(|_| self.look.one_storey).map(|_| self.look.floor + self.look.storey_height);
        crate::collision::stand(ray, top, |ray| self.meets(but, ray, place)).or_else(|| scene3d::ground_hit(ray, self.ground.as_ref()))
    }

    /// What a ray meets first of all that stops people, as if the place had no prop `but`.
    fn meets(&self, but: Option<usize>, ray: &vodka_view3d::Ray, place: [f64; 3]) -> Option<crate::collision::Met> {
        let world = self.world.as_ref();
        // The scan is not shown where the world is, but may stand before it.
        let hidden = |p: &[f32; 3]| world.is_some_and(|w| w.hole(place).is_none_or(|[x, y, r]| (p[0] - x).hypot(p[1] - y) < r));
        let props = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map_or(&[][..], |d| &d.data.props);
        let scan = scene3d::ground_hit(ray, self.ground.as_ref()).filter(|p| !hidden(p)).map(|p| (p.into(), vodka_view3d::Vec3::Z));
        let first = crate::collision::nearer(ray, world.and_then(|w| w.collision.cast(ray, place)), scan);
        props.iter().enumerate().filter(|(i, _)| Some(*i) != but).fold(first, |best, (_, p)| {
            let solid = self.models.get(&p.model).and_then(|m| m.collision.as_ref());
            let own = solid.and_then(|s| s.cast(ray, scene3d::prop_origin(p.offset), p.heading as f32));
            crate::collision::nearer(ray, best, own)
        })
    }

    /// Lets the selected prop down, or up out of what it is sunk into by less
    /// than a step, on what stops people there.
    fn put_down(&mut self) {
        // The lowest first: what stands on it comes down after it.
        let mut all = self.chosen();
        let props = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).map_or(&[][..], |d| &d.data.props);
        all.sort_by(|a, b| props[*a].offset[2].total_cmp(&props[*b].offset[2]));
        for i in all {
            self.put_one_down(i);
        }
    }

    fn put_one_down(&mut self, i: usize) {
        let Some(d) = self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)) else { return };
        let Some(p) = d.data.props.get(i) else { return };
        let own = vodka_view3d::Vec3::from(self.anchor(&p.model)).rotated_z(p.heading as f32);
        let o = own + scene3d::prop_origin(p.offset).into();
        let ray = vodka_view3d::Ray { origin: vodka_view3d::Vec3::new(o.x, o.y, o.z + 0.3), dir: vodka_view3d::Vec3::new(0.0, 0.0, -1.0) };
        let Some(at) = self.stand_but_for(Some(i), &ray, d.data.position) else {
            self.say_error("There is nothing under this prop to stand on");
            return;
        };
        if let Some(p) = self.cur_doc().and_then(|d| d.data.props.get_mut(i)) {
            p.offset[2] = scene3d::drop_offset([at[0], at[1], at[2] - own.z])[2];
        }
    }

    /// "Top view" on: straight down from high above the point the view looks
    /// at; off: back to the camera as it was.
    fn toggle_top_view(&mut self) {
        if let Some(saved) = self.top_view.take() {
            self.view3d.camera = saved;
            return;
        }
        let saved = self.view3d.camera;
        let p = saved.position;
        let under = self.ground.as_ref().and_then(|g| g.height(p.x, p.y)).unwrap_or(0.0);
        let target = scene3d::ground_hit(&self.view3d.ray(self.view3d.rect().center()), self.ground.as_ref())
            .filter(|t| (t[0] - p.x).hypot(t[1] - p.y) < 3000.0)
            .unwrap_or([p.x, p.y, under]);
        let c = &mut self.view3d.camera;
        c.position = scene3d::top_view_position(target, p.z).into();
        c.heading = 0.0;
        c.pitch = vodka_view3d::camera::MIN_PITCH;
        self.top_view = Some(saved);
    }

    /// "Move place here": the place's position goes 1 m above the ground
    /// point `hit` (scene), as one undo step; the camera stays where it is in
    /// the world.
    fn move_place_to(&mut self, ci: usize, hit: [f32; 3]) {
        let Some(doc) = self.store.as_mut().and_then(|s| s.premises.get_mut(ci)) else { return };
        let old = doc.data.position;
        let new = scene3d::place_on_ground(scene3d::scene_to_world(old, hit));
        doc.commit();
        doc.data.position = new;
        doc.commit();
        let c = &mut self.view3d.camera;
        c.position = scene3d::camera_after_move(c.position.to_array(), old, new).into();
        if let Some(saved) = &mut self.top_view {
            saved.position = scene3d::camera_after_move(saved.position.to_array(), old, new).into();
        }
        self.move_place = false;
        self.say(format!("Moved the place to x {:.2}, y {:.2}, z {:.2}", new[0], new[1], new[2]));
    }

    /// What there is of the world's own geometry, in one line.
    fn world_state(&self, ui: &mut Ui) {
        let say = |ui: &mut Ui, color, text: String, hover: &str| {
            ui.separator();
            ui.colored_label(color, text).on_hover_text(hover);
        };
        if self.own_world_state(ui) {
            return;
        }
        if self.world_loader.busy() {
            say(ui, AMBER, "Loading the world…".into(), self.world_loader.says());
            return;
        }
        if let Some(e) = self.world_loader.error() {
            say(ui, AMBER, "World not loaded".into(), e);
        } else if let Some(e) = self.models.error() {
            say(ui, AMBER, "Props are drawn as boxes".into(), e);
        } else if self.models.busy() {
            say(ui, AMBER, "Loading models…".into(), "The props' own models are read from the installed game");
        }
        let Some(w) = &self.world else { return };
        let (objects, textured) = (w.scene.instances.len(), w.scene.textured);
        let hover = format!("{objects} objects read from the installed game, {textured} of them with textures. Colours that come from tint palettes are not read yet: such surfaces stay white.");
        match w.region {
            Some(r) => say(ui, GREEN, format!("World: {} m around {}, {}", r.radius, r.x, r.y), &hover),
            None => say(ui, GREEN, "World: from a file".into(), &hover),
        }
        if let Some(e) = self.view3d.texture_error() {
            say(ui, AMBER, "Some textures are missing".into(), &e);
        }
    }

    /// Take a world that finished loading, and ask for the surroundings of the
    /// open place when they are not there yet.
    fn load_world_around(&mut self, place: [f64; 3], ctx: &egui::Context) {
        if self.world_wanted {
            self.world_wanted = false;
            self.own_world_again(ctx);
        }
        if self.world_is_own {
            // One asked for before this was chosen comes too late.
            let _ = self.world_loader.poll();
            self.follow_own_world(place, ctx);
            return;
        }
        if let Some(w) = self.world_loader.poll() {
            self.say(format!("Loaded the game's own geometry: {} objects, {} with textures", w.scene.instances.len(), w.scene.textured));
            self.around.start(&w.scene, &w.source, ctx);
            self.interior = None;
            self.world = Some(w);
            self.world_placed = None;
            self.sight = None;
            self.geom.result = None;
            self.door = None;
        }
        self.around.poll();
        let loaded = self.world.as_ref().and_then(|w| w.region);
        if self.world_auto && !self.world_loader.busy() && !loaded.is_some_and(|r| r.serves(place[0], place[1])) {
            if let Some(r) = Region::around(place[0], place[1], self.settings.world_radius()) {
                if !self.world_loader.gave_up_on(r) {
                    self.world_loader.start(r, ctx);
                }
            }
        }
    }

    /// Load the world where the camera is, whatever is open.
    fn load_world_at_camera(&mut self, place: [f64; 3], ctx: &egui::Context) {
        let c = self.view3d.camera.position;
        match Region::around(place[0] + c.x as f64, place[1] + c.y as f64, self.settings.world_radius()) {
            Some(r) if self.world_loader.start(r, ctx) => self.world_auto = false,
            Some(_) => self.say_error("A part of the world is still being loaded"),
            None => self.say_error("The camera is outside the world"),
        }
    }

    fn view_3d(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let player = self.live.player().cloned();
        let marks = self.preview_marks();
        let Some(ci) = self.cur else { return };
        let selected_props = self.chosen();
        let selected_door = match self.sel {
            Sel::Door(i) => Some(i),
            _ => None,
        };
        self.view3d.gizmo = self.handles();
        let Some(place) = self.store.as_ref().and_then(|s| s.premises.get(ci)).map(|d| &d.data) else { return };
        let no_props = place.props.is_empty();
        let mut scene = scene3d::build_scene(&scene3d::SceneInput {
            place,
            lib: &self.lib,
            models: &self.models,
            selected_props: &selected_props,
            hidden: &self.group.hidden,
            selected_door,
            marks: &marks,
            player: player.as_ref(),
        });

        // The map: full tiles near the camera, the coarse overview for the
        // rest, both built off this thread.
        let pos = place.position;
        let now = Instant::now();
        let cam = self.view3d.camera.position;
        let cam_world = [pos[0] + cam.x as f64, pos[1] + cam.y as f64];
        self.map.height = scene3d::height_above_ground(cam.to_array(), self.ground.as_ref()).max(0.0) as f64;
        let mut map_changed = self.map.update(cam_world, now);
        map_changed |= self.overview.update(now);
        if map_changed {
            ctx.request_repaint();
        }
        if self.map.busy() || self.overview.busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.load_world_around(pos, &ctx);
        let detail = self.map.detail_keys();
        let mut meshes = self.overview.instances(pos, &detail);
        meshes.extend(self.map.instances(pos));
        if self.world_is_own {
            // The scan is of the game's world.
            meshes.clear();
        }
        if self.world_placed.as_ref().is_none_or(|p| p.0 != pos) {
            self.world_placed = self.world.as_ref().map(|w| {
                let mut all = w.scene.placed(pos);
                self.paint.colours.paint(&mut all);
                (pos, Arc::new(all))
            });
        }
        let world = self.world_placed.as_ref().map(|p| p.1.clone()).unwrap_or_default();
        if self.look.collision != crate::collision::Show::Only {
            meshes.extend(world.iter().cloned());
        }
        if let Some(w) = &mut self.world {
            w.collision.map_only = self.look.map_only;
            meshes.extend(w.collision.instances(self.look.stops, self.look.collision, pos));
        }
        if self.look.collision != crate::collision::Show::Off && !self.look.map_only {
            for p in self.cur.and_then(|c| self.store.as_ref()?.premises.get(c)).iter().flat_map(|d| &d.data.props) {
                if let Some(s) = self.models.get(&p.model).and_then(|m| m.collision.as_ref()) {
                    meshes.extend(s.instances(self.look.stops, self.look.collision, scene3d::prop_origin(p.offset), p.heading as f32));
                }
            }
        }
        self.paint.colours.paint(&mut scene.meshes);
        let props = if self.tool == Tool::Paint { scene.meshes.clone() } else { Vec::new() };
        scene3d::add_map(&mut scene, meshes);
        scene.stand_in_hole = self.world.as_ref().and_then(|w| w.hole(pos));
        self.inspection.apply(&mut scene);
        scene.mesh_view = self.look.view(self.geom.slope_deg);
        // Geometry inspection and door surveys look at the world's geometry
        // only: the map scan has blocks without rooms, and would be taken for
        // hollow buildings.
        if self.geom.run {
            self.geom.analyze(&world);
            self.geom.place = pos;
            self.geom.run = false;
        }
        if self.geom.place != pos {
            self.geom.result = None;
        }
        if self.geom.marker && self.geom.result.is_some() {
            scene.markers.push(scene3d::probe_marker(self.geom.probe));
        }
        if let Some(p) = self.store.as_ref().and_then(|s| s.premises.get(ci)) {
            let (lines, marks) = entrances::overlay(&p.data.transitions);
            scene.lines.extend(lines);
            scene.markers.extend(marks);
            let (lib, models) = (&self.lib, &self.models);
            scene.lines.extend(leaf::overlay(&p.data.props, &selected_props, |m| scene3d::prop_shape(lib, models, m)));
        }
        scene.lines.extend(self.site_lines());
        scene.lines.extend(self.geom.lines());
        if self.door.as_ref().is_some_and(|d| d.place != pos) {
            self.door = None;
        }
        if let Some(d) = &self.door {
            scene.lines.extend(crate::doors::overlay(&d.survey));
        }
        if let Some(i) = self.interior.and_then(|i| self.world.as_ref()?.scene.interiors.get(i)) {
            scene.lines.extend(crate::surroundings::overlay(i, pos));
        }
        let errors: Vec<String> = self.map.take_errors().into_iter().chain(self.overview.take_errors()).collect();
        if let Some(e) = errors.into_iter().next() {
            self.say_error(format!("Map: {e}"));
        }
        let ground = Arc::new(mapscan::MapGround { tiles: self.map.tiles(), overview: Some(self.overview.overview()) });
        self.ground = (!ground.is_empty()).then(|| ground.for_scene(pos));
        scene.ground = self.ground.clone();

        // A camera for a big world: faster higher up, seeing kilometres.
        let height = scene3d::height_above_ground(cam.to_array(), self.ground.as_ref());
        self.view3d.speed_scale = scene3d::speed_scale(height);
        self.view3d.camera.fit_clip(height, scene3d::VIEW_DISTANCE);
        self.view3d.style.fog = Some(scene3d::FOG);
        self.studio.dress(&mut self.view3d.style);
        self.view3d.style.lamps = self.lamps();
        self.view3d.camera.fov_y = self.studio.lens();

        // A library model dragged over the view, on the ground.
        let payload = egui::DragAndDrop::payload::<LibDrag>(&ctx);
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let last_rect = self.view3d.rect();
        if let (Some(p), Some(at)) = (&payload, pointer.filter(|p| last_rect.contains(*p))) {
            if let Some(g) = self.stand(&self.view3d.ray(at), pos) {
                let own = self.anchor(&p.0);
                scene3d::add_ghost(&mut scene, &self.lib, &self.models, &p.0, [0, 1, 2].map(|k| g[k] - own[k]));
            }
        }

        // Alt + left drag goes around the selected prop, else around the place.
        self.view3d.pivot = Some(scene.boxes.iter().find(|b| b.selected).map_or([0.0, 0.0, 1.0], |b| b.center));
        self.view3d.navigation = self.top_view.is_none() && !self.move_place && self.tool == Tool::Select;

        let seen = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let ev = ui.scope_builder(egui::UiBuilder::new().max_rect(seen), |ui| self.view3d.show(ui, &scene)).inner;
        let rect = self.view3d.rect();
        if std::mem::take(&mut self.frame_picture) | self.studio.open {
            let aspect = if self.studio.open { self.studio.aspect() } else { 1.0 };
            ui.painter().rect_stroke(snapshot::frame(rect, aspect), CornerRadius::ZERO, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
        }
        if let Some(what) = self.take_picture.take() {
            self.shoot(what, &scene);
        }
        if self.frame3d_pending {
            self.top_view = None;
            self.view3d.frame_scene(&scene3d::framing_scene(&scene));
            self.frame3d_pending = false;
            ctx.request_repaint();
        }

        // Arrow keys nudge the selection; they must not move the keyboard
        // focus away from the view.
        let (any_pressed, primary_pressed, released) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.primary_pressed(), i.pointer.any_released()));
        let in_view = pointer.is_some_and(|p| rect.contains(p));
        if any_pressed && in_view {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                if ctx.read_response(id).is_some_and(|r| r.rect == rect) {
                    self.view3d_focus = Some(id);
                }
            }
        }
        if let Some(id) = self.view3d_focus {
            let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
            ctx.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        }

        // Keys of the view: T toggles the top view, Esc cancels "Move place here".
        let view_focused = self.view3d_focus.is_some() && ctx.memory(|m| m.focused()) == self.view3d_focus;
        if view_focused && !ctx.text_edit_focused() && self.dialog.is_none() {
            let (t, esc, mods) = ctx.input(|i| (i.key_pressed(Key::T), i.key_pressed(Key::Escape), i.modifiers.any()));
            if t && !mods {
                self.toggle_top_view();
            }
            if esc && self.tool != Tool::Select {
                self.tool = Tool::Select;
            }
            if esc && self.move_place {
                self.move_place = false;
                self.say("Move place: cancelled");
            }
        }

        // Selecting: a press on a prop selects it at once, so it can be
        // dragged straight away; a click on nothing clears the selection.
        // "Move place here" and the top view use the click on the ground.
        let free: Vec<bool> = (0..self.cur_doc().map_or(0, |d| d.data.props.len())).map(|i| self.can_click(i)).collect();
        let is_prop = |id: u64| id != scene3d::GHOST_ID && free.get(id as usize) == Some(&true);
        let (alt, also, fine) = ctx.input(|i| (i.modifiers.alt, i.modifiers.command, i.modifiers.shift));
        if let Some(g) = ev.grip {
            self.follow_handle(g, fine);
        }
        if primary_pressed && in_view && !self.move_place && self.tool == Tool::Select && !(alt && self.view3d.navigation) {
            if let Some(i) = ev.hovered.filter(|id| is_prop(*id)).map(|id| id as usize) {
                // One of several already chosen may be the start of a drag.
                if also {
                    self.choose_also(i);
                } else if !self.chosen().contains(&i) {
                    self.choose(&[i]);
                }
            }
        }
        if let Some(c) = ev.clicked {
            let hit = pointer.and_then(|at| self.stand(&self.view3d.ray(at), pos));
            if self.move_place {
                match hit {
                    Some(h) => self.move_place_to(ci, h),
                    None => self.say_error("Click on the ground to move the place there"),
                }
            } else if let Tool::Spot(n, spot) = self.tool {
                self.place_spot(n, spot, hit);
            } else if self.tool == Tool::Paint {
                if let Some(at) = pointer {
                    let seen: Vec<_> = props.iter().chain(world.iter()).cloned().collect();
                    self.choose_surface(&seen, &self.view3d.ray(at));
                }
            } else if self.tool != Tool::Select {
                if let Some(at) = pointer {
                    self.use_tool(&world, self.view3d.ray(at), pos);
                }
            } else if self.top_view.is_some() && c == Click::Empty && hit.is_some() {
                let (p, heading, pitch) = scene3d::arrive_at(hit.unwrap_or_default());
                self.top_view = None;
                let cam = &mut self.view3d.camera;
                cam.position = p.into();
                cam.heading = heading;
                cam.pitch = pitch;
            } else if !also {
                match c {
                    Click::Box(id) if is_prop(id) => self.choose(&[id as usize]),
                    _ => self.sel = Sel::None,
                }
            }
        }

        // Moving: one undo step per drag, recorded once it ends.
        if let Some(d) = ev.drag.filter(|d| is_prop(d.id)) {
            let i = d.id as usize;
            if let Some(doc) = self.store.as_mut().and_then(|s| s.premises.get_mut(ci)) {
                match d.phase {
                    DragPhase::Started => {
                        doc.commit();
                        self.drag3d = Some(i);
                    }
                    DragPhase::Moved | DragPhase::Finished => {
                        let mut by = [0.0; 3];
                        if let Some(p) = doc.data.props.get_mut(i) {
                            let shape = scene3d::prop_shape(&self.lib, &self.models, &p.model);
                            let old = p.offset;
                            p.offset = scene3d::drag_to_offset(p.offset, shape.shift(p.heading as f32), d.center);
                            by = [0, 1, 2].map(|k| p.offset[k] - old[k]);
                        }
                        self.drag_along(i, by);
                        if d.phase == DragPhase::Finished {
                            self.drag3d = None;
                        }
                    }
                }
            }
        }
        if self.drag3d.is_some() && !self.view3d.is_dragging() {
            self.drag3d = None;
        }

        // Dropping a library model: where the mouse ray meets the ground.
        if released && in_view {
            if let Some(p) = egui::DragAndDrop::take_payload::<LibDrag>(&ctx) {
                match pointer.and_then(|at| self.stand(&self.view3d.ray(at), pos)) {
                    Some(g) => self.add_prop_standing(&p.0, g),
                    None => self.say_error("Drop it on the ground, below the horizon"),
                }
            }
        }

        // ---- over the picture
        let painter = ui.painter_at(rect);
        if no_props && payload.is_none() {
            painter.text(
                rect.center() + Vec2::new(0.0, 40.0),
                Align2::CENTER_CENTER,
                "Add props from the library on the right",
                FontId::proportional(14.0),
                WEAK,
            );
        }
        // The hovered prop's label, and what the game says about it.
        let hovered = ev.hovered.filter(|id| is_prop(*id) && self.drag3d.is_none());
        let prop = hovered.and_then(|id| self.store.as_ref()?.premises.get(ci)?.data.props.get(id as usize));
        if let (Some(pr), Some(at)) = (prop, pointer.filter(|p| rect.contains(*p))) {
            let mut lines = vec![if pr.label.is_empty() { pr.model.clone() } else { pr.label.clone() }];
            if !pr.label.is_empty() {
                lines.push(pr.model.clone());
            }
            if let Some(r) = marks.get(&pr.key) {
                match r.state {
                    PropState::Failed if r.error.is_empty() => lines.push("In the game: failed".into()),
                    PropState::Failed => lines.push(format!("In the game: failed - {}", r.error)),
                    PropState::Loading => lines.push("In the game: still loading".into()),
                    _ => {}
                }
            }
            let galley = painter.layout_no_wrap(lines.join("\n"), FontId::proportional(12.5), Color32::from_rgb(232, 236, 242));
            let size = galley.size();
            let mut pos = at + Vec2::new(16.0, 18.0);
            pos.x = pos.x.min(rect.right() - size.x - 6.0).max(rect.left() + 6.0);
            pos.y = pos.y.min(rect.bottom() - size.y - 6.0).max(rect.top() + 6.0);
            let bg = Rect::from_min_size(pos, size).expand(4.0);
            painter.rect_filled(bg, CornerRadius::same(4), Color32::from_rgba_premultiplied(15, 17, 20, 225));
            painter.galley(pos, galley, Color32::WHITE);
        }
        if self.drag3d.is_some() || (payload.is_some() && in_view) {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if (self.move_place || self.top_view.is_some() || self.tool != Tool::Select) && in_view {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let banner = if self.move_place {
            Some("Click the ground where the place should be   (Esc: cancel)")
        } else if self.tool == Tool::Door {
            Some("Click a door or a wall to see what it is and what is behind it   (Esc: done)")
        } else if self.tool == Tool::Probe {
            Some("Click a floor or the ground: the probe goes 1.2 m above it   (Esc: cancel)")
        } else if self.tool == Tool::Paint {
            Some("Click a surface to give it a colour   (Esc: done)")
        } else if let Tool::Spot(_, spot) = self.tool {
            Some(spot.banner())
        } else if self.top_view.is_some() {
            Some("Top view: click the ground to go there   W/S: lower/higher   T: back")
        } else {
            None
        };
        if let Some(b) = banner {
            let galley = painter.layout_no_wrap(b.to_owned(), FontId::proportional(13.0), Color32::from_rgb(240, 242, 246));
            let at = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.top() + 10.0);
            painter.rect_filled(Rect::from_min_size(at, galley.size()).expand(6.0), CornerRadius::same(5), Color32::from_rgba_premultiplied(15, 17, 20, 210));
            painter.galley(at, galley, Color32::WHITE);
        }
    }

    /// A click in the 3D view with a tool in hand. `world` is the world's
    /// geometry in the scene of the place at `place`.
    fn use_tool(&mut self, world: &[vodka_view3d::MeshInstance], ray: vodka_view3d::Ray, place: [f64; 3]) {
        match self.tool {
            Tool::Select | Tool::Paint | Tool::Spot(..) => {}
            Tool::Door => match crate::doors::inspect(world, &ray) {
                Ok((survey, at)) => {
                    let source = self.world.as_ref().map_or("", |w| w.source.as_str());
                    let record = crate::doors::Record::of(&survey, source, crate::doors::position(place, &survey, at));
                    self.door = Some(DoorLook { survey, record, place });
                }
                Err(e) => self.say_error(e),
            },
            Tool::Probe => {
                let hit = vodka_view3d::Bvh::build(world).cast(&ray, 0.0, 5000.0).map(|h| h.point.to_array());
                match hit.or_else(|| scene3d::ground_hit(&ray, self.ground.as_ref())) {
                    Some(p) => {
                        self.geom.probe = [p[0], p[1], p[2] + 1.2];
                        self.geom.run = true;
                        self.tool = Tool::Select;
                    }
                    None => self.say_error("Nothing there to put the probe above"),
                }
            }
        }
    }

    /// "View": how the meshes in the 3D view are looked at.
    fn look_menu(&mut self, ui: &mut Ui) {
        let nothing = Default::default();
        let (l, solid) = (&mut self.look, self.world.as_ref().map_or(&nothing, |w| &w.collision));
        let title = if l.is_plain() { "View" } else { "View *" };
        let button = egui::containers::menu::MenuButton::new(title)
            .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside));
        let mut paint = false;
        button.ui(ui, |ui| {
            use vodka_view3d::Wires;
            ui.horizontal(|ui| {
                ui.checkbox(&mut l.xray, "X-ray");
                ui.add_enabled(l.xray, egui::Slider::new(&mut l.opacity, 0.05..=0.9).show_value(false));
            });
            ui.horizontal(|ui| {
                ui.label("Wires");
                for (w, name) in [(Wires::Off, "off"), (Wires::Over, "over"), (Wires::Only, "only")] {
                    ui.selectable_value(&mut l.wires, w, name);
                }
            });
            ui.separator();
            ui.checkbox(&mut l.hide_walls, "Hide walls");
            ui.checkbox(&mut l.hide_floors, "Hide floors and roofs").on_hover_text("Everything that faces up, the ground too");
            ui.checkbox(&mut l.hide_ceilings, "Hide ceilings").on_hover_text("Everything that faces down");
            ui.checkbox(&mut l.walkable, "Show where one can walk").on_hover_text("Green: not steeper than the walk slope in \"Geometry inspection\"");
            ui.separator();
            ui.add_enabled_ui(!solid.is_empty(), |ui| {
                use crate::collision::{Show, Stops, LEGEND};
                ui.horizontal(|ui| {
                    ui.label("Collision")
                        .on_hover_text("What is solid in the game, whatever it looks like")
                        .on_disabled_hover_text("No collision is loaded here");
                    for (s, name) in [(Show::Off, "hidden"), (Show::Over, "on top"), (Show::Only, "alone")] {
                        ui.selectable_value(&mut l.collision, s, name);
                    }
                });
                if l.collision == Show::Off {
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label("that stops");
                    for (s, name) in Stops::EACH {
                        ui.selectable_value(&mut l.stops, s, name);
                    }
                });
                if solid.has_things() {
                    let mut things = !l.map_only;
                    ui.checkbox(&mut things, "also of objects")
                        .on_hover_text("Furniture, lamps, stalls, fences: what stands on the map instead of being part of it");
                    l.map_only = !things;
                }
                for (n, (color, says)) in LEGEND.iter().enumerate() {
                    if solid.has(l.stops, n) {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2.0, *color);
                            ui.label(egui::RichText::new(*says).color(WEAK).small());
                        });
                    }
                }
            });
            ui.separator();
            ui.checkbox(&mut l.one_storey, "One storey only");
            ui.add_enabled_ui(l.one_storey, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut l.floor).speed(0.05).fixed_decimals(1).prefix("floor at ").suffix(" m"));
                    ui.add(egui::DragValue::new(&mut l.storey_height).speed(0.05).range(0.5..=50.0).fixed_decimals(1).prefix("height ").suffix(" m"));
                });
                ui.horizontal(|ui| {
                    if ui.button("Storey up").clicked() {
                        l.floor += l.storey_height;
                    }
                    if ui.button("Storey down").clicked() {
                        l.floor -= l.storey_height;
                    }
                });
            });
            ui.separator();
            if ui.button("Colour a surface...").on_hover_text("White surfaces are those whose colour is not known").clicked() {
                paint = true;
                ui.close();
            }
            if ui.button("Back to normal").clicked() {
                *l = Default::default();
            }
            ui.label(egui::RichText::new("For looking only: nothing here is exported").color(WEAK).small());
        });
        if paint {
            self.toggle_paint();
        }
    }

    /// "Doors and rooms": what one can go into here. Returns what was chosen.
    fn around_menu(&mut self, ui: &mut Ui, place: Option<[f64; 3]>) -> Option<GoIn> {
        let Some(w) = &self.world else {
            ui.add_enabled(false, egui::Button::new("Doors and rooms")).on_disabled_hover_text("The world around the place is not loaded");
            return None;
        };
        if !self.around.busy() && !self.around.done {
            self.around.start(&w.scene, &w.source, ui.ctx());
        }
        let mut go = None;
        let button = egui::containers::menu::MenuButton::new("Doors and rooms")
            .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside));
        button.ui(ui, |ui| {
            ui.set_min_width(430.0);
            let far = |at: [f64; 3]| place.map_or(0.0, |p| (p[0] - at[0]).hypot(p[1] - at[1]));
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                ui.strong(format!("Interiors of the game: {}", w.scene.interiors.len()));
                for (n, i) in w.scene.interiors.iter().enumerate() {
                    let text = format!("Interior {}: {}", n + 1, crate::surroundings::describe(i));
                    let hover = format!("{} parts stand in it. Click to look inside; blue: rooms, green: ways in, yellow: between rooms.", i.holds.len());
                    if ui.selectable_label(self.interior == Some(n), text).on_hover_text(hover).clicked() {
                        go = Some(GoIn::Interior(n));
                    }
                }
                if self.interior.is_some() && ui.small_button("Hide the rooms").clicked() {
                    go = Some(GoIn::Nothing);
                }
                ui.separator();
                if self.around.busy() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Measuring the doors…");
                    });
                    return;
                }
                ui.strong(format!("Doors that are objects of their own: {}", self.around.doors.len()));
                let mut list: Vec<usize> = (0..self.around.doors.len()).collect();
                list.sort_by(|a, b| far(self.around.doors[*a].at).total_cmp(&far(self.around.doors[*b].at)));
                for (k, n) in list.into_iter().enumerate() {
                    let d = &self.around.doors[n];
                    let size = d.record.size.map_or(String::new(), |[w, h]| format!("{w:.2} x {h:.2} m  ·  "));
                    let text = format!("Door {}, {:.0} m away: {size}{}", k + 1, far(d.at), crate::doors::space_label(d.record.space));
                    let text = egui::RichText::new(text).color(crate::doors::space_color(d.record.space));
                    if ui.selectable_label(false, text).on_hover_text(d.record.facts().join("\n")).clicked() {
                        go = Some(GoIn::Door(n));
                    }
                }
                ui.label(egui::RichText::new("A door that is part of a wall's mesh is not listed: find it with \"Inspect door\".").color(WEAK).small());
            });
        });
        go
    }

    /// Put the camera in front of a door, or into an interior.
    fn go_in(&mut self, what: GoIn) {
        let Some(place) = self.cur.and_then(|i| self.store.as_ref()?.premises.get(i)).map(|d| d.data.position) else { return };
        let Some(world) = &self.world else { return };
        match what {
            GoIn::Nothing => self.interior = None,
            GoIn::Door(n) => {
                let Some(d) = self.around.doors.get(n) else { return };
                let at = scene3d::world_to_scene(place, d.at);
                let survey = vodka_view3d::doorway::survey_instances(&world.scene.placed(place), at, d.heading, Default::default());
                let record = crate::doors::Record::of(&survey, &world.source, crate::doors::position(place, &survey, at));
                let from = vodka_view3d::Vec3::from(at) + vodka_view3d::math::heading_forward(d.heading) * 3.0 + vodka_view3d::Vec3::Z * 0.5;
                self.view3d.camera.look_from(from, d.heading + 180.0);
                self.door = Some(DoorLook { survey, record, place });
            }
            GoIn::Interior(n) => {
                let Some(i) = world.scene.interiors.get(n) else { return };
                self.interior = Some(n);
                let Some(r) = crate::surroundings::main_room(i) else { return };
                // From a corner, at the height of the eyes, across the room.
                let (w, d) = (r.hi[0] - r.lo[0], r.hi[1] - r.lo[1]);
                let eye = [r.lo[0] + w * 0.2, r.lo[1] + d * 0.2, r.lo[2] + (r.hi[2] - r.lo[2]).min(3.4) * 0.5];
                let from = scene3d::world_to_scene(place, eye.map(|v| v as f64));
                self.view3d.camera.look_from(from.into(), (-w).atan2(d).to_degrees());
            }
        }
        self.top_view = None;
    }

    /// What was found at the door clicked with "Inspect door".
    fn door_look_ui(&mut self, ui: &mut Ui) {
        let Some(d) = &self.door else { return };
        let mut add = false;
        let mut close = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(crate::doors::form_label(d.record.form));
                ui.label("·");
                ui.colored_label(crate::doors::space_color(d.record.space), crate::doors::space_label(d.record.space));
                let known = d.record.form != vodka_view3d::doorway::Form::NoData;
                if ui.add_enabled(self.cur.is_some() && known, egui::Button::new("Add to this property")).clicked() {
                    add = true;
                }
                if ui.small_button("Close").clicked() {
                    close = true;
                }
            });
            ui.small(d.record.facts().join("  ·  "));
            ui.horizontal_wrapped(|ui| {
                for plan in crate::doors::Plan::ALL.into_iter().skip(1) {
                    offer_label(ui, plan, &crate::doors::offer(plan, Some(&d.record), &self.caps));
                }
            });
        });
        if close {
            self.door = None;
        } else if add {
            self.add_inspected_door();
        }
    }

    /// The inspected door becomes a door of the property, with its measurements.
    fn add_inspected_door(&mut self) {
        let (Some(i), Some(look)) = (self.cur, &self.door) else { return };
        let Some(doc) = self.store.as_mut().and_then(|s| s.premises.get_mut(i)) else { return };
        doc.commit();
        let place = doc.data.position;
        let door = crate::doors::door_of(&look.record, look.survey.heading, place, &format!("Door {}", doc.data.doors.len() + 1));
        doc.data.doors.push(door);
        doc.commit();
        self.sel = Sel::Door(doc.data.doors.len() - 1);
        self.tool = Tool::Select;
        self.say("Added the door to the property; choose what to do with it under \"Doors\" on the right");
    }

    // -----------------------------------------------------------------------
    // Centre: the plan

    fn canvas(&mut self, ui: &mut Ui) {
        let player = self.live.player().cloned();
        let marks = self.preview_marks();
        let Some(ci) = self.cur else { return };
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        self.canvas = rect;
        if self.fit_pending {
            self.fit_view(rect.size());
            self.fit_pending = false;
        }
        let sc = [rect.center().x as f64, rect.center().y as f64];
        let shift = ui.input(|i| i.modifiers.shift);
        let hover = resp.hover_pos();

        // Zoom (wheel, to the cursor) and pan (middle or right drag).
        if let Some(hp) = hover {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let mut factor = 1.0f64;
            if scroll != 0.0 {
                factor *= (scroll as f64 * 0.0025).exp();
            }
            if zoom != 1.0 {
                factor *= zoom as f64;
            }
            if factor != 1.0 {
                self.view.zoom_at(factor, [hp.x as f64, hp.y as f64], sc);
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            let d = resp.drag_delta();
            self.view.pan_by_screen([d.x as f64, d.y as f64]);
        }
        let view = self.view;
        let to_s = |w: [f64; 2]| {
            let s = view.to_screen(w, sc);
            Pos2::new(s[0] as f32, s[1] as f32)
        };
        let to_w = |p: Pos2| view.to_world([p.x as f64, p.y as f64], sc);

        // Select and move with the left button.
        // The footprint of a prop: its middle and size, metres from the position.
        let (lib, models) = (&self.lib, &self.models);
        let footprint = |model: &str, at: [f64; 2], heading: f64| {
            let s = scene3d::prop_shape(lib, models, model);
            let shift = s.shift(heading as f32);
            ([at[0] + shift[0] as f64, at[1] + shift[1] as f64], [s.size[0] as f64, s.size[1] as f64])
        };
        let free: Vec<bool> = (0..self.store.as_ref().and_then(|s| s.premises.get(ci)).map_or(0, |d| d.data.props.len())).map(|i| self.can_click(i)).collect();
        let (chosen, loose) = (self.chosen(), self.loose());
        let also = ui.input(|i| i.modifiers.command);
        let mut toggle = None;
        let mut framed = None;
        let hit = |data: &Premises, p: Pos2| -> Sel {
            for (i, d) in data.doors.iter().enumerate().rev() {
                if to_s([d.offset[0], d.offset[1]]).distance(p) <= 9.0 {
                    return Sel::Door(i);
                }
            }
            let w = to_w(p);
            let min = 10.0 / view.scale;
            for (i, pr) in data.props.iter().enumerate().rev().filter(|(i, _)| free.get(*i) == Some(&true)) {
                let (middle, size) = footprint(&pr.model, [pr.offset[0], pr.offset[1]], pr.heading);
                let size = [size[0].max(min), size[1].max(min)];
                if geom::point_in_rotated_rect(w, middle, size, pr.heading) {
                    return Sel::Prop(i);
                }
            }
            Sel::None
        };
        let (site_at, site_room) = (self.site_at(), self.site_room());
        let pressed = ui.input(|i| i.pointer.press_origin());
        let mine = site_at.is_none_or(|at| !self.site.drag(at, &resp, pressed, &to_s, &to_w));
        let Some(store) = self.store.as_mut() else { return };
        let doc = &mut store.premises[ci];

        if mine && resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(origin) = pressed {
                let h = hit(&doc.data, origin);
                // One of several chosen takes the others along; a drag that begins
                // on nothing draws a frame.
                if !matches!(h, Sel::Prop(i) if chosen.contains(&i)) {
                    self.sel = h;
                    self.group.frame = (h == Sel::None).then(|| to_w(origin));
                }
                self.drag = offset_of(&mut doc.data, h).map(|o| {
                    let w = to_w(origin);
                    Drag { what: h, grab: [w[0] - o[0], w[1] - o[1]] }
                });
            }
        }
        if resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(p) = resp.interact_pointer_pos() {
                toggle = Some(hit(&doc.data, p));
            }
        }
        if let (Some(drag), true) = (&self.drag, resp.dragged_by(egui::PointerButton::Primary)) {
            if let Some(p) = resp.interact_pointer_pos() {
                let w = to_w(p);
                let mut nx = w[0] - drag.grab[0];
                let mut ny = w[1] - drag.grab[1];
                if !shift {
                    nx = geom::snap(nx, 0.1);
                    ny = geom::snap(ny, 0.1);
                } else {
                    nx = geom::snap(nx, 0.01);
                    ny = geom::snap(ny, 0.01);
                }
                if let Some(o) = offset_of(&mut doc.data, drag.what) {
                    let by = [nx - o[0], ny - o[1], 0.0];
                    (o[0], o[1]) = (nx, ny);
                    if let Sel::Prop(i) = drag.what {
                        let with: Vec<usize> = loose.iter().copied().filter(|k| *k != i && loose.contains(&i)).collect();
                        crate::arrange::shift(&mut doc.data.props, &with, by);
                    }
                }
            }
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
            if let (Some(a), Some(p)) = (self.group.frame.take(), resp.interact_pointer_pos().filter(|_| resp.drag_stopped())) {
                framed = Some((a, to_w(p)));
            }
        }

        // A library item dropped onto the plan.
        let drop = resp.dnd_release_payload::<LibDrag>();
        let hovering_drag = resp.dnd_hover_payload::<LibDrag>();

        // ---- painting
        painter.rect_filled(rect, CornerRadius::ZERO, CANVAS_BG);
        let top_left = to_w(rect.left_top());
        let bottom_right = to_w(rect.right_bottom());
        let step = geom::grid_step(view.scale);
        let minor = Color32::from_white_alpha(9);
        let major = Color32::from_white_alpha(24);
        let mut x = (top_left[0] / step).floor() * step;
        while x <= bottom_right[0] {
            let k = (x / step).round() as i64;
            let c = if k % 5 == 0 { major } else { minor };
            let sx = to_s([x, 0.0]).x;
            painter.line_segment([Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())], Stroke::new(1.0, c));
            x += step;
        }
        let mut y = (bottom_right[1] / step).floor() * step;
        while y <= top_left[1] {
            let k = (y / step).round() as i64;
            let c = if k % 5 == 0 { major } else { minor };
            let sy = to_s([0.0, y]).y;
            painter.line_segment([Pos2::new(rect.left(), sy), Pos2::new(rect.right(), sy)], Stroke::new(1.0, c));
            y += step;
        }
        // Axes through the position.
        let axis = Stroke::new(1.0, Color32::from_rgba_unmultiplied(86, 186, 172, 60));
        let o = to_s([0.0, 0.0]);
        painter.line_segment([Pos2::new(o.x, rect.top()), Pos2::new(o.x, rect.bottom())], axis);
        painter.line_segment([Pos2::new(rect.left(), o.y), Pos2::new(rect.right(), o.y)], axis);
        // The 60 m limit.
        painter.add(Shape::circle_stroke(o, (60.0 * view.scale) as f32, Stroke::new(1.0, Color32::from_rgba_unmultiplied(226, 170, 80, 50))));

        let data = &doc.data;
        let font = FontId::proportional(12.0);
        for (i, pr) in data.props.iter().enumerate().filter(|(_, p)| !self.group.hidden.contains(&p.key)) {
            let entry = self.lib.find(&pr.model);
            let (middle, size) = footprint(&pr.model, [pr.offset[0], pr.offset[1]], pr.heading);
            let corners = geom::rect_corners(middle, size, pr.heading);
            let pts: Vec<Pos2> = corners.iter().map(|c| to_s(*c)).collect();
            let selected = chosen.contains(&i);
            let ok = entry.map(|e| e.tried).unwrap_or(false);
            let game = marks.get(&pr.key).map(|r| &r.state);
            let (fill, stroke) = if selected {
                (Color32::from_rgba_premultiplied(40, 96, 90, 190), Stroke::new(2.0, ACCENT))
            } else if game == Some(&PropState::Failed) {
                (Color32::from_rgba_premultiplied(90, 34, 30, 170), Stroke::new(1.5, RED))
            } else if ok {
                (PROP_FILL, Stroke::new(1.0, PROP_STROKE))
            } else {
                (Color32::from_rgba_premultiplied(80, 60, 30, 150), Stroke::new(1.0, AMBER))
            };
            painter.add(Shape::convex_polygon(pts.clone(), fill, stroke));
            // A tick on the front edge shows the heading.
            let front = geom::rotate([0.0, size[1] / 2.0], pr.heading);
            let c = to_s(middle);
            let f = to_s([middle[0] + front[0], middle[1] + front[1]]);
            painter.line_segment([c.lerp(f, 0.6), f], Stroke::new(1.5, stroke.color));
            // The live preview's report: a badge on the top right corner.
            let badge = match game {
                Some(PropState::Failed) => Some(("!", RED)),
                Some(PropState::Loading) => Some(("...", AMBER)),
                _ => None,
            };
            if let Some((t, bc)) = badge {
                let corner = pts.iter().fold(Pos2::new(f32::NEG_INFINITY, f32::INFINITY), |a, p| Pos2::new(a.x.max(p.x), a.y.min(p.y)));
                painter.circle(corner, 7.5, bc, Stroke::new(1.0, Color32::BLACK));
                painter.text(corner, Align2::CENTER_CENTER, t, FontId::proportional(11.0), Color32::BLACK);
            }
            let label = if pr.label.is_empty() { pr.model.as_str() } else { pr.label.as_str() };
            let box_w = (size[0].min(size[1]) * view.scale) as f32;
            if selected || box_w > 34.0 {
                let galley = painter.layout_no_wrap(label.to_string(), font.clone(), Color32::from_rgb(225, 230, 236));
                let pos = if selected && galley.size().x > (size[0] * view.scale) as f32 {
                    let top = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                    Pos2::new(c.x - galley.size().x / 2.0, top - galley.size().y - 3.0)
                } else {
                    c - galley.size() / 2.0
                };
                if selected || galley.size().x < (size[0] * view.scale) as f32 * 1.6 {
                    let bg = Rect::from_min_size(pos, galley.size()).expand(2.0);
                    painter.rect_filled(bg, CornerRadius::same(3), Color32::from_rgba_premultiplied(15, 17, 20, 170));
                    painter.galley(pos, galley, Color32::WHITE);
                }
            }
        }

        for (i, pr) in data.props.iter().enumerate().filter(|(_, p)| !self.group.hidden.contains(&p.key)) {
            if let Some(s) = &pr.swing {
                leaf::plan(&painter, pr, s, &scene3d::prop_shape(lib, models, &pr.model), chosen.contains(&i), to_s);
            }
        }

        // Doors.
        for (i, d) in data.doors.iter().enumerate() {
            let c = to_s([d.offset[0], d.offset[1]]);
            let r = 7.0;
            let pts = vec![c + Vec2::new(0.0, -r), c + Vec2::new(r, 0.0), c + Vec2::new(0.0, r), c + Vec2::new(-r, 0.0)];
            let selected = self.sel == Sel::Door(i);
            let fill = if d.locked { DOOR } else { Color32::from_rgba_premultiplied(60, 40, 25, 200) };
            painter.add(Shape::convex_polygon(pts, fill, Stroke::new(if selected { 2.5 } else { 1.5 }, if selected { Color32::WHITE } else { DOOR })));
            painter.text(c + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, &d.label, FontId::proportional(11.5), DOOR);
        }

        entrances::plan(&painter, &data.transitions, view.scale, to_s);
        if let Some(at) = site_at {
            self.site.draw(at, site_room, &painter, hover, &to_s);
        }

        // The place's position.
        painter.circle_stroke(o, 6.0, Stroke::new(2.0, ACCENT));
        painter.line_segment([o + Vec2::new(-11.0, 0.0), o + Vec2::new(11.0, 0.0)], Stroke::new(1.0, ACCENT));
        painter.line_segment([o + Vec2::new(0.0, -11.0), o + Vec2::new(0.0, 11.0)], Stroke::new(1.0, ACCENT));
        painter.text(o + Vec2::new(9.0, 9.0), Align2::LEFT_TOP, "position", FontId::proportional(11.0), ACCENT);

        // The player from live.json.
        let mut player_local = None;
        if let Some(pl) = &player {
            let local = [pl.position[0] - data.position[0], pl.position[1] - data.position[1]];
            player_local = Some(local);
            let c = to_s(local);
            let dir = geom::rotate([0.0, 1.0], pl.heading);
            let fwd = Vec2::new(dir[0] as f32, -dir[1] as f32);
            let side = Vec2::new(-fwd.y, fwd.x);
            let tri = vec![c + fwd * 11.0, c - fwd * 7.0 + side * 7.0, c - fwd * 7.0 - side * 7.0];
            painter.add(Shape::convex_polygon(tri, GREEN, Stroke::new(1.0, Color32::BLACK)));
            painter.text(c + Vec2::new(12.0, -12.0), Align2::LEFT_BOTTOM, "player", FontId::proportional(11.5), GREEN);
        }

        if let (Some(a), Some(p)) = (self.group.frame, resp.interact_pointer_pos()) {
            let r = Rect::from_two_pos(to_s(a), p);
            painter.rect(r, CornerRadius::ZERO, Color32::from_rgba_premultiplied(20, 48, 45, 60), Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
        }

        // A library item being dragged over the plan.
        // While something else is dragged the plan is not "hovered", so use
        // the raw pointer position.
        let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|p| rect.contains(*p));
        if let (Some(payload), Some(hp)) = (&hovering_drag, pointer) {
            let (middle, size) = footprint(&payload.0, to_w(hp), 0.0);
            let pts: Vec<Pos2> = geom::rect_corners(middle, size, 0.0).iter().map(|c| to_s(*c)).collect();
            painter.add(Shape::convex_polygon(pts, Color32::from_rgba_premultiplied(40, 96, 90, 120), Stroke::new(1.0, ACCENT)));
        }

        // North arrow and legend.
        let n = Pos2::new(rect.right() - 26.0, rect.top() + 40.0);
        painter.arrow(n + Vec2::new(0.0, 14.0), Vec2::new(0.0, -26.0), Stroke::new(2.0, WEAK));
        painter.text(n + Vec2::new(0.0, -16.0), Align2::CENTER_BOTTOM, "N", FontId::proportional(13.0), WEAK);
        let legend = format!(
            "Plan view, north up.  Grid {} m, bold every {} m.{}",
            step,
            step * 5.0,
            if data.props.iter().all(|p| self.models.shape(&p.model).is_some()) { "" } else { "  Some prop sizes are approximate." }
        );
        painter.text(rect.left_top() + Vec2::new(10.0, 8.0), Align2::LEFT_TOP, legend, FontId::proportional(11.5), WEAK);
        if let Some(hp) = hover {
            let w = to_w(hp);
            let ruler =
                format!("Cursor: {:+.2}, {:+.2} m from the position   world x {:.2}, y {:.2}", w[0], w[1], data.position[0] + w[0], data.position[1] + w[1]);
            painter.text(rect.left_bottom() + Vec2::new(10.0, -8.0), Align2::LEFT_BOTTOM, ruler, FontId::monospace(12.0), Color32::from_rgb(200, 206, 214));
        }
        // What the live preview says about the prop under the cursor.
        let mut game_tip = None;
        if let Some(hp) = hover {
            if let Sel::Prop(i) = hit(data, hp) {
                if let Some(r) = data.props.get(i).and_then(|p| marks.get(&p.key)) {
                    game_tip = match r.state {
                        PropState::Failed if r.error.is_empty() => Some("In the game: failed".to_string()),
                        PropState::Failed => Some(format!("In the game: failed - {}", r.error)),
                        PropState::Loading => Some("In the game: still loading".to_string()),
                        _ => None,
                    };
                }
            }
        }
        if data.props.is_empty() && hovering_drag.is_none() {
            painter.text(
                rect.center() + Vec2::new(0.0, 40.0),
                Align2::CENTER_CENTER,
                "Add props from the library on the right",
                FontId::proportional(14.0),
                WEAK,
            );
        }
        painter.text(
            rect.right_bottom() + Vec2::new(-10.0, -8.0),
            Align2::RIGHT_BOTTOM,
            "drag: move (Shift: no snap)   drag on nothing: choose several   wheel: zoom   right/middle drag: pan   R: rotate   Del: delete   F: fit",
            FontId::proportional(11.0),
            WEAK,
        );

        // Buttons over the plan.
        let bar = Rect::from_min_size(Pos2::new(rect.right() - 230.0, rect.top() + 70.0), Vec2::new(220.0, 26.0));
        let mut fit = false;
        let mut go_player = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::right_to_left(Align::Center)), |ui| {
            if ui.button("Fit").on_hover_text("Show the whole place (F)").clicked() {
                fit = true;
            }
            if player_local.is_some() && ui.button("Go to player").clicked() {
                go_player = true;
            }
        });

        // Those whose middle is in the frame; with Ctrl beside those chosen before.
        if let Some((a, b)) = framed {
            let within = |v: f64, k: usize| v >= a[k].min(b[k]) && v <= a[k].max(b[k]);
            let inside = data.props.iter().enumerate().filter(|(i, p)| {
                let (m, _) = footprint(&p.model, [p.offset[0], p.offset[1]], p.heading);
                free.get(*i) == Some(&true) && within(m[0], 0) && within(m[1], 1) && !(also && chosen.contains(i))
            });
            let inside: Vec<usize> = inside.map(|(i, _)| i).collect();
            let mut all = if also { chosen } else { Vec::new() };
            all.extend(inside);
            self.choose(&all);
        } else if let Some(h) = toggle {
            match h {
                Sel::Prop(i) if also => self.choose_also(i),
                Sel::None if also => {}
                h => self.choose_one(h),
            }
        }
        if let Some(payload) = drop {
            if let Some(hp) = pointer {
                let w = to_w(hp);
                self.add_prop(&payload.0, w);
            }
        }
        if fit {
            self.fit_pending = true;
        }
        if go_player {
            if let Some(l) = player_local {
                self.view.center = l;
            }
        }
        if self.drag.is_some() || hovering_drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(t) = game_tip {
            if self.drag.is_none() {
                resp.on_hover_text_at_pointer(t);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let mut keep = true;
        let id = egui::Id::unique("dialog");
        let resp = egui::Modal::new(id).show(ctx, |ui| {
            ui.set_max_width(if matches!(dialog, Dialog::Capabilities { .. }) { 780.0 } else { 460.0 });
            match &mut dialog {
                Dialog::Capabilities { filter } => {
                    ui.heading("What the mod can do in the game");
                    let mut about = format!("Version {} of the mod, table of {}.", self.caps.runtime, self.caps.updated);
                    if let Some(note) = &self.caps_note {
                        about.push(' ');
                        about.push_str(note);
                    }
                    ui.label(egui::RichText::new(about).color(WEAK).small());
                    ui.horizontal(|ui| {
                        ui.label("Find");
                        ui.text_edit_singleline(filter);
                        if ui.button("Close").clicked() {
                            keep = false;
                        }
                    });
                    ui.add_space(4.0);
                    let needle = filter.trim().to_lowercase();
                    egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                        ui.set_min_width(740.0);
                        for area in self.caps.areas() {
                            let rows: Vec<_> = self
                                .caps
                                .list
                                .iter()
                                .filter(|c| c.area == area)
                                .filter(|c| {
                                    needle.is_empty()
                                        || [&c.id, &c.title, &c.note, &c.evidence].iter().any(|t| t.to_lowercase().contains(&needle))
                                        || c.status.name().contains(&needle)
                                })
                                .collect();
                            if rows.is_empty() {
                                continue;
                            }
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(area.to_uppercase()).strong().small());
                            for c in rows {
                                let color = match c.status {
                                    Status::Verified => GREEN,
                                    Status::Experimental | Status::Unverified => AMBER,
                                    Status::Unsupported | Status::Blocked => RED,
                                    Status::Unknown => WEAK,
                                };
                                ui.horizontal_top(|ui| {
                                    ui.add_sized([210.0, 16.0], egui::Label::new(egui::RichText::new(c.status.label()).color(color).small()).truncate())
                                        .on_hover_text(c.status.label());
                                    ui.vertical(|ui| {
                                        ui.label(format!("{}  ({})", c.title, c.id));
                                        if !c.note.is_empty() {
                                            ui.label(egui::RichText::new(&c.note).color(WEAK).small());
                                        }
                                        if !c.evidence.is_empty() {
                                            ui.label(egui::RichText::new(format!("Evidence: {}", c.evidence)).color(WEAK).small());
                                        }
                                    });
                                });
                            }
                        }
                    });
                }
                Dialog::DeletePremises(_) | Dialog::DeleteVehicle(_) => {
                    let is_p = matches!(dialog, Dialog::DeletePremises(_));
                    let i = match &dialog {
                        Dialog::DeletePremises(i) | Dialog::DeleteVehicle(i) => *i,
                        _ => unreachable!(),
                    };
                    let (name, file, saved) = self
                        .store
                        .as_ref()
                        .and_then(|s| {
                            if is_p {
                                s.premises.get(i).map(|d| (d.data.name.clone(), d.file_name(), d.path.is_some()))
                            } else {
                                s.vehicles.get(i).map(|d| (d.data.name.clone(), d.file_name(), d.path.is_some()))
                            }
                        })
                        .unwrap_or_default();
                    ui.heading(format!("Delete '{name}'?"));
                    ui.add_space(4.0);
                    if saved {
                        ui.label(format!("This deletes {}\\{file} from the disk. It cannot be undone.", if is_p { "premises" } else { "vehicles" }));
                    } else {
                        ui.label("It was never saved, so nothing is deleted from the disk.");
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(egui::RichText::new("Delete").color(Color32::WHITE)).fill(Color32::from_rgb(150, 56, 50))).clicked() {
                            let res = self.store.as_mut().map(|s| if is_p { s.delete_premises(i) } else { s.delete_vehicle(i) });
                            match res {
                                Some(Ok(())) => {
                                    self.say(format!("Deleted '{name}'"));
                                    if is_p {
                                        let n = self.store.as_ref().map(|s| s.premises.len()).unwrap_or(0);
                                        self.cur = if n == 0 { None } else { Some(i.min(n - 1)) };
                                        self.sel = Sel::None;
                                        self.request_fit();
                                    } else {
                                        let n = self.store.as_ref().map(|s| s.vehicles.len()).unwrap_or(0);
                                        self.cur_vehicle = if n == 0 { None } else { Some(i.min(n - 1)) };
                                    }
                                }
                                Some(Err(e)) => self.say_error(e),
                                None => {}
                            }
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::ScanAll => {
                    ui.heading("Scan the whole map?");
                    ui.add_space(4.0);
                    ui.label(
                        "The game moves the player over the whole map, one spot after another, \
                         and measures the ground at each. You cannot play while this runs. \
                         It takes a long time.",
                    );
                    ui.add_space(4.0);
                    ui.label(
                        "When it is done or stopped, the player is put back where they stood. \
                         You can stop it at any time and start it again later: parts already \
                         scanned are skipped.",
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Scan the whole map").clicked() {
                            self.scan_start_all();
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Template => {
                    ui.heading("New from template");
                    ui.label(egui::RichText::new("Starting sets built from the models in the library.").color(WEAK));
                    ui.add_space(6.0);
                    for (ti, t) in TEMPLATES.iter().enumerate() {
                        let r = ui.add_sized(
                            [ui.available_width(), 46.0],
                            egui::Button::new(egui::RichText::new(format!("{}\n{}", t.name, t.about))).wrap_mode(egui::TextWrapMode::Wrap),
                        );
                        if r.clicked() {
                            self.new_premises(ti);
                            keep = false;
                        }
                    }
                    ui.add_space(4.0);
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                }
                Dialog::Folder { text } => {
                    ui.heading("Open a mod folder");
                    ui.label("The folder that holds premises\\ and vehicles\\ (any folder works for trying things out).");
                    ui.add_space(4.0);
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY).hint_text("Folder path"));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Browse...").clicked() {
                            if let Some(f) = rfd::FileDialog::new().pick_folder() {
                                *text = f.display().to_string();
                            }
                        }
                        if ui.button("Open").clicked() || enter {
                            let f = PathBuf::from(text.trim());
                            if f.is_dir() {
                                keep = false;
                                self.guarded(Pending::OpenFolder(f));
                            } else {
                                self.say_error(format!("{} is not a folder", f.display()));
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::AddModel { model, label, category, w, d, tried } => {
                    ui.heading("Add a model to your library");
                    ui.label(egui::RichText::new("Type the game's model name. It goes into your own library (props-user.json).").color(WEAK));
                    ui.add_space(4.0);
                    egui::Grid::new("add_model").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("Model name");
                        ui.add(egui::TextEdit::singleline(model).desired_width(260.0).font(egui::TextStyle::Monospace));
                        ui.end_row();
                        ui.label("Label");
                        ui.add(egui::TextEdit::singleline(label).desired_width(260.0).hint_text("what it is"));
                        ui.end_row();
                        ui.label("Category");
                        egui::ComboBox::from_id_salt("add_cat").selected_text(CATEGORIES[*category]).show_ui(ui, |ui| {
                            for (ci, c) in CATEGORIES.iter().enumerate() {
                                ui.selectable_value(category, ci, *c);
                            }
                        });
                        ui.end_row();
                        ui.label("Size").on_hover_text("Approximate, for drawing only");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(w).range(0.1..=30.0).speed(0.05).fixed_decimals(1).prefix("w ").suffix(" m"));
                            ui.add(egui::DragValue::new(d).range(0.1..=30.0).speed(0.05).fixed_decimals(1).prefix("d ").suffix(" m"));
                        });
                        ui.end_row();
                        ui.label("Tried");
                        ui.checkbox(tried, "I have seen it appear in the game");
                        ui.end_row();
                    });
                    let name = model.trim().to_string();
                    let valid = library::model_name_is_valid(&name);
                    let exists = self.lib.contains(&name);
                    if !name.is_empty() && !valid {
                        ui.label(egui::RichText::new("A model name uses only letters, digits, '_', '-' and '.'").color(RED).small());
                    } else if exists {
                        ui.label(egui::RichText::new("This model is already in the library").color(AMBER).small());
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(valid && !exists, egui::Button::new("Add")).clicked() {
                            self.lib.user.push(LibProp {
                                model: name.clone(),
                                label: if label.trim().is_empty() { name.clone() } else { label.trim().to_string() },
                                category: CATEGORIES[*category].to_string(),
                                size: [*w, *d],
                                high: None,
                                tried: *tried,
                            });
                            match self.save_user_library() {
                                Ok(()) => self.say(format!("Added {name} to your library")),
                                Err(e) => self.say_error(e),
                            }
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Import { text } => {
                    ui.heading("Import model names");
                    ui.label("One model per line. A line may be:  name | what it is | anything");
                    ui.label(
                        egui::RichText::new(
                            "The category is guessed from words such as bed, sofa, fridge, lamp or tool. Imported models are marked 'not tried in the game'.",
                        )
                        .color(WEAK)
                        .small(),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(text)
                                .desired_rows(8)
                                .desired_width(f32::INFINITY)
                                .font(egui::TextStyle::Monospace)
                                .hint_text("prop_example_01 | what it is"),
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("From a file...").clicked() {
                            if let Some(f) = rfd::FileDialog::new().add_filter("Text", &["txt", "csv", "list"]).add_filter("Any file", &["*"]).pick_file() {
                                match std::fs::read_to_string(&f) {
                                    Ok(t) => *text = t,
                                    Err(e) => self.say_error(format!("Could not read {}: {e}", f.display())),
                                }
                            }
                        }
                        if ui.add_enabled(!text.trim().is_empty(), egui::Button::new("Import")).clicked() {
                            let t = text.clone();
                            self.import_names_from_text(&t);
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Unsaved(pending) => {
                    let n = self.store.as_ref().map(|s| s.dirty_count()).unwrap_or(0);
                    ui.heading("Unsaved changes");
                    ui.label(format!("{n} file(s) have changes that are not saved."));
                    ui.add_space(8.0);
                    let pending = pending.clone();
                    ui.horizontal(|ui| {
                        if ui.button("Save all and continue").clicked() {
                            keep = false;
                            if self.save_all() {
                                self.do_pending(pending.clone(), Some(ctx));
                            }
                        }
                        if ui.button("Discard changes").clicked() {
                            keep = false;
                            self.do_pending(pending.clone(), Some(ctx));
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
            }
        });
        if resp.should_close() {
            keep = false;
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }
}

// ---------------------------------------------------------------------------
// Small widgets

fn section(ui: &mut Ui, title: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong().size(15.0));
        if let Some(r) = right {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(egui::RichText::new(r).color(WEAK).small());
            });
        }
    });
    ui.separator();
}

/// An on/off switch. `name` is what a screen reader says.
fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> egui::Response {
    let size = Vec2::new(36.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, name));
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = if *on { Color32::from_rgb(44, 120, 110) } else { Color32::from_rgb(60, 65, 74) };
    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    ui.painter().circle_filled(Pos2::new(x, rect.center().y), 7.0, Color32::from_rgb(235, 238, 242));
    resp
}

#[allow(clippy::too_many_arguments)]
fn list_row(ui: &mut Ui, selected: bool, title: &str, sub: &str, for_sale: bool, dirty: bool, errors: usize, warnings: usize) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, title));
    let p = ui.painter();
    let bg = if selected {
        Color32::from_rgb(40, 74, 71)
    } else if resp.hovered() {
        Color32::from_rgb(40, 44, 52)
    } else {
        Color32::TRANSPARENT
    };
    p.rect_filled(rect, CornerRadius::same(5), bg);
    let dot = Pos2::new(rect.left() + 11.0, rect.top() + 14.0);
    if for_sale {
        p.circle_filled(dot, 4.5, GREEN);
    } else {
        p.circle_stroke(dot, 4.0, Stroke::new(1.2, WEAK));
    }
    let mut t = title.to_string();
    if dirty {
        t.push_str("  *");
    }
    let text_clip = Rect::from_min_max(rect.min, Pos2::new(rect.right() - 36.0, rect.bottom()));
    let tp = p.with_clip_rect(text_clip);
    tp.text(Pos2::new(rect.left() + 22.0, rect.top() + 4.0), Align2::LEFT_TOP, t, FontId::proportional(14.0), Color32::from_rgb(228, 232, 238));
    tp.text(Pos2::new(rect.left() + 22.0, rect.top() + 23.0), Align2::LEFT_TOP, sub, FontId::proportional(11.5), WEAK);
    if errors + warnings > 0 {
        let (c, n) = if errors > 0 { (RED, errors + warnings) } else { (AMBER, warnings) };
        let text = format!("{n}");
        let badge = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), Vec2::new(24.0, 18.0));
        p.rect_filled(badge, CornerRadius::same(9), c.gamma_multiply(0.25));
        p.text(badge.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), c);
    }
    let tip = if for_sale { "For sale" } else { "Not for sale" };
    let mut tip = tip.to_string();
    if dirty {
        tip.push_str(", unsaved changes");
    }
    if errors + warnings > 0 {
        tip.push_str(&format!(", {errors} error(s), {warnings} warning(s)"));
    }
    resp.on_hover_text(tip)
}

fn library_row(ui: &mut Ui, p: &LibProp, user: bool, models: &mut crate::propmodels::PropModels) -> egui::Response {
    let w = ui.available_width().min(ui.clip_rect().right() - ui.cursor().left()).max(1.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::click_and_drag());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(40, 44, 52));
    }
    let label = if p.label.is_empty() { &p.model } else { &p.label };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    painter.text(rect.left_top() + Vec2::new(6.0, 3.0), Align2::LEFT_TOP, label, FontId::proportional(13.5), Color32::from_rgb(226, 230, 236));
    painter.text(rect.left_top() + Vec2::new(6.0, 21.0), Align2::LEFT_TOP, &p.model, FontId::monospace(11.0), WEAK);
    let mut x = rect.right() - 6.0;
    let mut tag = |text: &str, c: Color32| {
        let g = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), c);
        let r = Rect::from_min_size(Pos2::new(x - g.size().x - 8.0, rect.top() + 4.0), Vec2::new(g.size().x + 8.0, 16.0));
        painter.rect_filled(r, CornerRadius::same(8), c.gamma_multiply(0.18));
        painter.galley(r.min + Vec2::new(4.0, 1.0), g, c);
        x = r.left() - 4.0;
    };
    tag(&p.category, ACCENT);
    if !p.tried {
        tag("not tried in the game", AMBER);
    }
    if user {
        tag("yours", WEAK);
    }
    if ui.is_rect_visible(rect) {
        models.want_shape(&p.model);
    }
    let size = match models.shape(&p.model) {
        Some(s) => format!("{:.2} x {:.2} x {:.2} m", s.size[0], s.size[1], s.size[2]),
        None if models.unknown(&p.model) => "model not found".into(),
        None => format!("approx. {:.1} x {:.1} m", p.size[0], p.size[1]),
    };
    painter.text(rect.right_bottom() + Vec2::new(-6.0, -3.0), Align2::RIGHT_BOTTOM, size, FontId::proportional(10.5), WEAK);
    resp.on_hover_text(if p.tried {
        "Click: add in the middle of the view. Drag: drop onto the view."
    } else {
        "Not tried in the game: it may not appear. Click to add, or drag onto the view."
    })
}

fn picture_preview(ui: &mut Ui, tex: Option<&egui::TextureHandle>, state: Option<Picture>, name: &str) {
    let box_size = Vec2::splat(112.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(box_size, Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(22, 24, 28));
        p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, Color32::from_rgb(56, 62, 72)), StrokeKind::Inside);
        if let Some(t) = tex {
            let s = t.resolution_vec2();
            let k = (box_size.x / s.x).min(box_size.y / s.y);
            let r = Rect::from_center_size(rect.center(), s * k);
            p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            p.text(rect.center(), Align2::CENTER_CENTER, "no picture", FontId::proportional(11.5), WEAK);
        }
        ui.vertical(|ui| {
            let (text, c) = match state {
                None if name.trim().is_empty() => ("None yet".to_string(), WEAK),
                None => ("Not checked".to_string(), WEAK),
                Some(Picture::Missing) => ("File not found beside the json".to_string(), RED),
                Some(Picture::Unreadable) => ("Not a readable PNG or JPG".to_string(), RED),
                Some(Picture::Size(w, h)) if w == h => (format!("{w} x {h}, square"), GREEN),
                Some(Picture::Size(w, h)) => (format!("{w} x {h}: not square"), AMBER),
            };
            ui.label(egui::RichText::new(text).color(c).small());
            ui.label(egui::RichText::new("Shown 512 x 512 in the game").color(WEAK).small());
        });
    });
}

/// Draws a list of problems; returns the one that was clicked.
fn issues_list(ui: &mut Ui, issues: &[Issue]) -> Option<Target> {
    let mut clicked = None;
    egui::ScrollArea::vertical().id_salt("issues").auto_shrink([false, true]).show(ui, |ui| {
        for is in issues {
            let (tag, c) = match is.severity {
                Severity::Error => ("Error", RED),
                Severity::Warning => ("Warning", AMBER),
            };
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tag).color(c).small().strong());
                if ui.add(egui::Label::new(&is.text).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(is.target);
                }
            });
        }
    });
    clicked
}

/// Facing, measurements and plan of one door of a property. True when it is to
/// be measured.
fn door_details(ui: &mut Ui, di: usize, d: &mut Door, place: [f64; 3], caps: &crate::capability::Table) -> bool {
    use crate::doors::{self, Checked, Plan, Verdict};
    let mut measure = false;
    ui.horizontal(|ui| {
        let mut h = d.heading.unwrap_or(0.0);
        let r = ui.add(egui::DragValue::new(&mut h).speed(1.0).range(-180.0..=180.0).fixed_decimals(0).prefix("faces ").suffix("°"));
        if r.on_hover_text("Direction out of the door: 0 north, 90 west").changed() {
            d.heading = Some(h);
        }
        measure = ui
            .add_enabled(d.heading.is_some(), egui::Button::new("Measure").small())
            .on_hover_text("Measure the world's geometry at this position")
            .on_disabled_hover_text("Say first which way the door faces")
            .clicked();
    });
    let record = d.survey(place);
    let checked = match &record {
        Some(r) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(doors::form_label(r.form));
                ui.colored_label(doors::space_color(r.space), doors::space_label(r.space));
            });
            for f in r.facts() {
                ui.add(egui::Label::new(egui::RichText::new(f).color(WEAK).small()).wrap());
            }
            Checked::Measured
        }
        None => Checked::Nothing,
    };
    ui.label(egui::RichText::new(checked.label()).color(AMBER).small());
    egui::ComboBox::from_id_salt(("door plan", di)).width(220.0).selected_text(d.plan.label()).show_ui(ui, |ui| {
        for plan in Plan::ALL {
            let o = doors::offer(plan, record.as_ref(), caps);
            let why = o.reasons.join("\n");
            ui.add_enabled_ui(o.verdict != Verdict::No, |ui| {
                let r = ui.selectable_value(&mut d.plan, plan, plan.label());
                if !why.is_empty() {
                    r.on_hover_text(&why).on_disabled_hover_text(&why);
                }
            });
        }
    });
    let o = doors::offer(d.plan, record.as_ref(), caps);
    for why in &o.reasons {
        let c = if o.verdict == Verdict::No { RED } else { AMBER };
        ui.add(egui::Label::new(egui::RichText::new(why).color(c).small()).wrap());
    }
    measure
}

/// One plan and whether it can be carried out, with the reasons on hover.
fn offer_label(ui: &mut Ui, plan: crate::doors::Plan, o: &crate::doors::Offer) {
    use crate::doors::Verdict;
    let (mark, color) = match o.verdict {
        Verdict::Ready => ("possible", GREEN),
        Verdict::PlanOnly => ("plan only", AMBER),
        Verdict::No => ("no", RED),
    };
    let r = ui.colored_label(color, format!("{}: {mark}", plan.label()));
    if !o.reasons.is_empty() {
        r.on_hover_text(o.reasons.join("\n"));
    }
}

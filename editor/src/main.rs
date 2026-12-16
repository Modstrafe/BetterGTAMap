#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod arrange;
mod basics;
mod builder;
mod capability;
mod catalogue;
mod checks;
mod collision;
mod console;
mod doors;
mod dress;
mod floorplan;
mod folder;
mod gamedetect;
mod geom;
mod gltf_in;
mod headless;
mod installed;
mod library;
mod live;
mod look;
mod made;
mod mapscan;
mod meshopt_in;
mod model;
mod overview;
mod ownmodels;
mod ownworlds;
mod package;
mod photo;
mod places;
mod preview;
mod propmodels;
mod recovery;
mod rooms;
mod scene3d;
mod sceneraster;
mod selfcheck;
mod settings;
mod store;
mod surfaces;
mod surroundings;
mod swing;
mod templates;
mod terrain;
mod theme;
mod transitions;
mod txn;
mod vehicles;
mod worldload;
mod worldmap;
mod worldobj;
mod worldregion;
mod worldscene;
mod worldstream;

// The parts of MapMasterSetup.exe (src/setup_main.rs), here for their tests.
#[cfg(test)]
#[allow(dead_code)]
mod registry;
#[cfg(test)]
mod release;
#[cfg(test)]
#[allow(dead_code)]
mod setup;
#[cfg(test)]
mod shortcut;

/// Where `--fake-map` puts its tiles when no place is given: the README's
/// example yard.
const FAKE_MAP_PLACE: [f64; 3] = [-461.0, 1223.5, 3.1];

fn fake_map_command(args: &[String]) -> i32 {
    let usage = "usage: VodkaEdit --fake-map <folder> [x y z] [--tiles N]";
    let mut args = args.to_vec();
    let mut tiles = None;
    if let Some(i) = args.iter().position(|a| a == "--tiles") {
        match args.get(i + 1).and_then(|n| n.parse::<u32>().ok()) {
            Some(n) => tiles = Some(n),
            None => {
                println!("--tiles needs a number: how many tiles of 128 m along each side");
                return 1;
            }
        }
        args.drain(i..i + 2);
    }
    let Some(folder) = args.first() else {
        println!("{usage}");
        return 1;
    };
    let place = match &args[1..] {
        [] => FAKE_MAP_PLACE,
        [x, y, z] => match (x.parse::<f64>(), y.parse::<f64>(), z.parse::<f64>()) {
            (Ok(x), Ok(y), Ok(z)) if x.is_finite() && y.is_finite() && z.is_finite() => [x, y, z],
            _ => {
                println!("x y z must be numbers: a place's position, as in its premises file");
                return 1;
            }
        },
        _ => {
            println!("{usage}");
            return 1;
        }
    };
    let folder = PathBuf::from(folder);
    let started = std::time::Instant::now();
    match mapscan::fake_map(&folder, place, tiles) {
        Ok(files) => {
            let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
            let shown = folder.display().to_string();
            let folder = PathBuf::from(shown.strip_prefix(r"\\?\").unwrap_or(&shown));
            println!(
                "Wrote {} made-up map tiles to {} around x {}, y {} (ground at z {}) in {:.1} s.",
                files,
                folder.display(),
                place[0],
                place[1],
                place[2] - 1.0,
                started.elapsed().as_secs_f64()
            );
            println!("To see them, start VodkaEdit with {}={}", mapscan::MAP_DIR_ENV, folder.display());
            0
        }
        Err(e) => {
            println!("{e}");
            1
        }
    }
}

/// `--map-stats <folder> [--fresh]`: the tiles in a folder, and the overview
/// built (or brought up to date) from them, with times and sizes.
fn map_stats_command(args: &[String]) -> i32 {
    let fresh = args.iter().any(|a| a == "--fresh");
    let Some(folder) = args.iter().find(|a| !a.starts_with("--")) else {
        println!("usage: VodkaEdit --map-stats <folder> [--fresh]");
        return 1;
    };
    match overview::stats(&PathBuf::from(folder), fresh) {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
            if let Some(mb) = peak_memory_mb() {
                println!("Peak memory of this run: {mb:.0} MB");
            }
            0
        }
        Err(e) => {
            println!("{e}");
            1
        }
    }
}

/// `--world-region <tiles.csv> [x y r] [out.obj]`: read the neutral world-tiles
/// CSV the archive reader writes, report the placed world's extent, and (with a
/// focus point `x y` and radius `r`) how many tiles a camera there would stream.
/// A trailing `.obj` path writes the region as a wireframe OBJ — offscreen
/// verification of the placement, openable in any model viewer without a window.
/// No window, no game bytes: the CSV holds only centres and sizes in metres.
/// See `docs/world-format.md`.
fn world_region_command(args: &[String]) -> i32 {
    let usage = "usage: VodkaEdit --world-region <tiles.csv> [focus_x focus_y radius] [out.obj] [out.png]";
    let Some(path) = args.first() else {
        println!("{usage}");
        return 1;
    };
    // Split off optional trailing output paths (.obj wireframe and/or .png map,
    // in any order).
    let mut rest: Vec<&String> = args[1..].iter().collect();
    let mut obj_out: Option<String> = None;
    let mut png_out: Option<String> = None;
    while let Some(a) = rest.last() {
        let lower = a.to_ascii_lowercase();
        if lower.ends_with(".obj") && obj_out.is_none() {
            obj_out = Some(rest.pop().unwrap().clone());
        } else if lower.ends_with(".png") && png_out.is_none() {
            png_out = Some(rest.pop().unwrap().clone());
        } else {
            break;
        }
    }
    let mut region = match worldregion::WorldRegion::load(std::path::Path::new(path)) {
        Ok(r) => r,
        Err(e) => {
            println!("{path}: {e}");
            return 1;
        }
    };
    if region.is_empty() {
        println!("{path}: no valid world tiles found (expected a cx,cy,cz,sx,sy,sz CSV).");
        return 1;
    }
    println!("Loaded {} placed world tiles from {path}.", region.len());
    if let Some((min, max)) = vodka_view3d::world_bounds(&region.tiles) {
        println!(
            "World extent: X {:.0}..{:.0} ({:.0} m), Y {:.0}..{:.0} ({:.0} m), Z {:.0}..{:.0} m.",
            min[0],
            max[0],
            max[0] - min[0],
            min[1],
            max[1],
            max[1] - min[1],
            min[2],
            max[2]
        );
        println!("Bounds centre: x {:.0}, y {:.0}.", (min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5);
    }
    // Default radius for the OBJ export when no focus/radius is given: the whole
    // region around its own centre.
    let mut obj_radius = 1.0e9f32;
    match rest.as_slice() {
        [] => {
            let scene = region.scene(f32::INFINITY);
            println!("Full region: {} renderable tile boxes.", scene.boxes.len());
        }
        [x, y, r] => match (x.parse::<f32>(), y.parse::<f32>(), r.parse::<f32>()) {
            (Ok(x), Ok(y), Ok(r)) if x.is_finite() && y.is_finite() && r.is_finite() && r > 0.0 => {
                region.focus_on([x, y, 0.0]);
                obj_radius = r;
                // Use the spatial grid (WORLD-03) for the streaming query.
                let grid = region.grid(128.0);
                let near = grid.near(&region.tiles, region.focus, r);
                println!(
                    "A camera at x {x:.0}, y {y:.0} with a {r:.0} m radius would stream {} tiles (spatial grid: {} cells).",
                    near.len(),
                    grid.cell_count()
                );
                // Level of detail: full within half the radius, large-footprint
                // tiles only beyond that.
                let lod = region.scene_lod(&grid, r * 0.5, r, 300.0);
                println!("LOD draw set: {} tiles (full detail < {:.0} m, large-footprint only to {:.0} m).", lod.boxes.len(), r * 0.5, r);
            }
            _ => {
                println!("focus_x focus_y radius must be numbers, radius > 0.");
                return 1;
            }
        },
        _ => {
            println!("{usage}");
            return 1;
        }
    }
    if let Some(out) = obj_out {
        let obj = worldobj::region_wireframe_obj(&region, obj_radius);
        match std::fs::write(&out, &obj) {
            Ok(()) => {
                let boxes = obj.lines().filter(|l| l.starts_with("l ")).count() / 12;
                println!("Wrote {boxes} tile wireframes to {out} (open in any OBJ viewer to verify placement).");
            }
            Err(e) => {
                println!("{out}: {e}");
                return 1;
            }
        }
    }
    if let Some(out) = png_out {
        // Offscreen top-down raster (no GL window) — visual verification.
        let (img, drawn) = worldmap::region_topdown(&region, obj_radius, 1600);
        match img.save(&out) {
            Ok(()) => println!("Wrote a {}x{} top-down map of {drawn} tiles to {out} (offscreen visual verification).", img.width(), img.height()),
            Err(e) => {
                println!("{out}: {e}");
                return 1;
            }
        }
    }
    if let Some(mb) = peak_memory_mb() {
        println!("Peak memory of this run: {mb:.0} MB");
    }
    0
}

/// `--render-scene <in.mmscene> <out.png> [size]`: render a neutral world
/// scene (world-space geometry + optional decoded textures, written by the
/// archive reader) to a PNG with the offscreen software rasteriser — a
/// perspective, z-buffered, shaded/textured 3D view, no GL context and no
/// window. This is the authentic-world acceptance render path for WORLD-02.
fn render_scene_command(args: &[String]) -> i32 {
    let usage = "usage: VodkaEdit --render-scene <in.mmscene> <out.png> [size] [solo=N]";
    let (Some(inp), Some(out)) = (args.first(), args.get(1)) else {
        println!("{usage}");
        return 1;
    };
    let size: u32 = args.iter().skip(2).find(|a| !a.starts_with("solo=")).and_then(|s| s.parse().ok()).unwrap_or(1600);
    let solo: Option<usize> = args.iter().find_map(|a| a.strip_prefix("solo=").and_then(|n| n.parse().ok()));
    let bytes = match std::fs::read(inp) {
        Ok(b) => b,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let scene = match sceneraster::Scene::parse(&bytes) {
        Ok(s) => s,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let (meshes, verts, tris, textured) = scene.stats();
    println!("Scene: {meshes} meshes ({textured} textured), {verts} vertices, {tris} triangles.");
    if let Some(i) = solo {
        println!("Rendering only mesh {i} (solo).");
    }
    let (img, drawn) = scene.render(size, solo);
    match img.save(out) {
        Ok(()) => {
            println!("Rendered {}x{} offscreen view ({drawn} triangles drawn) to {out}.", img.width(), img.height());
            if let Some(mb) = peak_memory_mb() {
                println!("Peak memory of this run: {mb:.0} MB");
            }
            0
        }
        Err(e) => {
            println!("{out}: {e}");
            1
        }
    }
}

/// `--render-scene-gl <in.mmscene> <out.png> [size]`: render a world scene
/// through the ACTUAL production glow renderer (same shaders/materials as the
/// live viewport) in a windowless GL context, and save a PNG. This is the
/// offscreen visual-verification path — not the software rasteriser, and no
/// window is ever shown.
fn render_scene_gl_command(args: &[String]) -> i32 {
    let (Some(inp), Some(out)) = (args.first(), args.get(1)) else {
        println!("usage: VodkaEdit --render-scene-gl <in.mmscene> <out.png> [size] [eye=x,y,z,heading,pitch]");
        return 1;
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let bytes = match std::fs::read(inp) {
        Ok(b) => b,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let ws = match worldscene::load_mmscene(&bytes) {
        Ok(s) => s,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let instances = ws.instances.len();
    let textured = ws.textured;
    let center = ws.center;
    let scene = vodka_view3d::Scene {
        mesh_clip: None,
        stand_in_hole: None,
        mesh_view: Default::default(),
        lines: Vec::new(),
        boxes: Vec::new(),
        markers: Vec::new(),
        meshes: ws.instances,
        hide_grid: args.iter().any(|a| a.starts_with("eye=")),
        ground: None,
    };
    let (lo, hi) = vodka_view3d::scene_bounds(&scene).unwrap_or((vodka_view3d::Vec3::new(-50.0, -50.0, 0.0), vodka_view3d::Vec3::new(50.0, 50.0, 20.0)));
    let mut camera = vodka_view3d::Camera::default();
    camera.frame_bounds(lo, hi, 1.0);
    // From a place in the world instead.
    if let Some(eye) = args.iter().find_map(|a| a.strip_prefix("eye=")) {
        let v: Vec<f32> = eye.split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let [x, y, z, heading, pitch] = v[..] else {
            println!("eye= needs x,y,z,heading,pitch");
            return 1;
        };
        camera.position = vodka_view3d::Vec3::new(x - center[0], y - center[1], z - center[2]);
        (camera.heading, camera.pitch, camera.near) = (heading, pitch.clamp(-89.0, 89.0), 0.2);
    }
    let style = vodka_view3d::Style::default();

    println!("Rendering {instances} instances ({textured} textured) through the production glow renderer, offscreen, no window...");
    let rgba = match headless::render_scene_to_rgba(&scene, &camera, &style, size, size) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("headless render failed: {e}");
            return 1;
        }
    };
    let img = match image::RgbaImage::from_raw(size, size, rgba) {
        Some(i) => i,
        None => {
            eprintln!("pixel buffer did not match {size}x{size}");
            return 1;
        }
    };
    match img.save(out) {
        Ok(()) => {
            println!("Rendered {size}x{size} through the production renderer to {out} (offscreen, no window).");
            if let Some(mb) = peak_memory_mb() {
                println!("Peak memory of this run: {mb:.0} MB");
            }
            0
        }
        Err(e) => {
            eprintln!("{out}: {e}");
            1
        }
    }
}

/// `--find-doors <in.mmscene> [picture folder]`: every door-shaped object of a
/// scene file, measured from the side that is outdoors (from both when that is
/// not clear). World coordinates, no window.
fn find_doors_command(args: &[String]) -> i32 {
    let Some(inp) = args.first() else {
        println!("usage: VodkaEdit --find-doors <in.mmscene> [picture folder]");
        return 1;
    };
    let (world, interiors) = match std::fs::read(inp).map_err(|e| e.to_string()).and_then(|b| worldscene::load_mmscene(&b)) {
        Ok(w) => (w.placed([0.0, 0.0, 1.0]), w.interiors),
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    for i in &interiors {
        println!("interior {:08x}: {} rooms, {} portals, {} things", i.name, i.rooms.len(), i.portals.len(), i.holds.len());
        for (n, r) in i.rooms.iter().enumerate() {
            println!("  room {n} {:.1?} to {:.1?}", r.lo, r.hi);
        }
        for p in &i.portals {
            println!("  portal {} - {} flags {:x} at {:.2?} heading {:.0?}", p.rooms[0], p.rooms[1], p.flags, p.opening(), p.heading());
        }
    }
    let found = vodka_view3d::finddoors::find(&world);
    println!("{} door-shaped objects in {} parts", found.len(), world.len());
    let t = std::time::Instant::now();
    let bvh = vodka_view3d::bvh::Bvh::build(&world);
    println!("{} triangles sorted in {:.1} s", bvh.triangles(), t.elapsed().as_secs_f32());
    let mut counts = std::collections::BTreeMap::new();
    for (n, d) in found.iter().enumerate() {
        let out = vodka_view3d::finddoors::outward(&bvh, d);
        let ways = match out {
            Some(h) => vec![h],
            None => vec![d.heading, d.heading + 180.0],
        };
        for (k, h) in ways.iter().enumerate() {
            let s = vodka_view3d::doorway::survey(&bvh, d.at, *h, Default::default());
            let record = doors::Record::of(&s, inp, doors::position([0.0, 0.0, 1.0], &s, d.at));
            println!(
                "{n}{} at {:.2} {:.2} {:.2} heading {h:.0}{} size {:.2} x {:.2} x {:.2}: {} / {}",
                ["", "b"][k],
                d.at[0],
                d.at[1],
                d.at[2],
                if out.is_some() { "" } else { "?" },
                d.size[0],
                d.size[1],
                d.size[2],
                doors::form_label(record.form),
                doors::space_label(record.space)
            );
            *counts.entry(format!("{} / {}", doors::form_label(record.form), doors::space_label(record.space))).or_insert(0usize) += 1;
            if let Some(dir) = args.get(1) {
                let (scene, camera) = doors::picture(&world, &s, d.at);
                let out = format!("{dir}/door_{n}{}.png", ["", "b"][k]);
                let saved = headless::render_scene_to_rgba(&scene, &camera, &vodka_view3d::Style::default(), 700, 700)
                    .and_then(|px| image::RgbaImage::from_raw(700, 700, px).ok_or("wrong picture size".to_string()))
                    .and_then(|img| img.save(&out).map_err(|e| e.to_string()));
                if let Err(e) = saved {
                    println!("{out}: {e}");
                }
            }
        }
    }
    for (what, n) in counts {
        println!("{n:5}  {what}");
    }
    0
}

/// `--inspect-door <in.mmscene | synthetic> <x y z> <heading> [out.png]`: what
/// "Inspect door" in the 3D view says about the door at a place in the world,
/// and a picture of it through the production renderer. `heading` points out of
/// the door (0 north, 90 west). `synthetic` is a made-up house with its door at
/// 0 0 1, facing 180, for trying it without the game.
fn inspect_door_command(args: &[String]) -> i32 {
    let usage = "usage: VodkaEdit --inspect-door <in.mmscene | synthetic> <x> <y> <z> <heading> [out.png]";
    let numbers: Option<Vec<f64>> = args.get(1..5).map(|a| a.iter().filter_map(|n| n.parse().ok()).collect());
    let (Some(inp), Some([x, y, z, heading])) = (args.first(), numbers.as_deref()) else {
        println!("{usage}");
        return 1;
    };
    // The scene of a place one metre above z 0 is the world itself.
    let place = [0.0, 0.0, 1.0];
    let (world, source) = if inp == "synthetic" {
        let house = vodka_view3d::synthetic::House { leaf: vodka_view3d::synthetic::Leaf::Object, furniture: 3, ..Default::default() };
        (house.instances(), "synthetic house, not the game's".to_string())
    } else {
        match std::fs::read(inp).map_err(|e| e.to_string()).and_then(|b| worldscene::load_mmscene(&b)) {
            Ok(w) => (w.placed(place), inp.clone()),
            Err(e) => {
                println!("{inp}: {e}");
                return 1;
            }
        }
    };
    let at = [*x as f32, *y as f32, *z as f32];
    let survey = vodka_view3d::doorway::survey_instances(&world, at, *heading as f32, Default::default());
    let record = doors::Record::of(&survey, &source, doors::position(place, &survey, at));
    println!("{} · {}", doors::form_label(record.form), doors::space_label(record.space));
    for f in record.facts() {
        println!("  {f}");
    }
    let caps = capability::Table::built_in();
    for plan in doors::Plan::ALL {
        let o = doors::offer(plan, Some(&record), &caps);
        println!(
            "{}: {}",
            plan.label(),
            match o.verdict {
                doors::Verdict::Ready => "possible",
                doors::Verdict::PlanOnly => "plan only",
                doors::Verdict::No => "no",
            }
        );
        for why in o.reasons {
            println!("    {why}");
        }
    }
    let Some(out) = args.get(5) else { return 0 };
    let (scene, camera) = doors::picture(&world, &survey, at);
    let size = 1000;
    let saved = headless::render_scene_to_rgba(&scene, &camera, &vodka_view3d::Style::default(), size, size)
        .and_then(|px| image::RgbaImage::from_raw(size, size, px).ok_or("wrong picture size".to_string()))
        .and_then(|img| img.save(out).map_err(|e| e.to_string()));
    match saved {
        Ok(()) => {
            println!("Wrote {out}.");
            0
        }
        Err(e) => {
            println!("{out}: {e}");
            1
        }
    }
}

/// One picture with a portrait of every model given, in that order.
fn contact_sheet_command(args: &[String]) -> i32 {
    const CELL: [u32; 2] = [240, 150];
    let Some((out, files)) = args.split_first().filter(|a| !a.1.is_empty()) else {
        println!("usage: VodkaEdit --contact-sheet <out.png> <model.mmscene>...");
        return 1;
    };
    let scenes = files.iter().map(|f| {
        // `<model>@<height>`: cut off above that, to look into a room.
        let (f, cut) = match f.rsplit_once('@') {
            Some((name, z)) if z.parse::<f32>().is_ok() => (name, z.parse::<f32>().ok()),
            _ => (f.as_str(), None),
        };
        let read = std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| worldscene::load_mmscene(&b));
        let middle = read.as_ref().map_or(0.0, |s| s.center[2]);
        let meshes = read.map(|s| vehicles::painted(s, vehicles::WHITE)).unwrap_or_else(|e| {
            eprintln!("{f}: {e}");
            Vec::new()
        });
        vodka_view3d::Scene { meshes, hide_grid: true, mesh_clip: cut.map(|z| [0.0, 0.0, 1.0, middle - z]), ..Default::default() }
    });
    let style = vodka_view3d::Style::default();
    let from_above = photo::Angle { name: "into it", heading: 30.0, pitch: -55.0 };
    let angle = if files.iter().any(|f| f.contains('@')) { &from_above } else { &photo::FRONT_QUARTER };
    match photo::portraits(scenes, angle, &style, CELL).and_then(|p| photo::sheet(&p, CELL, 10).save(out).map_err(|e| format!("{out}: {e}"))) {
        Ok(()) => {
            println!("{out}: {} models", files.len());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `--photo <in.mmscene> <out_prefix> [size]`: render a studio set of the scene
/// through the production renderer, offscreen, and save one PNG per angle
/// (`<prefix>_front.png`, `_three-quarter.png`, `_side.png`, `_top.png`). No
/// window. The offscreen half of the Photography Studio (PHOTO-01).
fn photo_command(args: &[String]) -> i32 {
    let (Some(inp), Some(prefix)) = (args.first(), args.get(1)) else {
        println!("usage: VodkaEdit --photo <in.mmscene> <out_prefix> [size]");
        return 1;
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let bytes = match std::fs::read(inp) {
        Ok(b) => b,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let ws = match worldscene::load_mmscene(&bytes) {
        Ok(s) => s,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let scene = vodka_view3d::Scene {
        mesh_clip: None,
        stand_in_hole: None,
        mesh_view: Default::default(),
        lines: Vec::new(),
        boxes: Vec::new(),
        markers: Vec::new(),
        meshes: ws.instances,
        hide_grid: false,
        ground: None,
    };
    println!("Photographing {} instances through the production renderer, offscreen, no window...", scene.meshes.len());
    let shots = match photo::studio_shots(&scene, &vodka_view3d::Style::default(), size) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("photo studio failed: {e}");
            return 1;
        }
    };
    for shot in &shots {
        let out = format!("{prefix}_{}.png", shot.name);
        let img = match image::RgbaImage::from_raw(shot.width, shot.height, shot.rgba.clone()) {
            Some(i) => i,
            None => {
                eprintln!("{out}: pixel buffer size mismatch");
                return 1;
            }
        };
        if let Err(e) = img.save(&out) {
            eprintln!("{out}: {e}");
            return 1;
        }
        println!("  wrote {out} ({}x{})", shot.width, shot.height);
    }
    println!("{} studio photos written.", shots.len());
    0
}

/// `--scene-info <in.mmscene>`: load a neutral world scene through the live
/// renderer's own scene types (the same [`vodka_view3d::MeshInstance`] the glow
/// viewport draws) and report its stats, validating every built mesh. This
/// proves the authentic `.mmscene` is ready for the interactive viewport — the
/// data path the software rasteriser does not exercise. No GL, no window.
fn scene_info_command(args: &[String]) -> i32 {
    let Some(inp) = args.first() else {
        println!("usage: VodkaEdit --scene-info <in.mmscene>");
        return 1;
    };
    let bytes = match std::fs::read(inp) {
        Ok(b) => b,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let scene = match worldscene::load_mmscene(&bytes) {
        Ok(s) => s,
        Err(e) => {
            println!("{inp}: {e}");
            return 1;
        }
    };
    let verts: usize = scene.instances.iter().map(|i| i.data.positions.len()).sum();
    let tris: usize = scene.instances.iter().map(|i| i.data.indices.len() / 3).sum();
    println!(
        "Loaded into renderer types: {} instances ({} textured), {} distinct textures, {verts} vertices, {tris} triangles.",
        scene.instances.len(),
        scene.textured,
        scene.textures
    );
    if let Some((lo, hi)) = scene.bounds {
        println!(
            "World AABB X[{:.1}..{:.1}] Y[{:.1}..{:.1}] Z[{:.1}..{:.1}] (recentred on its middle for the view).",
            lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]
        );
    }
    // Validate every instance's mesh (the viewport uploads only valid meshes).
    let mut bad = 0usize;
    for (i, inst) in scene.instances.iter().enumerate() {
        if let Err(e) = inst.data.validate() {
            println!("instance {i} invalid: {e}");
            bad += 1;
        }
    }
    if bad > 0 {
        println!("{bad} instance(s) failed validation.");
        return 1;
    }
    println!("All instances valid and renderer-ready.");
    0
}

/// `--detect`: report the automatically-discovered game install, its build id,
/// and the asset-cache status, with no window and no archive reading. The
/// foundation for automatic world loading (no manual paths or env vars).
fn detect_command() -> i32 {
    match gamedetect::detect_game() {
        Some(g) => {
            println!("Game install detected:");
            println!("  folder  {}", g.root.display());
            println!("  program {}", g.exe.display());
            println!("  world   {}", g.levels.display());
            println!("  build   {} ({} bytes)", g.build.label, g.build.exe_len);
            let prof = gamedetect::profile_for(&g.build);
            println!(
                "  profile {} — {} [world_read={} textures={}]",
                if prof.supported { "supported" } else { "SAFE MODE" },
                prof.note,
                prof.caps.world_read,
                prof.caps.textures
            );
            let dir = gamedetect::cache_dir_for(&g.build);
            let fresh = gamedetect::AssetCache::is_fresh_for(&dir, &g.build);
            println!(
                "  cache   {} ({})",
                dir.display(),
                if dir.exists() {
                    if fresh {
                        "present, current"
                    } else {
                        "present, STALE (will be rebuilt)"
                    }
                } else {
                    "not built yet"
                }
            );
            let regions = if fresh { gamedetect::cached_regions(&dir) } else { Vec::new() };
            match gamedetect::locate_reader() {
                Some(r) => println!("  reader  {}", r.display()),
                None => println!("  reader  not installed (cached regions still load)"),
            }
            println!("  regions {} in the cache", regions.len());
            for (r, _) in regions {
                println!("    {}, {} within {} m", r.x, r.y, r.radius);
            }
            0
        }
        None => {
            println!("No GTA VI installation found automatically.");
            println!("Set {}=<path to the game folder> (the one holding {} and {}).", gamedetect::GAME_DIR_ENV, gamedetect::GAME_EXE, gamedetect::GAME_LEVELS);
            1
        }
    }
}

/// `--build-region <x> <y> [radius]`: extract the world around a position into
/// the cache and load it once. The editor does the same by itself for the place
/// that is open; this is for preparing a region and for testing without a window.
fn build_region_command(args: &[String]) -> i32 {
    let n = |i: usize| args.get(i).and_then(|s| s.trim_end_matches(',').parse::<f64>().ok());
    let radius = if args.len() > 2 { n(2) } else { Some(settings::DEFAULT_WORLD_RADIUS as f64) };
    let region = (|| gamedetect::Region::around(n(0)?, n(1)?, radius?))();
    let Some(region) = region else {
        eprintln!("VodkaEdit --build-region <x> <y> [radius]");
        return 2;
    };
    let t = std::time::Instant::now();
    let path = match gamedetect::ensure_region(region, &mut |line| println!("  {line}")) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("could not build the region: {e}");
            return 1;
        }
    };
    println!("{:.1} s: {}", t.elapsed().as_secs_f64(), path.display());
    match worldload::read(&path, Some(region)) {
        Ok(w) => {
            println!(
                "{:.1} s: loaded, {} objects, {} with textures, {} textures",
                t.elapsed().as_secs_f64(),
                w.scene.instances.len(),
                w.scene.textured,
                w.scene.textures
            );
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// The most memory this process has used so far (its peak working set), MB.
#[cfg(windows)]
fn peak_memory_mb() -> Option<f64> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_non_paged: usize,
        quota_non_paged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn K32GetProcessMemoryInfo(process: *mut core::ffi::c_void, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    // SAFETY: the struct is the documented PROCESS_MEMORY_COUNTERS layout and
    // its size is passed along.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then(|| c.peak_working_set as f64 / 1_048_576.0)
}

#[cfg(not(windows))]
fn peak_memory_mb() -> Option<f64> {
    None
}

use std::path::PathBuf;

use console::attach_parent_console;

/// The mod folder inside a picked game folder, said aloud when it differs.
fn mod_folder_for_console(picked: &std::path::Path) -> PathBuf {
    let r = folder::resolve(picked);
    if r.moved {
        println!("Using the mod folder {} (found in {})", r.folder.display(), picked.display());
    }
    r.folder
}

const PACKAGE_USAGE: &str = "\
VodkaEdit --export <folder> <id[,id...]> <file.mmgta> <creator>
                                          write properties of a project as one package, no window
VodkaEdit --import <folder> <file.mmgta>  unpack a package into a project for editing, no window
VodkaEdit --import-model <folder> <file.glb> [name] [--vehicle] [--scale N] [--turn deg]
                                          bring a glTF model into a project, no window
VodkaEdit --import-world <folder> <file.glb> [name] [--at x,y,z] [--scale N] [--turn deg]
                                          cut a glTF town into cells the 3D view loads as the
                                          camera moves, no window
VodkaEdit --fly-world <folder> <world> [picture folder]
                                          fly over it off screen: time of a picture, memory
VodkaEdit --package info <file.mmgta>     what a package holds and what the mod would do with it
VodkaEdit --package install <mod folder> <file.mmgta>
VodkaEdit --package install-delta <mod folder> <file.mmgta>
                                          apply a delta onto the base it patches (atomic, with rollback)
VodkaEdit --package rollback <mod folder> <package id>
                                          undo the last delta applied to a package
VodkaEdit --package list <mod folder>
VodkaEdit --package disable|enable|remove <mod folder> <package id>
                                          the mod reads its packages folder when the game starts
VodkaEdit --capabilities [mod folder]     what the mod can do; with a folder, as its last run reported
VodkaEdit --capabilities --markdown       the same table as docs/CAPABILITY_MATRIX.md";

/// The table built into the editor, with the last run's report of the mod in
/// `folder` laid over it when there is one.
fn capabilities_for(folder: Option<&std::path::Path>) -> (capability::Table, Option<String>) {
    let mut table = capability::Table::built_in();
    let Some(folder) = folder else { return (table, None) };
    let note = match std::fs::read_to_string(folder.join("capabilities.json")) {
        Ok(text) => match table.overlay(&text) {
            Ok(_) => "As the mod in that folder reported in its last run.".to_string(),
            Err(e) => format!("The mod's report in that folder was not used: {e}"),
        },
        Err(_) => "No report from the mod in that folder: this is the table built into the editor.".to_string(),
    };
    (table, Some(note))
}

/// The commands that work on packages and capabilities, without a window.
fn package_command(args: &[String]) -> Result<Vec<String>, String> {
    use package::v2;
    use std::path::Path;
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    match words.as_slice() {
        ["--export", folder, ids, path, creator] => {
            let store = store::Store::load(Path::new(folder));
            let mut indices = Vec::new();
            for id in ids.split(',') {
                indices.push(store.premises.iter().position(|d| d.data.id == id).ok_or_else(|| format!("Unknown property {id}"))?);
            }
            let (lib, _) = library::Library::load(settings::user_library_file().as_deref());
            let first = &store.premises[indices[0]].data;
            let mut meta = v2::Meta::for_property(first, creator);
            if indices.len() > 1 {
                let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let who = model::slug(creator);
                let what = model::slug(&stem);
                meta.id = if who.is_empty() { what.clone() } else { format!("{who}.{what}") };
                meta.name = stem;
                meta.description = format!("{} properties", indices.len());
            }
            let summary = package::export(&store, &indices, Path::new(path), &meta, &lib, &capability::Table::built_in())?;
            out.push(format!(
                "Wrote {path}: package {}, {} propert{}, {} picture(s), {} door plan(s), {} bytes.",
                summary.package_id,
                summary.properties,
                if summary.properties == 1 { "y" } else { "ies" },
                summary.pictures,
                summary.doors,
                summary.bytes
            ));
            out.extend(summary.notes.iter().map(|n| format!("Note: {n}")));
            out.push("Not yet seen working in the game in this form (package.v2 is implemented, not verified in game).".into());
        }
        ["--import", folder, path] if Path::new(folder).is_dir() => {
            let mut store = store::Store::load(Path::new(folder));
            let added = package::import(&mut store, Path::new(path))?;
            for i in added {
                out.push(format!("Added {} to {folder}", store.premises[i].data.id));
            }
        }
        ["--package", "info", file] => {
            let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
            let seen = v2::inspect(&bytes, &capability::Table::built_in())?;
            let m = &seen.manifest;
            out.push(format!("{} {} by {} ({})", m.name, m.version, m.creator, m.id));
            if !m.description.is_empty() {
                out.push(m.description.clone());
            }
            out.push(format!(
                "Needs the mod {} or newer; game build {}",
                m.runtime,
                if m.game_builds.is_empty() { "not stated".into() } else { m.game_builds.join(", ") }
            ));
            out.push(format!("Requires: {}", if m.requires.is_empty() { "nothing".into() } else { m.requires.join(", ") }));
            if !m.optional.is_empty() {
                out.push(format!("Uses when it can: {}", m.optional.join(", ")));
            }
            out.push(format!("Properties ({}): {}", seen.properties.len(), seen.properties.join(", ")));
            out.push(format!("Pictures: {}, door plans: {}", seen.pictures, seen.doors));
            out.extend(seen.notes.iter().map(|n| format!("Note: {n}")));
            match &seen.refused {
                Some(why) => out.push(format!("The mod would REFUSE it: {why}")),
                None => out.push("The mod of this version would take it.".into()),
            }
        }
        ["--package", "install", folder, file] if Path::new(folder).is_dir() => {
            let seen = v2::install(Path::new(folder), Path::new(file), &capability::Table::built_in())?;
            out.push(format!(
                "Installed {} {} into {}. It is read when the game starts.",
                seen.manifest.id,
                seen.manifest.version,
                v2::packages_dir(Path::new(folder)).display()
            ));
            out.extend(seen.notes.iter().map(|n| format!("Note: {n}")));
        }
        ["--package", "install-delta", folder, file] if Path::new(folder).is_dir() => {
            let seen = v2::install_delta(Path::new(folder), Path::new(file), &capability::Table::built_in())?;
            out.push(format!("Applied the delta: {} is now {}. The previous version is kept for rollback.", seen.manifest.id, seen.manifest.version));
            out.extend(seen.notes.iter().map(|n| format!("Note: {n}")));
        }
        ["--package", "rollback", folder, id] => {
            let file = v2::rollback_delta(Path::new(folder), id)?;
            out.push(format!("Rolled {id} back to the version before the last delta ({file})."));
        }
        ["--package", "list", folder] => {
            let all = v2::installed(Path::new(folder));
            if all.is_empty() {
                out.push(format!("No packages in {}", v2::packages_dir(Path::new(folder)).display()));
            }
            for p in all {
                out.push(if p.problem.is_empty() {
                    let rb = if v2::has_rollback(Path::new(folder), &p.id) { "  [rollback available]" } else { "" };
                    format!("{:<9} {} {} by {} ({}) - {}{rb}", if p.disabled { "disabled" } else { "on" }, p.id, p.version, p.creator, p.name, p.file, rb = rb)
                } else {
                    format!("{:<9} {} - {}", "unusable", p.file, p.problem)
                });
            }
        }
        ["--package", "remove", folder, id] => {
            let file = v2::remove(Path::new(folder), id)?;
            out.push(format!("Removed {file}. What was bought from it stays in the ownership record."));
        }
        ["--package", verb @ ("enable" | "disable"), folder, id] => {
            let file = v2::set_enabled(Path::new(folder), id, *verb == "enable")?;
            out.push(format!("{id} is {}d ({file}); the game reads this when it starts, or within seconds when it is running.", verb));
        }
        ["--capabilities", "--markdown"] => out.push(capability::Table::built_in().to_markdown().trim_end().to_string()),
        ["--capabilities"] => out = capabilities_for(None).0.to_lines(),
        ["--capabilities", folder] => {
            let (table, note) = capabilities_for(Some(Path::new(folder)));
            out = table.to_lines();
            out.extend(note);
        }
        ["--packages", ..] => out = installed::command(&args[1..])?,
        ["--import-model", ..] => out = ownmodels::command(&args[1..])?,
        ["--import-world", ..] => out = ownworlds::command(&args[1..])?,
        _ => return Err(PACKAGE_USAGE.to_string()),
    }
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--export" | "--import" | "--import-model" | "--import-world" | "--capabilities" | "--package" | "--packages") => {
            attach_parent_console();
            match package_command(&args) {
                Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        Some("--check") => {
            attach_parent_console();
            let folder = match args.get(1) {
                Some(f) => PathBuf::from(f),
                None => match settings::Settings::load().mod_folder {
                    Some(f) => f,
                    None => {
                        println!("usage: VodkaEdit --check <mod folder>");
                        std::process::exit(1);
                    }
                },
            };
            let folder = mod_folder_for_console(&folder);
            std::process::exit(selfcheck::run(&folder));
        }
        Some("--template") => {
            attach_parent_console();
            match (args.get(1), args.get(2)) {
                (Some(name), Some(folder)) => {
                    let folder = mod_folder_for_console(&PathBuf::from(folder));
                    std::process::exit(selfcheck::write_template(name, &folder));
                }
                _ => {
                    println!("usage: VodkaEdit --template <name> <mod folder>");
                    std::process::exit(1);
                }
            }
        }
        Some("--fake-map") => {
            attach_parent_console();
            std::process::exit(fake_map_command(&args[1..]));
        }
        Some("--map-stats") => {
            attach_parent_console();
            std::process::exit(map_stats_command(&args[1..]));
        }
        Some("--world-region") => {
            attach_parent_console();
            std::process::exit(world_region_command(&args[1..]));
        }
        Some("--render-scene") => {
            attach_parent_console();
            std::process::exit(render_scene_command(&args[1..]));
        }
        Some("--scene-info") => {
            attach_parent_console();
            std::process::exit(scene_info_command(&args[1..]));
        }
        Some("--render-scene-gl") => {
            attach_parent_console();
            std::process::exit(render_scene_gl_command(&args[1..]));
        }
        Some("--inspect-door") => {
            attach_parent_console();
            std::process::exit(inspect_door_command(&args[1..]));
        }
        Some("--find-doors") => {
            attach_parent_console();
            std::process::exit(find_doors_command(&args[1..]));
        }
        Some("--ui-world") => {
            attach_parent_console();
            let n = |i: usize| args.get(i).and_then(|s| s.parse::<f64>().ok());
            let (Some(x), Some(y), Some(z)) = (n(1), n(2), n(3)) else {
                println!("VodkaEdit --ui-world <x> <y> <z> [heading] [picture folder]");
                std::process::exit(2);
            };
            std::process::exit(app::ui_world([x, y, z], n(4).unwrap_or(0.0), args.get(5).map(std::path::Path::new)));
        }
        Some("--fly-world") => {
            attach_parent_console();
            let (Some(project), Some(name)) = (args.get(1), args.get(2)) else {
                println!("VodkaEdit --fly-world <project folder> <world> [picture folder]");
                std::process::exit(2);
            };
            let code = app::fly_world(std::path::Path::new(project), name, args.get(3).map(std::path::Path::new));
            if let Some(mb) = peak_memory_mb() {
                println!("Peak memory of this run: {mb:.0} MB");
            }
            std::process::exit(code);
        }
        Some("--ui-check") => {
            attach_parent_console();
            std::process::exit(app::ui_check(args.get(1).map(std::path::Path::new)));
        }
        Some("--photo") => {
            attach_parent_console();
            std::process::exit(photo_command(&args[1..]));
        }
        Some("--contact-sheet") => {
            attach_parent_console();
            std::process::exit(contact_sheet_command(&args[1..]));
        }
        Some("--detect") => {
            attach_parent_console();
            std::process::exit(detect_command());
        }
        Some("--build-region") => {
            attach_parent_console();
            std::process::exit(build_region_command(&args[1..]));
        }
        Some("--help") | Some("-h") => {
            attach_parent_console();
            println!("VodkaEdit [mod folder]                    open the editor");
            for line in PACKAGE_USAGE.lines() {
                println!("{line}");
            }
            println!("{}", installed::USAGE);
            println!("VodkaEdit --check [mod folder]            check the files without opening a window");
            println!("VodkaEdit --template <name> <mod folder>  write a template as a new premises file, no window");
            println!("VodkaEdit --fake-map <folder> [x y z] [--tiles N]");
            println!("                                          write made-up map tiles for the 3D view (3 by 3, or a");
            println!("                                          whole map of N by N), no window");
            println!("VodkaEdit --map-stats <folder> [--fresh]  count the map tiles and build the overview, no window");
            println!("VodkaEdit --world-region <tiles.csv> [x y r] [out.obj] [out.png]");
            println!("                                          report the placed world's extent from a reader CSV, and");
            println!("                                          optionally write a wireframe OBJ to verify it, no window");
            println!("VodkaEdit --render-scene <in.mmscene> <out.png> [size]");
            println!("                                          render a neutral world scene (geometry + textures) to a");
            println!("                                          PNG with the offscreen rasteriser, no window");
            println!("VodkaEdit --scene-info <in.mmscene>        load a world scene into the live renderer types and");
            println!("                                          report its stats, validating every mesh, no window");
            println!("VodkaEdit --render-scene-gl <in.mmscene> <out.png> [size] [eye=x,y,z,heading,pitch]");
            println!("                                          render a world scene through the ACTUAL glow renderer");
            println!("                                          (production shaders) offscreen to a PNG, no window");
            println!("VodkaEdit --find-doors <in.mmscene> [picture folder]");
            println!("VodkaEdit --inspect-door <in.mmscene | synthetic> <x> <y> <z> <heading> [out.png]");
            println!("                                          what a door is, how big, and what is behind it, no window");
            println!("VodkaEdit --ui-world <x> <y> <z> [heading] [folder]   open a place of the real world and see it load, without a window");
            println!("VodkaEdit --ui-check [picture folder]      click through the real interface on a made-up house,");
            println!("                                          off screen, and say whether it did what it should");
            println!("VodkaEdit --photo <in.mmscene> <out_prefix> [size]");
            println!("                                          photograph a scene from studio angles (front/3-4/side/top)");
            println!("                                          through the production renderer, offscreen, no window");
            println!("VodkaEdit --detect                        auto-detect the game install, build and asset cache, no window");
            println!("VodkaEdit --build-region <x> <y> [radius]");
            println!("                                          extract an authentic region into the detected build's cache");
            println!("                                          (runs the local reader), ready for the viewport to auto-load");
        }
        first => {
            let folder = first.map(PathBuf::from);
            if let Err(e) = app::run(folder) {
                eprintln!("MapMaster Studio could not start: {e}");
                std::process::exit(1);
            }
        }
    }
}

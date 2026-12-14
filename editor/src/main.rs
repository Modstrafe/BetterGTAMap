#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod checks;
mod folder;
mod geom;
mod library;
mod live;
mod mapscan;
mod model;
mod overview;
mod package;
mod preview;
mod scene3d;
mod selfcheck;
mod settings;
mod store;
mod templates;
mod terrain;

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

#[cfg(windows)]
fn attach_parent_console() {
    // A release build has no console of its own; borrow the caller's so that
    // `--check` can print. Output that is already redirected is left alone.
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(n: u32) -> *mut core::ffi::c_void;
        fn AttachConsole(pid: u32) -> i32;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: plain Win32 calls without pointers passed in.
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

/// The mod folder inside a picked game folder, said aloud when it differs.
fn mod_folder_for_console(picked: &std::path::Path) -> PathBuf {
    let r = folder::resolve(picked);
    if r.moved {
        println!("Using the mod folder {} (found in {})", r.folder.display(), picked.display());
    }
    r.folder
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--export" | "--import") => {
            attach_parent_console();
            let result = match args.as_slice() {
                [cmd, folder, id, path, creator] if cmd == "--export" => {
                    let store = store::Store::load(std::path::Path::new(folder));
                    store.premises.iter().position(|d| d.data.id == *id)
                        .ok_or_else(|| format!("Unknown property {id}"))
                        .and_then(|i| package::export(&store, i, path.as_ref(), creator))
                }
                [cmd, folder, path] if cmd == "--import" && std::path::Path::new(folder).is_dir() => {
                    let mut store = store::Store::load(folder.as_ref());
                    package::import(&mut store, path.as_ref()).map(|_| ())
                }
                _ => Err("Use --export <existing folder> <id> <file.vodka> <creator> or --import <existing folder> <file.vodka>".into()),
            };
            if let Err(e) = result { eprintln!("{e}"); std::process::exit(1); }
            println!("Property package operation succeeded. Game compatibility remains unverified.");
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
        Some("--help") | Some("-h") => {
            attach_parent_console();
            println!("VodkaEdit [mod folder]                    open the editor");
            println!("VodkaEdit --export <folder> <id> <new.vodka> <creator>");
            println!("VodkaEdit --import <folder> <file.vodka>");
            println!("VodkaEdit --check [mod folder]            check the files without opening a window");
            println!("VodkaEdit --template <name> <mod folder>  write a template as a new premises file, no window");
            println!("VodkaEdit --fake-map <folder> [x y z] [--tiles N]");
            println!("                                          write made-up map tiles for the 3D view (3 by 3, or a");
            println!("                                          whole map of N by N), no window");
            println!("VodkaEdit --map-stats <folder> [--fresh]  count the map tiles and build the overview, no window");
        }
        first => {
            let folder = first.map(PathBuf::from);
            if let Err(e) = app::run(folder) {
                eprintln!("VodkaEdit could not start: {e}");
                std::process::exit(1);
            }
        }
    }
}

//! `VodkaEdit --check <folder>`: loads everything the editor would load, runs
//! the checks and prints a summary, without opening a window.
//! Exit code 0: no errors (warnings allowed); 1: errors or unreadable files.

use crate::checks::{check_premises, check_vehicle, Issue, Severity};
use crate::library::Library;
use crate::settings::{settings_file, user_library_file, Settings};
use crate::store::{picture_state, Store};
use std::path::Path;

fn print_issues(issues: &[Issue], errors: &mut usize, warnings: &mut usize) {
    for i in issues {
        let tag = match i.severity {
            Severity::Error => {
                *errors += 1;
                "error  "
            }
            Severity::Warning => {
                *warnings += 1;
                "warning"
            }
        };
        println!("    {tag}  {}", i.text);
    }
}

pub fn run(folder: &Path) -> i32 {
    println!("VodkaEdit {} self-check", env!("CARGO_PKG_VERSION"));
    let settings = Settings::load();
    println!(
        "settings: {} (mod folder: {})",
        settings_file().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into()),
        settings
            .mod_folder
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not set".into())
    );
    let (lib, lib_err) = Library::load(user_library_file().as_deref());
    println!(
        "library: {} shipped models, {} of the user's ({} not tried in the game)",
        lib.builtin.len(),
        lib.user.len(),
        lib.user.iter().filter(|p| !p.tried).count()
    );
    if let Some(e) = &lib_err {
        println!("  warning: {e}");
    }
    if !folder.is_dir() {
        println!("error: {} is not a folder", folder.display());
        return 1;
    }
    println!("folder: {}", folder.display());
    let store = Store::load(folder);
    let (mut errors, mut warnings) = (0usize, 0usize);

    let pdir = store.premises_dir();
    println!("\npremises ({}):", store.premises.len());
    for (i, d) in store.premises.iter().enumerate() {
        let p = &d.data;
        let issues = check_premises(p, &store.other_premises_ids(i), &lib, picture_state(&pdir, &p.picture));
        println!(
            "  {}  id '{}', '{}', {}, {} props, ${}{}",
            d.file_name(),
            p.id,
            p.name,
            p.kind,
            p.props.len(),
            p.price,
            if p.for_sale { ", for sale" } else { "" }
        );
        print_issues(&issues, &mut errors, &mut warnings);
    }

    let vdir = store.vehicles_dir();
    println!("\nvehicles ({}):", store.vehicles.len());
    for (i, d) in store.vehicles.iter().enumerate() {
        let v = &d.data;
        let issues = check_vehicle(v, &store.other_vehicle_ids(i), picture_state(&vdir, &v.picture));
        println!("  {}  id '{}', '{}', model '{}', ${}", d.file_name(), v.id, v.name, v.model, v.price);
        print_issues(&issues, &mut errors, &mut warnings);
    }

    if !store.broken.is_empty() {
        println!("\nunreadable files ({}):", store.broken.len());
        for b in &store.broken {
            errors += 1;
            println!("  error  {}: {}", b.path.display(), b.error);
        }
    }

    let live = crate::live::read(folder, std::time::SystemTime::now());
    println!(
        "\nlive.json: {}",
        match &live {
            crate::live::Status::Missing => "missing (the game is not running)".to_string(),
            crate::live::Status::Stale => "stale (older than 5 s: the game is not running)".to_string(),
            crate::live::Status::Unreadable => "fresh but unreadable".to_string(),
            crate::live::Status::Fresh(l) => format!(
                "fresh, {} at [{:.1}, {:.1}, {:.1}]",
                if l.in_world { "in the world" } else { "not in the world" },
                l.position[0],
                l.position[1],
                l.position[2]
            ),
        }
    );
    println!("\nsummary: {errors} error(s), {warnings} warning(s)");
    if errors > 0 {
        1
    } else {
        0
    }
}

/// `VodkaEdit --template <name> <folder>`: writes one of the templates into
/// `<folder>\premises`, the way "New from template…" followed by Save does,
/// and prints the file's path. No window. Exit code 0 when the file is written.
pub fn write_template(name: &str, folder: &Path) -> i32 {
    use crate::model::unique_id;
    use crate::store::Doc;
    use crate::templates::TEMPLATES;

    let Some(template) = TEMPLATES.iter().find(|t| t.name.eq_ignore_ascii_case(name)) else {
        let names: Vec<&str> = TEMPLATES.iter().map(|t| t.name).collect();
        println!("no template is called \"{name}\"; there are: {}", names.join(", "));
        return 1;
    };
    let (lib, _) = Library::load(user_library_file().as_deref());
    let mut store = Store::load(folder);
    let mut data = (template.build)(&lib);
    let id = {
        let taken: Vec<&str> = store.premises.iter().map(|d| d.data.id.as_str()).collect();
        unique_id(&data.id, &taken)
    };
    data.id = id;
    store.premises.push(Doc::new_unsaved(data));
    match store.save_premises(store.premises.len() - 1) {
        Ok(path) => {
            println!("written: {}", path.display());
            0
        }
        Err(e) => {
            println!("{e}");
            1
        }
    }
}

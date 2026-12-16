use super::v2::*;
use crate::{
    capability::{Status, Table},
    library::{LibProp, Library},
    model::{Door, Premises},
    store::{Doc, Store},
    templates::TEMPLATES,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

fn lib() -> Library {
    Library::load(None).0
}

fn workshop() -> Premises {
    let mut p = (TEMPLATES[0].build)(&lib());
    p.notes = "private drafting notes".into();
    p
}

fn project(root: &Path, list: Vec<Premises>) -> Store {
    let mut store = Store::load(root);
    for p in list {
        store.premises.push(Doc::new_unsaved(p));
    }
    store
}

fn meta(id: &str) -> Meta {
    Meta { id: id.into(), name: "Test package".into(), version: "1.2.0".into(), creator: "Test".into(), description: "For tests".into(), ..Default::default() }
}

fn exported(store: &Store, indices: &[usize], file: &Path) -> Summary {
    export(store, indices, file, &meta("test.pack"), &lib(), &Table::built_in()).unwrap()
}

fn json_of(pkg: &Opened, path: &str) -> Value {
    serde_json::from_slice(&pkg.find(path).unwrap().data).unwrap()
}

#[test]
fn what_a_package_needs_and_refuses_goes_out_with_it() {
    let d = tempfile::tempdir().unwrap();
    let store = project(d.path(), vec![workshop()]);
    let file = d.path().join("a.mmgta");
    let m = Meta { dependencies: vec![("x.y".into(), "2.0".into()), ("z".into(), String::new())], conflicts: vec!["w".into()], ..meta("test.pack") };
    export(&store, &[0], &file, &m, &lib(), &Table::built_in()).unwrap();
    let back = open(&std::fs::read(&file).unwrap()).unwrap().manifest;
    assert_eq!((back.dependencies, back.conflicts), (m.dependencies.clone(), m.conflicts.clone()));
    let bad = Meta { conflicts: vec!["X.Y".into()], ..m };
    assert!(export(&store, &[0], &file, &bad, &lib(), &Table::built_in()).unwrap_err().contains("both"));
}

#[test]
fn checksums_and_paths() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    for good in ["manifest.json", "commerce/properties.json", "photography/prop.a-b_c.png", "a/b/c/d.e"] {
        assert!(safe_path(good), "{good}");
    }
    for bad in [
        "", "/a", "a/", "a//b", "..", "a/../b", "a/./b", "a\\b", "C:/a", "a:b", "a b", "a/b.", "...", "é.json", "a\0b", "nul?", "a*b",
    ] {
        assert!(!safe_path(bad), "{bad:?}");
    }
    assert!(!safe_path(&"a".repeat(201)));
    assert_eq!(compare_versions("0.2.0", "0.2"), std::cmp::Ordering::Equal);
    assert_eq!(compare_versions("0.10.0", "0.9.9"), std::cmp::Ordering::Greater);
    assert_eq!(compare_versions("1.0.0-rc1", "1.0.1"), std::cmp::Ordering::Less);
}

#[test]
fn a_zip_reads_back_and_damage_is_noticed() {
    let entries = vec![
        Entry { path: "a.txt".into(), data: b"first".to_vec() },
        Entry { path: "dir/b.bin".into(), data: (0..=255u8).collect() },
        Entry { path: "empty".into(), data: Vec::new() },
    ];
    let bytes = write_zip(&entries);
    assert_eq!(read_zip(&bytes).unwrap(), entries);
    assert_eq!(write_zip(&entries), bytes, "the same content gives the same bytes");
    assert_eq!(read_zip(&write_zip(&[])).unwrap(), Vec::<Entry>::new());

    // Cut anywhere: an error, never a panic, never a part of the content.
    for cut in 0..bytes.len() {
        assert!(read_zip(&bytes[..cut]).is_err(), "cut at {cut}");
    }
    // One wrong bit anywhere: an error, or the content exactly as it was.
    for at in 0..bytes.len() {
        for bit in 0..8 {
            let mut damaged = bytes.clone();
            damaged[at] ^= 1 << bit;
            if let Ok(read) = read_zip(&damaged) {
                let same_data = read.iter().map(|e| &e.data).eq(entries.iter().map(|e| &e.data));
                assert!(same_data, "byte {at} bit {bit} changed the content unnoticed");
            }
        }
    }
    // Things a package never has.
    let mut twice = entries.clone();
    twice.push(Entry { path: "A.TXT".into(), data: Vec::new() });
    assert!(read_zip(&write_zip(&twice)).unwrap_err().contains("twice"));
    let unsafe_name = write_zip(&[Entry { path: "../up.txt".into(), data: Vec::new() }]);
    assert!(read_zip(&unsafe_name).unwrap_err().contains("unsafe"));
    let mut compressed = bytes.clone();
    let central = compressed.windows(4).position(|w| w == [0x50, 0x4b, 0x01, 0x02]).unwrap();
    compressed[central + 10] = 8;
    assert!(read_zip(&compressed).unwrap_err().contains("compressed"));
    let mut encrypted = bytes.clone();
    encrypted[central + 8] = 1;
    assert!(read_zip(&encrypted).unwrap_err().contains("encrypted"));
    assert!(read_zip(b"{\"manifest\":{}}").is_err());
}

#[test]
fn an_export_holds_the_property_its_picture_and_its_doors() {
    let root = tempfile::tempdir().unwrap();
    let mut p = workshop();
    p.picture = "source.jpg".into();
    p.doors.push(Door::new("Front door", [1.5, -2.0, 0.0]));
    p.doors.push({
        let mut d = Door::new("Back", [0.0, 4.0, 0.0]);
        d.locked = true;
        d
    });
    p.extra.insert("someone_elses_field".into(), json!(42));
    let store = project(root.path(), vec![p.clone()]);
    fs::create_dir_all(store.premises_dir()).unwrap();
    image::RgbImage::new(10, 12).save(store.premises_dir().join("source.jpg")).unwrap();

    let file = root.path().join("out.vodka");
    let summary = exported(&store, &[0], &file);
    assert_eq!((summary.properties, summary.pictures, summary.doors), (1, 1, 2));
    assert!(summary.notes.iter().any(|n| n.contains("door.access")), "{:?}", summary.notes);
    assert!(summary.notes.iter().any(|n| n.contains("left out")), "{:?}", summary.notes);

    let bytes = fs::read(&file).unwrap();
    assert_eq!(bytes.len(), summary.bytes);
    assert!(looks_like_v2(&bytes));
    let pkg = open(&bytes).unwrap();
    let m = &pkg.manifest;
    let caps = Table::built_in();
    assert_eq!((m.id.as_str(), m.version.as_str(), m.creator.as_str()), ("test.pack", "1.2.0", "Test"));
    assert_eq!(m.runtime, caps.runtime);
    assert_eq!(m.game_builds, vec![caps.builds[0].id.clone()]);
    assert_eq!(m.requires, ["estate.listing", "world.props"]);
    assert_eq!(m.optional, ["door.access"]);
    assert_eq!(
        pkg.entries.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
        ["commerce/properties.json", "photography/prop.workshop_yard.png", "doors/definitions.json"]
    );

    // The property as the mod reads it: no drafting notes, no door plans, no foreign fields.
    let text = String::from_utf8(pkg.find("commerce/properties.json").unwrap().data.clone()).unwrap();
    assert!(!text.contains("private drafting notes") && !text.contains("someone_elses_field"));
    let property = &json_of(&pkg, "commerce/properties.json")["properties"][0];
    assert_eq!(property["id"], "prop.workshop_yard");
    assert_eq!(property["picture"], "photography/prop.workshop_yard.png");
    assert_eq!(property["price"], 4500);
    assert_eq!(property["props"].as_array().unwrap().len(), p.props.len());
    assert!(property.get("doors").is_none() && property.get("notes").is_none());

    let picture = &pkg.find("photography/prop.workshop_yard.png").unwrap().data;
    let decoded = image::load_from_memory(picture).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (512, 512));

    let doors = json_of(&pkg, "doors/definitions.json");
    assert_eq!(doors["format"], 1);
    assert_eq!(doors["doors"][0], json!({"property": "prop.workshop_yard", "label": "Front door", "offset": [1.5, -2.0, 0.0], "locked": false}));
    assert_eq!(doors["doors"][1]["locked"], true);

    // Nothing of the creator's machine travels.
    let whole = String::from_utf8_lossy(&bytes);
    assert!(!whole.contains(&root.path().display().to_string()) && !whole.contains("source.jpg"));

    // The same project gives the same file, and an existing file is replaced.
    exported(&store, &[0], &file);
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[test]
fn a_picture_taken_of_the_games_models_stays_here() {
    let root = tempfile::tempdir().unwrap();
    let mut p = workshop();
    p.picture = "taken.png".into();
    p.extra.insert(crate::app::snapshot::TAKEN.into(), json!("taken.png"));
    // One chosen later than the taken one is the creator's own.
    let mut own = Premises { id: "prop.own".into(), picture: "own.png".into(), ..p.clone() };
    own.position[0] += 50.0;
    let store = project(root.path(), vec![p, own]);
    fs::create_dir_all(store.premises_dir()).unwrap();
    for name in ["taken.png", "own.png"] {
        image::RgbImage::new(8, 8).save(store.premises_dir().join(name)).unwrap();
    }
    let file = root.path().join("out.vodka");
    let summary = exported(&store, &[0, 1], &file);
    assert_eq!((summary.properties, summary.pictures), (2, 1));
    assert!(summary.notes.iter().any(|n| n.contains("game's own models")) && !summary.notes.iter().any(|n| n.contains("does not know")), "{:?}", summary.notes);
    let pkg = open(&fs::read(&file).unwrap()).unwrap();
    let v = json_of(&pkg, "commerce/properties.json");
    assert!(v["properties"][0].get("picture").is_none_or(|p| p == "") && v["properties"][1]["picture"] == "photography/prop.own.png", "{v}");
    assert!(!v.to_string().contains(crate::app::snapshot::TAKEN));
}

#[test]
fn an_export_refuses_what_could_not_work() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("out.vodka");
    let caps = Table::built_in();
    let mut odd = workshop();
    odd.id = "prop.odd".into();
    odd.props[0].model = "prop_nobody_tried".into();
    let store = project(root.path(), vec![workshop(), odd]);
    let go = |indices: &[usize], path: &Path, meta: &Meta, lib: &Library, caps: &Table| export(&store, indices, path, meta, lib, caps);

    assert!(go(&[0], &root.path().join("out.zip"), &meta("a"), &lib(), &caps).unwrap_err().contains(".vodka"));
    assert!(go(&[], &file, &meta("a"), &lib(), &caps).is_err());
    assert!(go(&[7], &file, &meta("a"), &lib(), &caps).is_err());
    assert!(go(&[0, 0], &file, &meta("a"), &lib(), &caps).unwrap_err().contains("twice"));
    assert!(go(&[0], &file, &meta("bad id"), &lib(), &caps).unwrap_err().contains("package ID"));
    assert!(go(&[0], &file, &Meta { creator: "  ".into(), ..meta("a") }, &lib(), &caps).unwrap_err().contains("creator"));
    assert!(go(&[0; 17], &file, &meta("a"), &lib(), &caps).unwrap_err().contains("at most 16"));

    // A model nobody has seen appear does not travel...
    assert!(go(&[1], &file, &meta("a"), &lib(), &caps).unwrap_err().contains("not marked as tried"));
    // ...until the creator's own library says it was tried.
    let mut own = lib();
    own.user.push(LibProp { model: "prop_nobody_tried".into(), label: String::new(), category: "other".into(), size: [1.0, 1.0], tried: false });
    assert!(go(&[1], &file, &meta("a"), &own, &caps).is_err());
    own.user[0].tried = true;
    go(&[1], &file, &meta("a"), &own, &caps).unwrap();
    fs::remove_file(&file).unwrap();

    // What the mod cannot do, a package is not made for.
    let mut no_props = caps.clone();
    no_props.list.iter_mut().find(|c| c.id == "world.props").unwrap().status = Status::Unsupported;
    assert!(go(&[0], &file, &meta("a"), &lib(), &no_props).unwrap_err().contains("world.props"));

    // A picture that is not beside the property file.
    let mut away = workshop();
    away.picture = "..\\elsewhere.png".into();
    let store = project(root.path(), vec![away]);
    assert!(export(&store, &[0], &file, &meta("a"), &lib(), &caps).unwrap_err().contains("picture"));
    assert!(!file.exists(), "a refused export writes nothing");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0, "and leaves no temporary file");
}

#[test]
fn several_properties_travel_together_and_come_back_whole() {
    let root = tempfile::tempdir().unwrap();
    let mut second = workshop();
    second.id = "prop.second".into();
    second.name = "Second yard".into();
    second.picture = "second.png".into();
    second.doors.push(Door::new("Gate", [3.0, 0.0, 0.0]));
    let source = project(root.path(), vec![workshop(), second]);
    fs::create_dir_all(source.premises_dir()).unwrap();
    image::RgbImage::new(40, 20).save(source.premises_dir().join("second.png")).unwrap();
    let file = root.path().join("two.vodka");
    let summary = exported(&source, &[0, 1], &file);
    assert_eq!((summary.properties, summary.pictures, summary.doors), (2, 1, 1));

    let other = tempfile::tempdir().unwrap();
    let mut target = Store::load(other.path());
    let added = super::import(&mut target, &file).unwrap();
    assert_eq!(added, [0, 1]);
    let loaded = Store::load(other.path());
    assert_eq!(loaded.premises.len(), 2);
    let back = loaded.premises.iter().find(|d| d.data.id == "prop.second").unwrap();
    assert_eq!(back.data.props, source.premises[1].data.props);
    assert_eq!(back.data.doors, source.premises[1].data.doors);
    assert_eq!(back.data.picture, "package-prop.second.png");
    assert_eq!(image::image_dimensions(loaded.premises_dir().join(&back.data.picture)).unwrap(), (512, 512));
    assert!(back.data.notes.is_empty());
    assert!(!target.premises[0].is_dirty());

    // A second import is refused whole and changes nothing.
    let before: Vec<_> = fs::read_dir(loaded.premises_dir()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(super::import(&mut target, &file).unwrap_err().contains("already exists"));
    let after: Vec<_> = fs::read_dir(loaded.premises_dir()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(before.len(), after.len());

    // All or none: the second property cannot get its file, so the first is taken back.
    let third = tempfile::tempdir().unwrap();
    let mut target = Store::load(third.path());
    let dir = target.premises_dir();
    fs::create_dir_all(dir.join("package-prop.second.json")).unwrap();
    assert!(super::import(&mut target, &file).is_err());
    assert!(target.premises.is_empty());
    assert!(!dir.join("package-prop.workshop_yard.json").exists());
    assert!(!dir.join("package-prop.second.png").exists());
}

fn packed(manifest: Manifest, properties: Value) -> Vec<u8> {
    build(manifest, &[Entry { path: "commerce/properties.json".into(), data: properties.to_string().into_bytes() }])
}

fn plain_manifest() -> Manifest {
    let caps = Table::built_in();
    Manifest {
        id: "someone.thing".into(),
        name: "Thing".into(),
        version: "1.0.0".into(),
        creator: "Someone".into(),
        runtime: caps.runtime.clone(),
        game_builds: vec![caps.builds[0].id.clone()],
        requires: vec!["estate.listing".into()],
        ..Default::default()
    }
}

#[test]
fn a_changed_or_foreign_package_is_refused() {
    let one = json!({"properties": [workshop().to_json()]});
    let good = packed(plain_manifest(), one.clone());
    let pkg = open(&good).unwrap();
    assert_eq!(pkg.manifest.files.len(), 1);

    // An entry changed after the package was made: the archive is rebuilt
    // around the new content, so only the manifest's hash can notice.
    let mut entries = read_zip(&good).unwrap();
    entries[1].data = one.to_string().replace("4500", "1").into_bytes();
    assert!(open(&write_zip(&entries)).unwrap_err().contains("another size"));
    let mut entries = read_zip(&good).unwrap();
    entries[1].data = one.to_string().replace("4500", "9999").into_bytes();
    assert!(open(&write_zip(&entries)).unwrap_err().contains("SHA-256"));
    // An entry the manifest does not list, and one it lists that is gone.
    let mut entries = read_zip(&good).unwrap();
    entries.push(Entry { path: "extra.bin".into(), data: vec![1] });
    assert!(open(&write_zip(&entries)).unwrap_err().contains("other entries"));
    let mut entries = read_zip(&good).unwrap();
    entries.truncate(1);
    assert!(open(&write_zip(&entries)).is_err());
    assert!(open(&write_zip(&[])).unwrap_err().contains("manifest.json"));

    for (change, word) in [
        (r#""schema": 2"#, "schema"),
        (r#""id": "someone.thing""#, "\"id\""),
        (r#""creator": "Someone""#, "creator"),
        (r#""version": "1.0.0""#, "version"),
    ] {
        let mut entries = read_zip(&good).unwrap();
        let text = String::from_utf8(entries[0].data.clone()).unwrap();
        assert!(text.contains(change), "{change} in {text}");
        let key = change.split(':').next().unwrap();
        entries[0].data = text.replace(change, &format!("{key}: \"\"")).into_bytes();
        assert!(open(&write_zip(&entries)).unwrap_err().contains(word), "{change}");
    }
}

#[test]
fn inspecting_says_what_the_mod_would_do() {
    let caps = Table::built_in();
    let one = json!({"properties": [workshop().to_json()]});
    let seen = inspect(&packed(plain_manifest(), one.clone()), &caps).unwrap();
    assert_eq!(seen.properties, ["prop.workshop_yard"]);
    assert_eq!(seen.refused, None);

    let newer = Manifest { runtime: "99.0.0".into(), ..plain_manifest() };
    assert!(inspect(&packed(newer, one.clone()), &caps).unwrap().refused.unwrap().contains("99.0.0"));
    let other_game = Manifest { game_builds: vec!["0000000000000000".into()], ..plain_manifest() };
    assert!(inspect(&packed(other_game, one.clone()), &caps).unwrap().refused.unwrap().contains("0000000000000000"));
    let needs_doors = Manifest { requires: vec!["estate.listing".into(), "door.access".into()], ..plain_manifest() };
    assert!(inspect(&packed(needs_doors, one.clone()), &caps).unwrap().refused.unwrap().contains("door.access"));
    let from_the_future = Manifest { requires: vec!["teleport.moon".into()], ..plain_manifest() };
    assert!(inspect(&packed(from_the_future, one.clone()), &caps).unwrap().refused.unwrap().contains("teleport.moon"));
    let any_game = Manifest { game_builds: Vec::new(), ..plain_manifest() };
    let seen = inspect(&packed(any_game, one.clone()), &caps).unwrap();
    assert!(seen.refused.is_none() && seen.notes.iter().any(|n| n.contains("any build")));

    // Sections the mod does not act on are named, not passed over in silence.
    let extra = build(
        plain_manifest(),
        &[
            Entry { path: "commerce/properties.json".into(), data: one.to_string().into_bytes() },
            Entry { path: "vehicles/presets.json".into(), data: b"{}".to_vec() },
            Entry { path: "doors/definitions.json".into(), data: br#"{"format":1,"doors":[{"property":"prop.workshop_yard","label":"x","offset":[0,0,0],"locked":false}]}"#.to_vec() },
        ],
    );
    let seen = inspect(&extra, &caps).unwrap();
    assert_eq!(seen.doors, 1);
    assert!(seen.notes.iter().any(|n| n.contains("vehicles/presets.json")));
    assert!(seen.notes.iter().any(|n| n.contains("door plan")));
}

#[test]
fn a_package_is_installed_switched_off_and_removed() {
    let caps = Table::built_in();
    let work = tempfile::tempdir().unwrap();
    let mod_folder = work.path().join("VodkaShop");
    fs::create_dir(&mod_folder).unwrap();
    let file = work.path().join("thing.vodka");
    fs::write(&file, packed(plain_manifest(), json!({"properties": [workshop().to_json()]}))).unwrap();

    assert!(installed(&mod_folder).is_empty());
    let seen = install(&mod_folder, &file, &caps).unwrap();
    assert_eq!(seen.manifest.id, "someone.thing");
    let placed = packages_dir(&mod_folder).join("someone.thing.mmgta");
    assert_eq!(fs::read(&placed).unwrap(), fs::read(&file).unwrap());
    assert!(install(&mod_folder, &file, &caps).unwrap_err().contains("installed already"));

    let list = installed(&mod_folder);
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].id.as_str(), list[0].disabled, list[0].problem.as_str()), ("someone.thing", false, ""));

    assert_eq!(set_enabled(&mod_folder, "someone.thing", false).unwrap(), "someone.thing.mmgta");
    assert!(!placed.exists());
    let list = installed(&mod_folder);
    assert_eq!((list[0].file.as_str(), list[0].disabled), ("disabled/someone.thing.mmgta", true));
    // Installing it again while it is switched off would give two of them.
    assert!(install(&mod_folder, &file, &caps).is_err());
    set_enabled(&mod_folder, "someone.thing", false).unwrap(); // already off: nothing to do
    set_enabled(&mod_folder, "someone.thing", true).unwrap();
    assert!(placed.exists());

    assert_eq!(remove(&mod_folder, "someone.thing").unwrap(), "someone.thing.mmgta");
    assert!(installed(&mod_folder).is_empty());
    assert!(remove(&mod_folder, "someone.thing").is_err());

    // What the mod would refuse is not put in; a damaged file is listed as such.
    let newer = work.path().join("newer.vodka");
    fs::write(&newer, packed(Manifest { runtime: "99.0.0".into(), ..plain_manifest() }, json!({"properties": []}))).unwrap();
    assert!(install(&mod_folder, &newer, &caps).unwrap_err().contains("refuse"));
    fs::write(packages_dir(&mod_folder).join("junk.vodka"), b"not a package").unwrap();
    let list = installed(&mod_folder);
    assert_eq!(list.len(), 1);
    assert!(list[0].id.is_empty() && !list[0].problem.is_empty());
}

// ---- PKG-01: the .mmgta superset -------------------------------------------------------

#[test]
fn both_extensions_export_and_are_marked_mmgta() {
    let root = tempfile::tempdir().unwrap();
    let store = project(root.path(), vec![workshop()]);
    // The product extension, the legacy one, and a mixed-case variant all write.
    for name in ["out.mmgta", "out.vodka", "OUT.MMGTA"] {
        assert!(is_package_path(&root.path().join(name)), "{name}");
        let file = root.path().join(name);
        exported(&store, &[0], &file);
        let pkg = open(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(pkg.manifest.format, FORMAT, "{name}");
        assert!(!pkg.manifest.is_delta(), "{name}");
    }
    // A path with no package extension is refused, and the message still names .vodka.
    let err = export(&store, &[0], &root.path().join("out.zip"), &meta("x"), &lib(), &Table::built_in()).unwrap_err();
    assert!(err.contains(".mmgta") && err.contains(".vodka"), "{err}");
    assert!(!is_package_path(&root.path().join("out.zip")));
}

#[test]
fn from_json_tolerates_a_legacy_manifest_without_format_or_base() {
    // A schema-2 manifest written before the marker existed: no "format", no "base".
    let mut v = plain_manifest().to_json();
    let obj = v.as_object_mut().unwrap();
    obj.remove("format");
    obj.remove("base");
    let back = Manifest::from_json(&v.to_string().into_bytes()).unwrap();
    assert_eq!(back.format, "");
    assert!(!back.is_delta());
    assert_eq!(back.id, "someone.thing");
}

#[test]
fn a_delta_round_trips_and_is_refused_not_taken_as_a_full_package() {
    let caps = Table::built_in();
    // A delta patches its own package forward: same id, a newer version.
    let m = Manifest { version: "2.0.0".into(), base: Some(("someone.thing".into(), "1.0.0".into())), format: FORMAT.into(), ..plain_manifest() };
    // The base survives a JSON round-trip and marks the package a delta.
    let back = Manifest::from_json(&m.to_json().to_string().into_bytes()).unwrap();
    assert_eq!(back.base, Some(("someone.thing".into(), "1.0.0".into())));
    assert!(back.is_delta());
    // A built delta is recognized and refused by the full-package install path,
    // never silently read as full.
    let bytes = packed(m, json!({"properties": []}));
    let seen = inspect(&bytes, &caps).unwrap();
    assert!(seen.refused.as_deref().unwrap_or("").contains("delta"), "{:?}", seen.refused);
    let work = tempfile::tempdir().unwrap();
    let mod_folder = work.path().join("VodkaShop");
    fs::create_dir(&mod_folder).unwrap();
    let file = work.path().join("delta.mmgta");
    fs::write(&file, &bytes).unwrap();
    assert!(install(&mod_folder, &file, &caps).unwrap_err().contains("refuse"));
    // A manifest naming an unusable base id is rejected on open.
    let mut bad = plain_manifest().to_json();
    bad.as_object_mut().unwrap().insert("base".into(), json!({"id": "bad id", "version": "1"}));
    assert!(Manifest::from_json(&bad.to_string().into_bytes()).unwrap_err().contains("base"));
    // So is a delta whose base is not an older version of itself.
    let mut sideways = plain_manifest().to_json();
    sideways.as_object_mut().unwrap().insert("base".into(), json!({"id": "another.pack", "version": "1"}));
    assert!(Manifest::from_json(&sideways.to_string().into_bytes()).unwrap_err().contains("patches its own"));
}

#[test]
fn export_writes_a_delta_when_meta_names_a_base() {
    let root = tempfile::tempdir().unwrap();
    let store = project(root.path(), vec![workshop()]);
    let file = root.path().join("delta.mmgta");
    // meta("test.pack") is version 1.2.0; the delta patches an earlier 1.0.0.
    let m = Meta { base: Some(("test.pack".into(), "1.0.0".into())), ..meta("test.pack") };
    export(&store, &[0], &file, &m, &lib(), &Table::built_in()).unwrap();
    let pkg = open(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(pkg.manifest.base, Some(("test.pack".into(), "1.0.0".into())));
    // A delta must patch its own package: a different base id is refused.
    let bad = Meta { base: Some(("other.pack".into(), "1.0.0".into())), ..meta("test.pack") };
    assert!(export(&store, &[0], &file, &bad, &lib(), &Table::built_in()).unwrap_err().contains("base ID"));
    // And its version must move forward from the base.
    let stale = Meta { version: "1.0.0".into(), base: Some(("test.pack".into(), "1.0.0".into())), ..meta("test.pack") };
    assert!(export(&store, &[0], &file, &stale, &lib(), &Table::built_in()).unwrap_err().contains("newer"));
}

// ---- PKG-01: delta merge, transactional install, rollback ------------------------------

/// A clearly SYNTHETIC format-1 property value with the given id and name.
fn prop(id: &str, name: &str) -> Value {
    let mut p = workshop();
    p.id = id.into();
    p.name = name.into();
    p.to_json()
}

/// A full base package of `someone.thing` at version 1.0.0 holding the props.
fn base_package(props: Value) -> Vec<u8> {
    packed(plain_manifest(), json!({ "properties": props }))
}

/// A delta of `someone.thing` from 1.0.0 to `version`, overriding/adding `props`
/// and removing `removes`.
fn delta_package(version: &str, props: Value, removes: Value) -> Vec<u8> {
    let m = Manifest { version: version.into(), base: Some(("someone.thing".into(), "1.0.0".into())), format: FORMAT.into(), ..plain_manifest() };
    build(m, &[Entry { path: "commerce/properties.json".into(), data: json!({ "properties": props, "removes": removes }).to_string().into_bytes() }])
}

fn merged_prop_ids(bytes: &[u8]) -> Vec<String> {
    let pkg = open(bytes).unwrap();
    json_of(&pkg, "commerce/properties.json")["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn apply_delta_overrides_adds_and_removes_properties() {
    let base = open(&base_package(json!([prop("someone.a", "A"), prop("someone.b", "B")]))).unwrap();
    // Override A, add C, remove B.
    let delta = open(&delta_package("2.0.0", json!([prop("someone.a", "A2"), prop("someone.c", "C")]), json!(["someone.b"]))).unwrap();
    let merged = apply_delta(&base, &delta).unwrap();

    let mut ids = merged_prop_ids(&merged);
    ids.sort();
    assert_eq!(ids, vec!["someone.a", "someone.c"], "B removed, C added, A kept");
    // A carries the delta's content, and the result is a full package at 2.0.0.
    let pkg = open(&merged).unwrap();
    let a = json_of(&pkg, "commerce/properties.json")["properties"].as_array().unwrap().iter().find(|p| p["id"] == "someone.a").unwrap().clone();
    assert_eq!(a["name"], "A2");
    assert_eq!(pkg.manifest.version, "2.0.0");
    assert!(!pkg.manifest.is_delta(), "the merge result is full, not a delta");
    assert_eq!(pkg.manifest.format, FORMAT);
}

#[test]
fn apply_delta_refuses_a_mismatched_or_removing_what_is_absent() {
    // A delta built for version 1.0.0 cannot apply to a base at 1.5.0.
    let newer_base = open(&packed(Manifest { version: "1.5.0".into(), ..plain_manifest() }, json!({ "properties": [prop("someone.a", "A")] }))).unwrap();
    let delta = open(&delta_package("2.0.0", json!([prop("someone.a", "A2")]), json!([]))).unwrap();
    assert!(apply_delta(&newer_base, &delta).unwrap_err().contains("version"));
    // Removing a property the base does not have is an error, not a silent no-op.
    let base = open(&base_package(json!([prop("someone.a", "A")]))).unwrap();
    let bad = open(&delta_package("2.0.0", json!([]), json!(["someone.ghost"]))).unwrap();
    assert!(apply_delta(&base, &bad).unwrap_err().contains("ghost"));
}

#[test]
fn install_delta_is_transactional_and_can_be_rolled_back() {
    let caps = Table::built_in();
    let work = tempfile::tempdir().unwrap();
    let mod_folder = work.path().join("VodkaShop");
    fs::create_dir(&mod_folder).unwrap();

    // Install the base, then a delta onto it.
    let base_file = work.path().join("base.mmgta");
    fs::write(&base_file, base_package(json!([prop("someone.a", "A"), prop("someone.b", "B")]))).unwrap();
    install(&mod_folder, &base_file, &caps).unwrap();

    let delta_file = work.path().join("patch.mmgta");
    fs::write(&delta_file, delta_package("2.0.0", json!([prop("someone.a", "A2"), prop("someone.c", "C")]), json!(["someone.b"]))).unwrap();

    let seen = install_delta(&mod_folder, &delta_file, &caps).unwrap();
    assert_eq!(seen.manifest.version, "2.0.0");
    // The installed package is now the merged one, and a rollback is waiting.
    let list = installed(&mod_folder);
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].id.as_str(), list[0].version.as_str()), ("someone.thing", "2.0.0"));
    assert!(has_rollback(&mod_folder, "someone.thing"));
    let path = packages_dir(&mod_folder).join("someone.thing.mmgta");
    let mut ids = merged_prop_ids(&fs::read(&path).unwrap());
    ids.sort();
    assert_eq!(ids, vec!["someone.a", "someone.c"]);

    // Rolling back restores the exact base, and forgets the snapshot.
    rollback_delta(&mod_folder, "someone.thing").unwrap();
    assert!(!has_rollback(&mod_folder, "someone.thing"));
    let list = installed(&mod_folder);
    assert_eq!((list[0].id.as_str(), list[0].version.as_str()), ("someone.thing", "1.0.0"));
    let mut ids = merged_prop_ids(&fs::read(&path).unwrap());
    ids.sort();
    assert_eq!(ids, vec!["someone.a", "someone.b"], "the base is back, untouched");
    assert!(rollback_delta(&mod_folder, "someone.thing").unwrap_err().contains("No rollback"));

    // A delta with no base installed is refused.
    let empty = work.path().join("VodkaShopEmpty");
    fs::create_dir(&empty).unwrap();
    assert!(install_delta(&empty, &delta_file, &caps).is_err());
    // A delta whose base is at another version is refused.
    remove(&mod_folder, "someone.thing").unwrap();
    fs::write(&base_file, packed(Manifest { version: "1.9.0".into(), ..plain_manifest() }, json!({ "properties": [prop("someone.a", "A")] }))).unwrap();
    install(&mod_folder, &base_file, &caps).unwrap();
    assert!(install_delta(&mod_folder, &delta_file, &caps).unwrap_err().contains("version"));
    assert!(!has_rollback(&mod_folder, "someone.thing"), "a refused delta leaves no snapshot");
}

// ---- transitions -------------------------------------------------------------------------

/// The Workshop yard with one way in, and a package of it.
fn with_transition(root: &Path) -> (Premises, Vec<u8>, Summary) {
    let mut p = workshop();
    p.transitions = crate::transitions::parse(&json!([{
        "id": "front", "label": "Front door", "access": "owner",
        "entrance": { "offset": [4, 0, 0], "heading": 90, "radius": 1.5 },
        "inside": { "offset": [0, 0, 20], "heading": 180 },
        "exit": { "offset": [0, -3, 20], "radius": 1 },
        "someone_elses_field": 1
    }]))
    .unwrap();
    let store = project(root, vec![p.clone()]);
    let file = root.join("way.mmgta");
    let summary = exported(&store, &[0], &file);
    (p, fs::read(&file).unwrap(), summary)
}

#[test]
fn transitions_travel_in_their_own_entry() {
    let root = tempfile::tempdir().unwrap();
    let (p, bytes, summary) = with_transition(root.path());
    assert_eq!(summary.transitions, 1);
    assert!(summary.notes.iter().any(|n| n.contains("a move, not a door") && n.contains("not verified")), "{:?}", summary.notes);
    let pkg = open(&bytes).unwrap();
    assert_eq!(pkg.manifest.optional, ["interior.transition"]);
    let doc = json_of(&pkg, "interiors/transitions.json");
    assert_eq!(doc["transitions"][0]["property"], "prop.workshop_yard");
    assert_eq!(doc["transitions"][0]["entrance"], json!({ "offset": [4, 0, 0], "heading": 90, "radius": 1.5 }));
    assert!(doc["transitions"][0].get("someone_elses_field").is_none());
    assert!(json_of(&pkg, "commerce/properties.json")["properties"][0].get("transitions").is_none());

    // What the mod would do with it, with the switch on and off.
    let mut caps = Table::built_in();
    let seen = inspect(&bytes, &caps).unwrap();
    assert_eq!((seen.transitions, seen.refused), (1, None));
    let c = caps.list.iter_mut().find(|c| c.id == "interior.transition").unwrap();
    (c.status, c.note) = (Status::Unsupported, "switched off".into());
    assert!(inspect(&bytes, &caps).unwrap().notes.iter().any(|n| n.contains("not applied") && n.contains("switched off")));

    // And back into a project, as it was but for the stranger's field.
    let other = tempfile::tempdir().unwrap();
    let mut store = Store::load(other.path());
    import(&mut store, &bytes).unwrap();
    let mut expected = p.transitions.clone();
    expected[0].extra.clear();
    assert_eq!(store.premises[0].data.transitions, expected);
    assert_eq!(Store::load(other.path()).premises[0].data.transitions, expected);
}

#[test]
fn doors_of_ones_own_travel_with_their_object() {
    let root = tempfile::tempdir().unwrap();
    let mut p = workshop();
    let swing = json!({ "hinge": [-0.5, 0], "edge": [0.5, 0], "angle": 100, "radius": 2.5, "both": false });
    p.props[0].swing = Some(crate::swing::Swing::parse(&swing).unwrap());
    p.props[0].swing.as_mut().unwrap().extra.insert("creak".into(), json!(1));
    let store = project(root.path(), vec![p.clone()]);
    let file = root.path().join("door.mmgta");
    let summary = exported(&store, &[0], &file);
    assert!(summary.notes.iter().any(|n| n.starts_with("1 object(s) open like a door") && n.contains("not verified")), "{:?}", summary.notes);
    assert!(summary.notes.iter().any(|n| n.starts_with("1 field(s)")), "{:?}", summary.notes);
    let bytes = fs::read(&file).unwrap();
    let pkg = open(&bytes).unwrap();
    assert_eq!(pkg.manifest.optional, ["door.leaf"]);
    assert_eq!(json_of(&pkg, "commerce/properties.json")["properties"][0]["props"][0]["swing"], swing);
    let other = tempfile::tempdir().unwrap();
    let mut store = Store::load(other.path());
    import(&mut store, &bytes).unwrap();
    let mut expected = p.props[0].swing.clone();
    expected.as_mut().unwrap().extra.clear();
    assert_eq!(Store::load(other.path()).premises[0].data.props[0].swing, expected);
    // One the mod would refuse is refused here too.
    let wrong = json!({ "properties": [{ "format": 1, "id": "prop.a", "name": "A", "price": 1, "position": [1, 2, 3],
        "props": [{ "model": "door", "offset": [0, 0, 0], "swing": { "hinge": [0, 0], "edge": [0, 0] } }] }] });
    let bytes = build(plain_manifest(), &[Entry { path: "commerce/properties.json".into(), data: wrong.to_string().into_bytes() }]);
    assert!(inspect(&bytes, &Table::built_in()).unwrap_err().contains("cannot be a door"));
}

#[test]
fn a_wrong_transition_is_not_packaged_and_not_taken() {
    let root = tempfile::tempdir().unwrap();
    // In a project: kept as it was written, shown as an error, not exported.
    let mut v = workshop().to_json();
    v.as_object_mut().unwrap().insert("transitions".into(), json!([{ "id": "front" }]));
    let p = Premises::from_json(v.clone()).unwrap();
    assert_eq!(p.to_json()["transitions"], v["transitions"]);
    let store = project(root.path(), vec![p]);
    let file = root.path().join("bad.mmgta");
    let why = export(&store, &[0], &file, &meta("test.pack"), &lib(), &Table::built_in()).unwrap_err();
    assert!(why.contains("\"entrance\""), "{why}");
    // In a package of somebody else's.
    let property = json!({"format": 1, "id": "prop.a", "name": "A", "price": 1, "position": [1, 2, 3]});
    let pack = |list: Value| {
        build(
            plain_manifest(),
            &[
                Entry { path: "commerce/properties.json".into(), data: json!({ "properties": [property.clone()] }).to_string().into_bytes() },
                Entry { path: "interiors/transitions.json".into(), data: list.to_string().into_bytes() },
            ],
        )
    };
    let way = json!({ "property": "prop.a", "id": "front", "entrance": { "offset": [4, 0, 0] }, "inside": { "offset": [0, 0, 40] } });
    let mut stranger = way.clone();
    stranger["property"] = json!("prop.b");
    let mut homeless = way.clone();
    homeless.as_object_mut().unwrap().remove("property");
    let caps = Table::built_in();
    assert!(inspect(&pack(json!({ "transitions": [way] })), &caps).is_ok());
    for (list, part) in [
        (json!({}), "no \"transitions\" list"),
        (json!({ "transitions": [homeless] }), "\"property\""),
        (json!({ "transitions": [stranger] }), "not a property of this package"),
        (json!({ "transitions": [{ "property": "prop.a", "id": "front" }] }), "\"entrance\""),
    ] {
        let why = inspect(&pack(list), &caps).unwrap_err();
        assert!(why.contains(part), "{why}");
    }
}

#[test]
fn a_change_merges_transitions_and_dependencies() {
    let property = |id: &str| json!({"format": 1, "id": id, "name": id, "price": 1, "position": [1, 2, 3]});
    let way = |property: &str, id: &str| json!({ "property": property, "id": id, "entrance": { "offset": [4, 0, 0] }, "inside": { "offset": [0, 0, 40] } });
    let pack = |m: Manifest, properties: Value, ways: Value| {
        let bytes = build(
            m,
            &[
                Entry { path: "commerce/properties.json".into(), data: properties.to_string().into_bytes() },
                Entry { path: "interiors/transitions.json".into(), data: json!({ "format": 1, "transitions": ways }).to_string().into_bytes() },
            ],
        );
        open(&bytes).unwrap()
    };
    let base_manifest = Manifest { dependencies: vec![("a.kept".into(), "1.0".into()), ("a.raised".into(), "1.0".into())], ..plain_manifest() };
    let (id, version) = (base_manifest.id.clone(), base_manifest.version.clone());
    let base = pack(
        base_manifest,
        json!({ "properties": [property("prop.a"), property("prop.b"), property("prop.c")] }),
        json!([way("prop.a", "old1"), way("prop.a", "old2"), way("prop.b", "kept"), way("prop.c", "gone")]),
    );
    let delta = pack(
        Manifest { version: "9.0.0".into(), base: Some((id, version)), dependencies: vec![("a.raised".into(), "2.0".into())], ..plain_manifest() },
        json!({ "properties": [], "removes": ["prop.c"] }),
        json!([way("prop.a", "new")]),
    );
    let merged = open(&apply_delta(&base, &delta).unwrap()).unwrap();
    let doc = json_of(&merged, "interiors/transitions.json");
    let ids: Vec<&str> = doc["transitions"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["kept", "new"]);
    assert_eq!(merged.manifest.dependencies, [("a.kept".to_string(), "1.0".to_string()), ("a.raised".into(), "2.0".into())]);
    inspect(&apply_delta(&base, &delta).unwrap(), &Table::built_in()).unwrap();
}

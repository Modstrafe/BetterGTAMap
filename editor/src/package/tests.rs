use super::*;
use crate::{model::Door, templates::TEMPLATES};

fn workshop(root: &Path) -> Store {
    let mut store = Store::load(root);
    let mut p = (TEMPLATES[0].build)(&Library::load(None).0);
    p.notes = "private drafting notes".into();
    store.premises.push(Doc::new_unsaved(p));
    store
}

#[test]
fn round_trip_and_conflicts() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("listing.vodka");
    let source = workshop(root.path());
    export_v1(&source, 0, &file, "Test").unwrap();
    assert!(export_v1(&source, 0, &file, "Test").is_err());
    let json = fs::read_to_string(&file).unwrap();
    assert!(!json.contains("private drafting notes"));
    let mut target = Store::load(root.path());
    import(&mut target, &file).map(|_| ()).unwrap();
    assert!(import(&mut target, &file).map(|_| ()).is_err());
    let loaded = Store::load(root.path());
    assert_eq!(loaded.premises.len(), 1);
    assert_eq!(loaded.premises[0].data.props, source.premises[0].data.props);
    assert_eq!(loaded.premises[0].data.price, 4500);
    assert!(!target.premises[0].is_dirty());
    target.delete_premises(0).unwrap();
    assert!(Store::load(root.path()).premises.is_empty());
}

#[test]
fn refuses_tampering_and_unsupported_schema() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("listing.vodka");
    export_v1(&workshop(root.path()), 0, &file, "Test").unwrap();
    let mut pkg: Package = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    pkg.property["price"] = json!(1);
    assert!(verify(&serde_json::to_vec(&pkg).unwrap())
        .unwrap_err()
        .contains("integrity"));
    pkg.manifest["schema"] = json!(2);
    pkg.sha256 = digest(&pkg);
    assert!(verify(&serde_json::to_vec(&pkg).unwrap()).is_err());
    pkg.manifest["schema"] = json!(1);
    pkg.property["picture"] = json!("../other.png");
    pkg.sha256 = digest(&pkg);
    assert!(verify(&serde_json::to_vec(&pkg).unwrap()).is_err());
}

#[test]
fn local_cover_and_rollback() {
    let root = tempfile::tempdir().unwrap();
    let mut source = workshop(root.path());
    let dir = source.premises_dir();
    fs::create_dir(&dir).unwrap();
    image::RgbImage::new(10, 12)
        .save(dir.join("source.png"))
        .unwrap();
    source.premises[0].data.picture = "source.png".into();
    let file = root.path().join("listing.vodka");
    export_v1(&source, 0, &file, "Test").unwrap();
    let mut target = Store::load(root.path());
    let dest = dir.join("package-prop.workshop_yard.json");
    fs::create_dir(&dest).unwrap();
    assert!(import(&mut target, &file).map(|_| ()).is_err());
    assert!(!dir.join("package-prop.workshop_yard.png").exists());
    fs::remove_dir(dest).unwrap();
    import(&mut target, &file).map(|_| ()).unwrap();
    assert_eq!(
        image::image_dimensions(dir.join(&target.premises[0].data.picture)).unwrap(),
        (512, 512)
    );
    target.delete_premises(0).unwrap();
    import(&mut target, &file).map(|_| ()).unwrap();
    target.delete_premises(0).unwrap();
    let saved = dir.join("package-prop.workshop_yard.png");
    fs::write(&saved, b"unrelated").unwrap();
    assert!(import(&mut target, &file).map(|_| ()).is_err());
    assert_eq!(fs::read(saved).unwrap(), b"unrelated");
}

#[test]
fn rejects_unsupported_changes() {
    let root = tempfile::tempdir().unwrap();
    let mut store = workshop(root.path());
    let file = root.path().join("listing.vodka");
    store.premises[0]
        .data
        .doors
        .push(Door::new("Front", [0.; 3]));
    assert!(export_v1(&store, 0, &file, "Test").is_err());
    store.premises[0].data.doors.clear();
    store.premises[0].data.props[0].model = "unknown".into();
    assert!(export_v1(&store, 0, &file, "Test").is_err());
    assert!(!file.exists());
}

#[test]
fn runtime_catalog_conflicts_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("catalog.json"),
        include_str!("../../../mods/shop/data/catalog.json"),
    )
    .unwrap();
    assert!(check_catalog(dir.path(), "car.example_compact").is_err());
    check_catalog(dir.path(), "prop.workshop_yard").unwrap();
}

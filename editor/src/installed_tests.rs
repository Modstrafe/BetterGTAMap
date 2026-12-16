use super::*;
use crate::package::v2::{build, Entry};
use crate::txn::testing::{tree, Faulty, How};
use serde_json::json;

/// A package with these properties, as its creator would have made it.
struct Made {
    manifest: Manifest,
    properties: Vec<Value>,
    entries: Vec<Entry>,
}

fn made(id: &str, version: &str, properties: &[&str]) -> Made {
    let caps = Table::built_in();
    Made {
        manifest: Manifest {
            id: id.into(),
            name: format!("Package {id}"),
            version: version.into(),
            creator: "Test".into(),
            runtime: caps.runtime.clone(),
            game_builds: caps.builds.iter().map(|b| b.id.clone()).collect(),
            requires: vec!["estate.listing".into()],
            ..Default::default()
        },
        properties: properties.iter().map(|p| json!({"format": 1, "id": p, "name": p, "price": 100, "position": [1, 2, 3], "props": []})).collect(),
        entries: Vec::new(),
    }
}

impl Made {
    fn with(mut self, change: impl FnOnce(&mut Made)) -> Made {
        change(&mut self);
        self
    }
    fn bytes(&self) -> Vec<u8> {
        let mut entries = vec![Entry { path: "commerce/properties.json".into(), data: json!({"properties": self.properties}).to_string().into_bytes() }];
        entries.extend(self.entries.iter().cloned());
        build(self.manifest.clone(), &entries)
    }
}

/// A mod's folder as it is on a player's computer, ownership record included.
fn mod_folder() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let put = |path: &str, text: &str| {
        let p = d.path().join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    put(
        "catalog.json",
        "{ // comments and a comma too many are fine\n \"apps\": [ {\"id\": \"estate\", \"items\": [\n\
         {\"id\": \"prop.shipped\", \"type\": \"property\", \"price\": 1, /* here too */ }, {\"id\": \"no.price\", \"type\": \"property\"}, ] } ] }",
    );
    put("premises/own.json", &json!({"format": 1, "id": "prop.own", "name": "Own", "price": 5}).to_string());
    put("premises/broken.json", "{\"format\": 1, \"id\": \"prop.unpriced\", \"name\": \"x\"}");
    put("saves/slot0.json", "{\"owned\": [{\"id\": \"prop.a\"}]}");
    put("shop.json", "{}");
    d
}

fn drop_in(d: &tempfile::TempDir, name: &str, bytes: &[u8]) {
    let p = d.path().join("packages").join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn manager(d: &tempfile::TempDir) -> Manager {
    let (m, said) = Manager::open(d.path()).unwrap();
    assert_eq!(said, None);
    m
}

fn file(d: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let dir = d.path().join("downloads");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), bytes).unwrap();
    dir.join(name)
}

/// `file: state` of every package.
fn states(m: &Manager) -> Vec<(String, State)> {
    m.overview().packages.into_iter().map(|p| (p.file, p.state)).collect()
}

/// A folder with one package in each state there is. Returns what each must be.
fn one_of_each(d: &tempfile::TempDir) -> Vec<(&'static str, State)> {
    let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
    let good = made("a.good", "1.0.0", &["prop.a", "prop.a2"]).with(|m| {
        m.entries.push(Entry { path: "photography/a.png".into(), data: png });
        m.entries.push(Entry { path: "doors/definitions.json".into(), data: b"{\"doors\": [{}, {}]}".to_vec() });
        m.properties[0]["picture"] = "photography/a.png".into();
    });
    let mut cut = good.bytes();
    cut.truncate(cut.len() - 40);
    let mut changed = good.bytes();
    let at = changed.windows(8).position(|w| w == b"prop.a2\"").unwrap();
    changed[at + 6] = b'3';
    let files: Vec<(&str, Vec<u8>, State)> = vec![
        ("01-good.mmgta", good.bytes(), State::On),
        ("02-old-name.VODKA", made("a.old", "1.0.0", &["prop.old"]).bytes(), State::On),
        ("03-cut.mmgta", cut, State::Damaged),
        ("04-changed.mmgta", changed, State::Damaged),
        ("05-part.mmgta", made("a.good", "1.1.0", &[]).with(|m| m.manifest.base = Some(("a.good".into(), "1.0.0".into()))).bytes(), State::PartOnly),
        ("06-newer-mod.mmgta", made("a.newer", "1", &["prop.n"]).with(|m| m.manifest.runtime = "99.0".into()).bytes(), State::NewerModNeeded),
        ("07-build.mmgta", made("a.build", "1", &["prop.b"]).with(|m| m.manifest.game_builds = vec!["0123456789abcdef".into()]).bytes(), State::OtherGameBuild),
        ("08-cannot.mmgta", made("a.cannot", "1", &["prop.c"]).with(|m| m.manifest.requires.push("door.access".into())).bytes(), State::CannotDo),
        ("09-unknown.mmgta", made("a.unknown", "1", &["prop.u"]).with(|m| m.manifest.requires.push("made.up".into())).bytes(), State::CannotDo),
        ("10-twice.mmgta", made("a.good", "2.0.0", &["prop.t"]).bytes(), State::Twice),
        // Waits for one that comes later by name, which is there.
        ("11-waits.mmgta", made("a.waits", "1", &["prop.w"]).with(|m| m.manifest.dependencies = vec![("z.last".into(), "1.5".into())]).bytes(), State::On),
        (
            "12-missing.mmgta",
            made("a.missing", "1", &["prop.m"]).with(|m| m.manifest.dependencies = vec![("not.there".into(), String::new())]).bytes(),
            State::PackageMissing,
        ),
        (
            "13-too-old.mmgta",
            made("a.tooold", "1", &["prop.o"]).with(|m| m.manifest.dependencies = vec![("z.last".into(), "3".into())]).bytes(),
            State::PackageMissing,
        ),
        ("14-clash.mmgta", made("a.clash", "1", &["prop.k"]).with(|m| m.manifest.conflicts = vec!["a.old".into()]).bytes(), State::Incompatible),
        ("15-id-catalog.mmgta", made("a.id1", "1", &["prop.shipped"]).bytes(), State::IdTaken),
        ("16-id-premises.mmgta", made("a.id2", "1", &["prop.free1", "prop.own"]).bytes(), State::IdTaken),
        ("17-id-package.mmgta", made("a.id3", "1", &["prop.a2"]).bytes(), State::IdTaken),
        ("18-id-itself.mmgta", made("a.id4", "1", &["prop.x", "prop.x"]).bytes(), State::IdTaken),
        // Letters count: the mod tells "Prop.A" from "prop.a".
        ("19-id-letters.mmgta", made("a.id5", "1", &["Prop.A", "no.price", "prop.unpriced"]).bytes(), State::On),
        ("20-price.mmgta", made("a.bad1", "1", &["prop.p"]).with(|m| m.properties[0]["price"] = (-5).into()).bytes(), State::BadContent),
        ("21-picture.mmgta", made("a.bad2", "1", &["prop.q"]).with(|m| m.properties[0]["picture"] = "photography/none.png".into()).bytes(), State::BadContent),
        ("22-model.mmgta", made("a.bad3", "1", &["prop.r"]).with(|m| m.properties[0]["props"] = json!([{"model": "a b"}])).bytes(), State::BadContent),
        ("23-many.mmgta", made("a.bad4", "1", &["p"; 17]).bytes(), State::BadContent),
        ("24-last.mmgta", made("z.last", "2.0", &["prop.z"]).bytes(), State::On),
        (
            "25-needs-refused.mmgta",
            made("a.chain", "1", &["prop.y"]).with(|m| m.manifest.dependencies = vec![("a.missing".into(), String::new())]).bytes(),
            State::PackageMissing,
        ),
        ("disabled/off.mmgta", made("a.off", "1", &["prop.off"]).bytes(), State::Off),
        ("disabled/off-damaged.vodka", b"nothing".to_vec(), State::Off),
    ];
    for (name, bytes, _) in &files {
        drop_in(d, name, bytes);
    }
    // Not packages: the mod does not look at them.
    drop_in(d, "notes.txt", b"x");
    drop_in(d, "half.mmgta.tmp", b"x");
    drop_in(d, "deeper/inside.mmgta", b"x");
    let mut want: Vec<(&str, State)> = files.iter().map(|(n, _, s)| (*n, *s)).collect();
    want.sort_by_key(|(n, _)| (n.starts_with(OFF), *n));
    want
}

#[test]
fn each_package_is_seen_as_what_it_is() {
    let d = mod_folder();
    let want = one_of_each(&d);
    let m = manager(&d);
    let got = states(&m);
    let want: Vec<(String, State)> = want.into_iter().map(|(n, s)| (n.to_string(), s)).collect();
    assert_eq!(got, want);

    let all = m.overview();
    let of = |file: &str| all.packages.iter().find(|p| p.file.starts_with(file)).unwrap();
    let good = of("01");
    let c = good.contents.as_ref().unwrap();
    assert_eq!((good.id(), good.version(), good.name(), c.properties.len(), c.pictures, c.doors), ("a.good", "1.0.0", "Package a.good", 2, 1, 2));
    assert!(c.notes.iter().any(|n| n.contains("door plan")), "{:?}", c.notes);
    for (file, says) in [
        ("04", "checksum"),
        ("06", "99.0"),
        ("07", "0123456789abcdef"),
        ("10", "01-good.mmgta"),
        ("12", "not.there"),
        ("13", "z.last 3 or newer"),
        ("14", "02-old-name.VODKA"),
        ("15", "catalog.json"),
        ("16", "premises\\own.json"),
        ("17", "a.good"),
        ("disabled/off-damaged", "cannot be opened"),
    ] {
        assert!(of(file).reason.contains(says), "{file}: {}", of(file).reason);
    }
    assert!(of("01").reason.is_empty() && of("disabled/off.mmgta").reason.is_empty());
    assert!(!d.path().join("packages/.manager").exists(), "looking changes nothing");
}

/// The same folder with the mod's updates on, as it is shipped, and its copies of
/// what worked. Returns what each file must be.
fn with_updates(d: &tempfile::TempDir) -> Vec<(&'static str, State)> {
    fs::write(d.path().join("shop.json"), "{ // as shipped\n \"package_updates\": {\"on\": true}, \"package_live_reload\": true, }").unwrap();
    let needs = |m: &mut Made, id: &str, version: &str| m.manifest.dependencies = vec![(id.into(), version.into())];
    let files: Vec<(&str, Vec<u8>, State)> = vec![
        ("01-one.mmgta", made("a.one", "1.9", &["prop.a"]).bytes(), State::Older),
        ("02-one.mmgta", made("a.one", "1.10", &["prop.a"]).bytes(), State::On),
        ("03-one.mmgta", made("a.one", "1.10.0", &["prop.b"]).bytes(), State::Twice),
        // The higher version cannot be used: the other one is, without a copy.
        ("04-two.mmgta", made("a.two", "1", &["prop.c"]).bytes(), State::On),
        ("05-two.mmgta", made("a.two", "2", &["prop.c"]).with(|m| needs(m, "not.there", "")).bytes(), State::PackageMissing),
        // Damaged, newer than the mod, and needing what is not there: the copy.
        ("06-cut.mmgta", b"nothing".to_vec(), State::LastCopy),
        ("07-newer-mod.mmgta", made("a.four", "2", &["prop.e"]).with(|m| m.manifest.runtime = "99.0".into()).bytes(), State::LastCopy),
        ("08-needs.mmgta", made("a.five", "2", &["prop.f"]).with(|m| needs(m, "a.four", "2")).bytes(), State::LastCopy),
        // Content with the copy of what it needs.
        ("09-content.mmgta", made("a.six", "1", &["prop.g"]).with(|m| needs(m, "a.four", "1")).bytes(), State::On),
        // The copy is of another package, is no better, or takes an ID that is taken.
        ("10-other.mmgta", made("a.seven", "1", &["prop.own"]).bytes(), State::IdTaken),
        ("11-bad-copy.mmgta", b"nothing".to_vec(), State::Damaged),
        ("12-taken.mmgta", b"nothing".to_vec(), State::Damaged),
        // Another name now; its old file is gone.
        ("13-renamed.mmgta", made("a.nine", "2", &["prop.own"]).bytes(), State::LastCopy),
        ("disabled/14-off.mmgta", b"nothing".to_vec(), State::Off),
    ];
    for (name, bytes, _) in &files {
        drop_in(d, name, bytes);
    }
    for (name, m) in [
        ("06-cut.mmgta", made("a.three", "1", &["prop.d"])),
        ("07-newer-mod.mmgta", made("a.four", "1", &["prop.e"])),
        ("08-needs.mmgta", made("a.five", "1", &["prop.f"])),
        ("10-other.mmgta", made("a.eight", "1", &["prop.h"])),
        ("12-taken.mmgta", made("a.ten", "1", &["prop.own"])),
        ("old-name.mmgta", made("a.nine", "1", &["prop.i"])),
    ] {
        drop_in(d, &format!(".previous/{name}"), &m.bytes());
    }
    drop_in(d, ".previous/11-bad-copy.mmgta", b"nothing either");
    files.iter().map(|(n, _, s)| (*n, *s)).collect()
}

#[test]
fn with_updates_on_the_higher_version_or_the_last_copy_is_used() {
    let d = mod_folder();
    let want: Vec<(String, State)> = with_updates(&d).into_iter().map(|(n, s)| (n.to_string(), s)).collect();
    let m = manager(&d);
    assert_eq!(states(&m), want);
    let all = m.overview();
    assert_eq!(all.switches, Switches { live: true, updates: true });
    let reason = |file: &str| all.packages.iter().find(|p| p.file.starts_with(file)).unwrap().reason.clone();
    assert!(reason("01").contains("02-one.mmgta holds version 1.10"), "{}", reason("01"));
    assert!(reason("07").contains("99.0") && reason("07").contains("version 1, is used instead"), "{}", reason("07"));
    // A damaged update put in by hand: the offer still says no to it.
    let bad = file(&d, "bad.mmgta", &made("a.one", "3", &["prop.a"]).with(|m| m.manifest.runtime = "99.0".into()).bytes());
    assert_eq!(m.offer(&bad).unwrap().state, State::NewerModNeeded);
}

/// The mod's own code judges the same folder. Needs `property_contract` built
/// from this repository; the release job and tools\release.ps1 give its path.
#[test]
fn the_mod_says_the_same() {
    let Some(program) = std::env::var_os("MAPMASTER_CONTRACT") else {
        println!("left out: MAPMASTER_CONTRACT does not name property_contract");
        return;
    };
    for make in [one_of_each, with_updates] {
        let d = mod_folder();
        agrees(&program, &d, make(&d));
    }
}

fn agrees(program: &std::ffi::OsStr, d: &tempfile::TempDir, want: Vec<(&'static str, State)>) {
    let out = std::process::Command::new(program).arg("--mod-folder").arg(d.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let theirs: Vec<(&str, &str)> =
        report["packages"].as_array().unwrap().iter().map(|p| (p["file"].as_str().unwrap(), p["state"].as_str().unwrap())).collect();
    let ours: Vec<(&str, &str)> = want
        .iter()
        .map(|(n, s)| {
            (
                *n,
                match s {
                    State::On | State::LastCopy => "active",
                    State::Off => "disabled",
                    _ => "refused",
                },
            )
        })
        .collect();
    assert_eq!(ours, theirs);
    let copies: Vec<&str> = report["packages"].as_array().unwrap().iter().filter(|p| p["previous"] == true).map(|p| p["file"].as_str().unwrap()).collect();
    assert_eq!(copies, want.iter().filter(|w| w.1 == State::LastCopy).map(|w| w.0).collect::<Vec<_>>());
    // And what it wrote down is shown beside.
    fs::write(d.path().join("packages-state.json"), &out.stdout).unwrap();
    let all = manager(d).overview();
    let told = |file: &str| all.packages.iter().find(|p| p.file.starts_with(file)).unwrap().last_run.clone().unwrap();
    if want[0].1 == State::On {
        assert_eq!(told("01"), "taken");
        assert!(told("15").contains("is taken by the mod's catalog"), "{}", told("15"));
    } else {
        assert!(told("01").contains("an older version"), "{}", told("01"));
    }
}

#[test]
fn in_off_on_out_and_back() {
    let d = mod_folder();
    let m = manager(&d);
    let saves = tree(&d.path().join("saves"));
    let one = file(&d, "download (1).mmgta", &made("a.one", "1.0.0", &["prop.a"]).bytes());

    let o = m.offer(&one).unwrap();
    assert_eq!((&o.kind, o.state, o.others.len()), (&Kind::New, State::On, 0));
    assert!(!d.path().join("packages").exists(), "only looked at");
    m.install(&o, true).unwrap();
    assert_eq!(states(&m), [("a.one.mmgta".into(), State::On)]);
    assert_eq!(fs::read(d.path().join("packages/a.one.mmgta")).unwrap(), fs::read(&one).unwrap());
    assert!(m.install(&m.offer(&one).unwrap(), true).unwrap_err().contains("already"));

    // One that depends on it: told before it is switched off.
    let two = file(&d, "two.vodka", &made("b.two", "1.0.0", &["prop.b"]).with(|m| m.manifest.dependencies = vec![("a.one".into(), "1".into())]).bytes());
    m.install(&m.offer(&two).unwrap(), true).unwrap();
    assert!(m.without("a.one.mmgta")[0].contains("b.two would no longer be taken"));
    assert_eq!(m.without("b.two.mmgta"), [""; 0]);

    assert_eq!(m.switch("a.one.mmgta", false).unwrap(), "disabled/a.one.mmgta");
    assert_eq!(states(&m), [("b.two.mmgta".into(), State::PackageMissing), ("disabled/a.one.mmgta".into(), State::Off)]);
    assert_eq!(m.switch("disabled/a.one.mmgta", false).unwrap(), "disabled/a.one.mmgta", "it is off already");
    assert_eq!(m.switch("disabled/a.one.mmgta", true).unwrap(), "a.one.mmgta");

    m.remove("a.one.mmgta").unwrap();
    assert_eq!(states(&m), [("b.two.mmgta".into(), State::PackageMissing)]);
    let all = m.overview();
    let kept: Vec<&Kept> = all.removed().collect();
    assert_eq!((kept.len(), kept[0].id(), kept[0].file.as_str()), (1, "a.one", "a.one.mmgta"));
    m.put_back(kept[0]).unwrap();
    assert_eq!(states(&m), [("a.one.mmgta".into(), State::On), ("b.two.mmgta".into(), State::On)]);
    assert!(m.overview().kept.is_empty());

    // Removed while it was off, it comes back off; or it goes for good.
    let off = m.switch("b.two.mmgta", false).unwrap();
    m.remove(&off).unwrap();
    m.put_back(m.overview().removed().next().unwrap()).unwrap();
    assert_eq!(states(&m)[1], ("disabled/b.two.mmgta".into(), State::Off));
    m.remove(&off).unwrap();
    m.discard(m.overview().removed().next().unwrap()).unwrap();
    assert!(m.overview().kept.is_empty());
    assert_eq!(tree(&d.path().join("saves")), saves, "the ownership record is not touched");
}

#[test]
fn a_newer_version_replaces_and_the_old_one_comes_back() {
    let d = mod_folder();
    let m = manager(&d);
    // Put there by hand, under a name of its own, and once more switched off.
    drop_in(&d, "My Favourite.vodka", &made("a.one", "1.0.0", &["prop.a"]).bytes());
    drop_in(&d, "disabled/copy.mmgta", &made("a.one", "0.9", &["prop.a"]).bytes());
    let newer = file(&d, "n.mmgta", &made("a.one", "1.10.0", &["prop.a", "prop.new"]).bytes());
    let o = m.offer(&newer).unwrap();
    assert_eq!((&o.kind, o.state), (&Kind::Newer { from: "1.0.0".into() }, State::On));
    m.install(&o, true).unwrap();
    assert_eq!(states(&m), [("My Favourite.vodka".into(), State::On)]);
    let all = m.overview();
    assert_eq!(all.packages[0].version(), "1.10.0");
    let mut older: Vec<&str> = all.older("a.one").map(Kept::version).collect();
    older.sort();
    assert_eq!(older, ["0.9", "1.0.0"]);

    m.put_back(all.older("a.one").find(|k| k.version() == "1.0.0").unwrap()).unwrap();
    let all = m.overview();
    assert_eq!((all.packages[0].version(), all.older("a.one").next().unwrap().version()), ("1.0.0", "1.10.0"));
    assert_eq!(all.kept.len(), 2, "swapped, not doubled");

    // Off stays off, whatever version it is.
    m.switch("My Favourite.vodka", false).unwrap();
    m.put_back(all.older("a.one").next().unwrap()).unwrap();
    assert_eq!(states(&m), [("disabled/My Favourite.vodka".into(), State::Off)]);

    for n in 2..10 {
        let f = file(&d, "n.mmgta", &made("a.one", &format!("{n}.0"), &["prop.a"]).bytes());
        m.install(&m.offer(&f).unwrap(), true).unwrap();
    }
    let all = m.overview();
    let kept: Vec<&str> = all.older("a.one").map(Kept::version).collect();
    assert_eq!(kept, ["8.0", "7.0", "6.0", "5.0", "4.0"], "the last {KEEP} are kept");
    let older = file(&d, "o.mmgta", &made("a.one", "3.0", &["prop.a"]).bytes());
    assert_eq!(m.offer(&older).unwrap().kind, Kind::Older { from: "9.0".into() });
}

#[test]
fn a_change_goes_into_the_package_it_is_of() {
    let d = mod_folder();
    let m = manager(&d);
    let part = made("a.one", "1.1.0", &["prop.added"]).with(|m| m.manifest.base = Some(("a.one".into(), "1.0.0".into())));
    let part = file(&d, "part.mmgta", &part.bytes());
    assert!(m.offer(&part).unwrap_err().contains("not installed"));
    drop_in(&d, "a.one.mmgta", &made("a.one", "1.0.0", &["prop.a"]).bytes());
    let o = m.offer(&part).unwrap();
    assert_eq!((o.change_to.as_deref(), o.contents.properties.len(), o.state), (Some("1.0.0"), 2, State::On));
    m.install(&o, true).unwrap();
    assert_eq!((m.overview().packages[0].version(), m.overview().kept.len()), ("1.1.0", 1));
    assert!(m.offer(&part).is_err(), "it is of a version that is no longer there");
}

#[test]
fn what_the_mod_would_not_take_is_not_put_in_as_on() {
    let d = mod_folder();
    let m = manager(&d);
    drop_in(&d, "b.mmgta", &made("b.two", "1", &["prop.b"]).bytes());
    let before = tree(&d.path().join("packages"));
    let f = file(&d, "x.mmgta", &made("a.one", "1", &["prop.own"]).bytes());
    let o = m.offer(&f).unwrap();
    assert_eq!(o.state, State::IdTaken);
    assert!(m.install(&o, true).is_err());
    // A first look also tells what becomes of the others: this one would come
    // first by name and take the id.
    let f2 = file(&d, "y.mmgta", &made("a.first", "1", &["prop.b"]).bytes());
    let o2 = m.offer(&f2).unwrap();
    assert_eq!(o2.state, State::On);
    assert!(o2.others[0].contains("b.two would no longer be taken"), "{:?}", o2.others);
    for (name, bytes, says) in [("a.mmgta", &b"PK\x03\x04"[..], "damaged"), ("b.vodka", b" {\"manifest\": {}}", "first format")] {
        assert!(m.offer(&file(&d, name, bytes)).unwrap_err().contains(says), "{name}");
    }
    assert_eq!(tree(&d.path().join("packages")), before);
    // Switched off it may wait there.
    m.install(&o, false).unwrap();
    let all = m.overview();
    let p = all.packages.iter().find(|p| p.id() == "a.one").unwrap();
    assert!(p.state == State::Off && p.reason.contains("prop.own"));
}

#[test]
fn damaged_files_and_odd_names_can_be_handled_too() {
    let d = mod_folder();
    let m = manager(&d);
    drop_in(&d, "Žltá škatuľa (2).mmgta", b"not a package");
    m.remove("Žltá škatuľa (2).mmgta").unwrap();
    assert!(states(&m).is_empty());
    m.put_back(&m.overview().kept[0]).unwrap();
    assert_eq!(states(&m), [("Žltá škatuľa (2).mmgta".into(), State::Damaged)]);
    // A name that is a device's, and a name that is taken by another package.
    let f = file(&d, "x.mmgta", &made("aux", "1", &["prop.1"]).bytes());
    m.install(&m.offer(&f).unwrap(), true).unwrap();
    drop_in(&d, "c.one.mmgta", &made("other", "1", &["prop.2"]).bytes());
    let f = file(&d, "y.mmgta", &made("c.one", "1", &["prop.3"]).bytes());
    m.install(&m.offer(&f).unwrap(), true).unwrap();
    let names: Vec<String> = states(&m).into_iter().filter(|s| s.1 == State::On).map(|s| s.0).collect();
    assert_eq!(names, ["c.one-2.mmgta", "c.one.mmgta", "package-aux.mmgta"]);
}

#[test]
fn one_program_at_a_time() {
    let d = mod_folder();
    let m = manager(&d);
    drop_in(&d, "a.mmgta", &made("a.one", "1", &["prop.a"]).bytes());
    let held = m.lock().unwrap();
    assert!(m.remove("a.mmgta").unwrap_err().contains("Another MapMaster Studio"));
    drop(held);
    m.remove("a.mmgta").unwrap();
}

/// The content of the folders the mod reads, and what is kept.
fn all_of(d: &tempfile::TempDir) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    let mut t = tree(d.path());
    t.retain(|k, v| v.is_some() && !k.ends_with("/lock"));
    t
}

/// Each operation with each write to the disk failing, once as an error and
/// once as the end of the program: what the mod reads is the old or the new,
/// never anything between, and nothing of a half-done change is left.
#[test]
fn a_failure_anywhere_leaves_the_folder_whole() {
    type Work = fn(&Manager, &Path) -> Result<(), String>;
    let operations: [(&str, Work); 5] = [
        ("install", |m, f| m.install(&m.offer(&f.join("new.mmgta"))?, true).map(|_| ())),
        ("update", |m, f| m.install(&m.offer(&f.join("newer.mmgta"))?, true).map(|_| ())),
        ("switch", |m, _| m.switch("a.one.mmgta", false).map(|_| ())),
        ("remove", |m, _| m.remove("a.one.mmgta")),
        ("back", |m, _| m.put_back(&m.overview().kept[0]).map(|_| ())),
    ];
    let start = || {
        let d = mod_folder();
        file(&d, "new.mmgta", &made("b.new", "1", &["prop.b"]).bytes());
        file(&d, "newer.mmgta", &made("a.one", "2", &["prop.a", "prop.a2"]).bytes());
        drop_in(&d, "a.one.mmgta", &made("a.one", "1", &["prop.a"]).bytes());
        drop_in(&d, ".manager/kept/0001-replaced-a.one.mmgta.kept", &made("a.one", "0.5", &["prop.a"]).bytes());
        d
    };
    for (name, work) in operations {
        let d = start();
        let before = all_of(&d);
        work(&manager(&d), &d.path().join("downloads")).unwrap();
        let after = all_of(&d);
        assert_ne!(before, after, "{name}");
        for how in [How::Once, How::FromThenOn] {
            let mut n = 0;
            loop {
                let d = start();
                let disk = std::rc::Rc::new(Faulty::new(n, how));
                struct Shared(std::rc::Rc<Faulty>);
                impl Disk for Shared {
                    fn write(&self, p: &Path, b: &[u8]) -> std::io::Result<()> {
                        self.0.write(p, b)
                    }
                    fn rename(&self, a: &Path, b: &Path) -> std::io::Result<()> {
                        self.0.rename(a, b)
                    }
                    fn remove(&self, p: &Path) -> std::io::Result<()> {
                        self.0.remove(p)
                    }
                    fn make_dir(&self, p: &Path) -> std::io::Result<()> {
                        self.0.make_dir(p)
                    }
                    fn remove_dir(&self, p: &Path) -> std::io::Result<()> {
                        self.0.remove_dir(p)
                    }
                }
                let (m, _) = Manager::open_on(d.path(), Box::new(Shared(disk.clone()))).unwrap();
                let result = work(&m, &d.path().join("downloads"));
                drop(m);
                // The next start.
                Manager::open(d.path()).unwrap();
                assert_eq!(all_of(&d), if result.is_ok() { after.clone() } else { before.clone() }, "{name}, {how:?}, {n}: {result:?}");
                if !disk.failed.get() {
                    break;
                }
                n += 1;
            }
            assert!(n > 8, "{name}: only {n} operations");
        }
    }
}

#[test]
fn too_many_listings_and_another_mod_version_are_said() {
    let d = mod_folder();
    let ids: Vec<String> = (0..15).map(|n| format!("prop.n{n}")).collect();
    drop_in(&d, "a.mmgta", &made("a.many", "1", &ids.iter().map(String::as_str).collect::<Vec<_>>()).bytes());
    let said = manager(&d).overview().warnings;
    assert!(said.len() == 1 && said[0].contains("17 properties"), "{said:?}");
    fs::write(d.path().join("capabilities.json"), "{\"runtime\": \"0.1.0\"}").unwrap();
    let all = manager(&d).overview();
    assert!(all.warnings.iter().any(|w| w.contains("version 0.1.0")));
    assert_eq!(all.packages[0].state, State::NewerModNeeded, "the mod that is there is asked, not the one it should be");
}

#[test]
fn the_command_line_does_the_same() {
    let d = mod_folder();
    let f = file(&d, "n.mmgta", &made("a.one", "1", &["prop.a"]).bytes());
    let run = |words: &[&str]| {
        let args: Vec<String> = std::iter::once(d.path().to_str().unwrap()).chain(words.iter().copied()).map(str::to_string).collect();
        command(&args).map(|l| l.join("\n"))
    };
    let f = f.to_str().unwrap();
    assert!(run(&["check", f]).unwrap().contains("The mod will take it"));
    run(&["install", f]).unwrap();
    assert!(run(&[]).unwrap().starts_with("On "));
    run(&["off", "a.one"]).unwrap();
    assert!(run(&["list"]).unwrap().starts_with("Off "));
    run(&["remove", "a.one"]).unwrap();
    run(&["back", "a.one"]).unwrap();
    assert!(run(&["on", "a.one"]).unwrap().contains("a.one.mmgta is now on"));
    assert!(run(&["on", "b"]).is_err() && run(&["dance"]).is_err() && command(&[]).is_err());
}

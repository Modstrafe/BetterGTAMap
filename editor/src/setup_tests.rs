//! The setup on made-up computers: a folder each, with a registry of its own.

use super::*;
use crate::{
    release::testing::{put, release},
    txn::{
        testing::{tree, Faulty, How},
        RealDisk,
    },
};

struct Lab {
    dir: tempfile::TempDir,
    c: Computer,
    one: Release,
    two: Release,
}

const KNOWN: usize = 10;

/// A disk that does not fail and does not wait for the drive.
fn quick() -> Faulty {
    Faulty::new(usize::MAX, How::Once)
}

impl Lab {
    /// A computer with the game (of `bytes`) and one layer, and two releases.
    fn new(bytes: usize) -> Lab {
        let dir = tempfile::tempdir().unwrap();
        let c = Computer::inside(&dir.path().join("pc")).unwrap();
        let lab = Lab {
            one: release(&dir.path().join("one"), "first", "0.1.0", KNOWN as u64),
            two: release(&dir.path().join("two"), "second", "0.2.0", KNOWN as u64),
            c,
            dir,
        };
        put(&lab.drive(), "Grand Theft Auto VI/game/game_scarlett_master.exe", &vec![7; bytes]);
        put(&lab.drive(), "Grand Theft Auto VI/game/levels.rpf", b"made up");
        put(&lab.drive(), "layer/vodka.exe", b"not a program");
        lab
    }

    fn pc(&self) -> PathBuf {
        self.dir.path().join("pc")
    }
    fn drive(&self) -> PathBuf {
        self.pc().join("Drive")
    }
    fn mods(&self) -> PathBuf {
        self.drive().join("layer").join("mods")
    }
    fn app(&self) -> PathBuf {
        self.c.default_folder()
    }

    fn install(&self, r: &Release, wish: &Wish) -> Result<Vec<String>, String> {
        carry_out(&self.c, plan(&self.c, r, wish)?, &quick())
    }

    fn remove(&self, changed: Changed) -> Result<Vec<String>, String> {
        let i = installed(&self.c, None)?.ok_or("not installed")?;
        carry_out(&self.c, plan_removal(&self.c, &i, changed)?, &quick())
    }

    /// Everything on the computer but Windows' own bookkeeping, and the entry.
    fn all(&self) -> (Vec<(String, String)>, Option<Entry>) {
        let files = tree(&self.pc()).into_iter().filter(|(p, _)| !p.starts_with("registry.dat") && !p.ends_with("MapMasterSetup.lock"));
        (files.map(|(p, b)| (p, b.map_or("a folder".into(), |b| txn::sha256(&b)))).collect(), self.c.registry.read().unwrap())
    }

    fn text(&self, p: &Path) -> String {
        String::from_utf8(fs::read(p).unwrap()).unwrap()
    }
}

#[test]
fn installed_and_removed_without_a_trace() {
    let lab = Lab::new(KNOWN);
    let before = lab.all();
    let said = lab.install(&lab.one, &Wish::default()).unwrap();
    assert!(said[0].contains("0.1.0 is installed") && said[1].contains("The Runtime is in"), "{said:?}");

    let i = installed(&lab.c, None).unwrap().unwrap();
    assert_eq!(i.app, lab.app());
    assert_eq!(i.differences(&lab.c).unwrap(), (vec![], vec![]));
    assert!(lab.app().join("runtime/mods/VodkaShop.dll").is_file(), "kept for repairs");
    assert_eq!(lab.text(&lab.mods().join("VodkaShop").join("shop.json")), "runtime/mods/VodkaShop/shop.json of first");
    assert_eq!(places::installed_mod_folder(&lab.app()), Some(lab.mods().join("VodkaShop")), "the Studio finds its mod by the record");
    let e = lab.c.registry.read().unwrap().unwrap();
    assert_eq!(e["DisplayVersion"], "0.1.0");
    assert_eq!(e["UninstallString"], format!("\"{}\" --uninstall --window", lab.app().join(SETUP).display()));
    let link = fs::read(lab.c.menu.join(LINK)).unwrap();
    let wide: Vec<u8> = lab.app().join(STUDIO).to_string_lossy().encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert!(link.windows(wide.len()).any(|w| w == wide));

    let said = lab.remove(Changed::Keep).unwrap();
    assert_eq!(said[0], "MapMaster is removed.");
    assert_eq!(lab.all(), before);
}

#[test]
fn nothing_of_the_player_is_touched() {
    let lab = Lab::new(KNOWN);
    lab.install(&lab.one, &Wish::default()).unwrap();
    let shop = lab.mods().join("VodkaShop");
    for p in ["saves/ownership.json", "packages/a.mmgta", "premises/prop.json", "VodkaShop.log"] {
        put(&shop, p, b"the player's");
    }
    put(&lab.mods(), "OtherMod.dll", b"another mod");
    put(&lab.app(), "my project/premises/a.json", b"mine");
    put(&lab.c.local, "MapMaster/cache/x", b"cache");
    put(&shop, "shop.json", b"my settings");
    put(&shop, "builds/b99f876b74d4a77f.json", b"changed by hand");

    let said = lab.install(&lab.two, &Wish::default()).unwrap();
    assert!(said[0].contains("from 0.1.0 to 0.2.0"), "{said:?}");
    assert_eq!(lab.text(&shop.join("shop.json")), "my settings");
    assert_eq!(lab.text(&shop.join("shop.json.new")), "runtime/mods/VodkaShop/shop.json of second");
    assert_eq!(lab.text(&shop.join("catalog.json")), "runtime/mods/VodkaShop/catalog.json of second");
    assert!(lab.text(&shop.join("builds/b99f876b74d4a77f.json")).ends_with("of second"), "the mod must know the game's build");
    assert_eq!(lab.text(&shop.join("builds/b99f876b74d4a77f.json.changed")), "changed by hand");
    // Again: what was said stays so, and the new settings stay beside.
    lab.install(&lab.two, &Wish::default()).unwrap();
    assert!(shop.join("shop.json.new").is_file());
    assert!(!shop.join("builds/b99f876b74d4a77f.json.changed-2").exists());

    let i = installed(&lab.c, None).unwrap().unwrap();
    assert_eq!(plan_removal(&lab.c, &i, Changed::Keep).unwrap().changed, [shop.join("shop.json")]);
    lab.remove(Changed::Keep).unwrap();
    assert_eq!(lab.text(&shop.join("shop.json")), "my settings");
    for p in ["saves/ownership.json", "packages/a.mmgta", "premises/prop.json", "VodkaShop.log"] {
        assert_eq!(lab.text(&shop.join(p)), "the player's");
    }
    assert!(lab.mods().join("OtherMod.dll").is_file() && lab.app().join("my project/premises/a.json").is_file() && lab.c.local.join("MapMaster/cache/x").is_file());
    assert!(!lab.mods().join("VodkaShop.dll").exists() && !lab.app().join(STUDIO).exists() && !shop.join("shop.json.new").exists());

    // With the question answered the other way, the changed file goes too.
    let lab = Lab::new(KNOWN);
    lab.install(&lab.one, &Wish::default()).unwrap();
    put(&lab.mods(), "VodkaShop/shop.json", b"my settings");
    lab.remove(Changed::Remove).unwrap();
    assert!(!lab.mods().exists());
}

#[test]
fn a_mod_that_was_copied_by_hand_is_taken_over() {
    let lab = Lab::new(KNOWN);
    put(&lab.mods(), "VodkaShop.dll", b"an old one");
    put(&lab.mods(), "VodkaShop/catalog.json", b"my catalogue");
    let said = lab.install(&lab.one, &Wish::default()).unwrap().join("\n");
    assert!(said.contains("VodkaShop.dll.changed") && said.contains("catalog.json.new"), "{said}");
    assert_eq!(lab.text(&lab.mods().join("VodkaShop.dll.changed")), "an old one");
    assert_eq!(lab.text(&lab.mods().join("VodkaShop/catalog.json")), "my catalogue");
}

#[test]
fn the_runtime_goes_only_beside_a_game_it_knows() {
    let without = |lab: &Lab, wish: &Wish, why: &str| {
        let p = plan(&lab.c, &lab.one, wish).unwrap();
        assert!(matches!(&p.runtime, Runtime::Without(w) if w.contains(why)), "{:?}", p.runtime);
        carry_out(&lab.c, p, &RealDisk).unwrap();
        assert!(lab.app().join(STUDIO).is_file() && !lab.mods().exists());
    };
    without(&Lab::new(KNOWN + 1), &Wish::default(), "its program has 11 bytes");
    without(&Lab::new(KNOWN), &Wish { runtime: Some(false), ..Default::default() }, "leave the Runtime out");
    let lab = Lab::new(KNOWN);
    fs::remove_file(lab.drive().join("Grand Theft Auto VI/game/levels.rpf")).unwrap();
    without(&lab, &Wish::default(), "was not found");
    let lab = Lab::new(KNOWN);
    put(&lab.drive(), "another/larp.exe", b"x");
    without(&lab, &Wish::default(), "more than one");
    // Chosen by hand, it goes in; the next update goes to the same place.
    let wish = Wish { mods: Some(lab.drive().join("another")), ..Default::default() };
    lab.install(&lab.one, &wish).unwrap();
    lab.install(&lab.two, &Wish::default()).unwrap();
    let there = lab.drive().join("another").join("mods");
    assert!(lab.text(&there.join("VodkaShop.dll")).ends_with("second"));
    // And to another place when that is chosen.
    lab.install(&lab.two, &Wish { mods: Some(lab.mods()), ..Default::default() }).unwrap();
    assert!(lab.mods().join("VodkaShop.dll").is_file() && !there.join("VodkaShop.dll").exists());
    // Left out later, it goes.
    lab.install(&lab.two, &Wish { runtime: Some(false), ..Default::default() }).unwrap();
    assert!(!lab.mods().join("VodkaShop.dll").exists());
    assert!(matches!(plan(&lab.c, &lab.two, &Wish::default()).unwrap().runtime, Runtime::Without(_)), "the choice is remembered");

    // The game was updated since: the Studio follows, the old Runtime stays.
    let lab = Lab::new(KNOWN);
    lab.install(&lab.one, &Wish::default()).unwrap();
    put(&lab.drive(), "Grand Theft Auto VI/game/game_scarlett_master.exe", b"another build of it");
    let said = lab.install(&lab.two, &Wish::default()).unwrap();
    assert!(said[1].contains("left as it is"), "{said:?}");
    assert!(lab.text(&lab.mods().join("VodkaShop.dll")).ends_with("first") && lab.text(&lab.app().join(STUDIO)).ends_with("second"));
    lab.remove(Changed::Keep).unwrap();
    assert!(!lab.mods().exists());

    // A folder that was chosen by hand and is wrong is an error, not a guess.
    for wish in [Wish { mods: Some(lab.pc()), ..Default::default() }, Wish { game: Some(lab.pc()), ..Default::default() }] {
        assert!(plan(&lab.c, &lab.one, &wish).is_err());
    }
}

#[test]
fn only_into_a_folder_of_its_own() {
    let lab = Lab::new(KNOWN);
    put(&lab.pc(), "full/a.txt", b"x");
    let into = |p: PathBuf| plan(&lab.c, &lab.one, &Wish { app: Some(p), ..Default::default() }).err().unwrap_or_default();
    assert!(into(lab.pc().join("full")).contains("something else in it"));
    assert!(into(lab.pc().join("full/a.txt")).contains("is a file"));
    assert!(into(lab.one.dir.join("x")).contains("to be installed are in it"));
    assert!(into(lab.drive().join("Grand Theft Auto VI/game/MapMaster")).contains("belongs to the game"));
    assert!(into(lab.mods().join("MapMaster")).contains("belongs to the game"));
    assert!(into(PathBuf::from(r"\\server\share\MapMaster")).contains("on a drive"));
    assert!(into(PathBuf::from("D:\\")).contains("whole drive"));
    let own = lab.pc().join("My programs").join("M\u{e1}pa");
    lab.install(&lab.one, &Wish { app: Some(own.clone()), ..Default::default() }).unwrap();
    assert_eq!(installed(&lab.c, None).unwrap().unwrap().app, own, "found by the list of programs");
    lab.remove(Changed::Keep).unwrap();
    assert!(!lab.pc().join("My programs").exists());
}

#[test]
fn versions_go_forward_unless_told() {
    let lab = Lab::new(KNOWN);
    lab.install(&lab.two, &Wish::default()).unwrap();
    assert!(plan(&lab.c, &lab.one, &Wish::default()).err().unwrap().contains("newer than this one"));
    let said = lab.install(&lab.one, &Wish { older: true, ..Default::default() }).unwrap();
    assert!(said[0].contains("went back from 0.2.0 to 0.1.0"), "{said:?}");
}

#[test]
fn repair_puts_files_back() {
    let lab = Lab::new(KNOWN);
    lab.install(&lab.one, &Wish::default()).unwrap();
    let whole = lab.all();
    fs::remove_file(lab.mods().join("VodkaShop.dll")).unwrap();
    fs::remove_file(lab.c.menu.join(LINK)).unwrap();
    lab.c.registry.set(None).unwrap();
    // From the installed copy itself.
    let own = Release::open(&lab.app()).unwrap();
    let p = plan(&lab.c, &own, &Wish::default()).unwrap();
    assert_eq!((&p.kind, p.files()), (&Kind::Repair, 2));
    carry_out(&lab.c, p, &RealDisk).unwrap();
    assert_eq!(lab.all(), whole);
    // Its own files come from the download only.
    put(&lab.app(), STUDIO, b"damaged");
    assert!(plan(&lab.c, &own, &Wish::default()).err().unwrap().contains("cannot be repaired from itself"));
    lab.install(&lab.one, &Wish::default()).unwrap();
    assert!(lab.text(&lab.app().join(STUDIO)).ends_with("first"));
}

#[test]
fn not_while_the_game_or_the_studio_runs() {
    let lab = Lab::new(KNOWN);
    for name in ["VODKA.exe", "larp.exe", gamedetect::GAME_EXE] {
        fs::write(lab.pc().join("running.txt"), format!("explorer.exe\n{name}\n")).unwrap();
        let before = lab.all();
        assert!(lab.install(&lab.one, &Wish::default()).unwrap_err().contains("is running"));
        assert_eq!(lab.all(), before);
    }
    fs::remove_file(lab.pc().join("running.txt")).unwrap();
    lab.install(&lab.one, &Wish::default()).unwrap();
    // Windows shares a running program with readers only.
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let held = fs::File::options().read(true).share_mode(FILE_SHARE_READ).open(lab.app().join(STUDIO)).unwrap();
    let before = lab.all();
    assert!(lab.install(&lab.two, &Wish::default()).unwrap_err().contains("in use"));
    assert_eq!(lab.all(), before);
    drop(held);
    lab.install(&lab.two, &Wish::default()).unwrap();
}

#[test]
fn a_damaged_release_is_refused() {
    let lab = Lab::new(KNOWN);
    put(&lab.one.dir, "runtime/mods/VodkaShop.dll", b"cut sho");
    assert!(plan(&lab.c, &lab.one, &Wish::default()).err().unwrap().contains("VodkaShop.dll"));
}

/// Every step of installing, updating and removing is made to fail once, and
/// made the last thing the program did. Afterwards everything is as it was
/// before, or the change is complete; and it can be done again.
fn every_step_fails(what: &str, ready: bool, work: fn(&Lab, &dyn Disk) -> Result<Vec<String>, String>) {
    let lab = Lab::new(KNOWN);
    let reset = || {
        if installed(&lab.c, None).unwrap().is_some() {
            lab.remove(Changed::Remove).unwrap();
        }
        // What a removal leaves on purpose.
        let _ = fs::remove_dir_all(lab.mods());
        if ready {
            lab.install(&lab.one, &Wish::default()).unwrap();
            put(&lab.mods(), "VodkaShop/shop.json", b"my settings");
        }
    };
    reset();
    let before = lab.all();
    work(&lab, &quick()).unwrap();
    let after = lab.all();
    assert_ne!(before, after);
    let mut steps = 0;
    for how in [How::Once, How::FromThenOn] {
        for n in 0.. {
            reset();
            assert_eq!(lab.all(), before, "{what}: the start of step {n}");
            let disk = Faulty::new(n, how);
            let done = work(&lab, &disk);
            recover(&lab.c, &RealDisk).unwrap();
            assert!(!lab.c.local.join(WORK).exists(), "{what} {how:?} {n}: the work folder is left");
            let now = lab.all();
            if done.is_ok() {
                assert_eq!(now, after, "{what} {how:?} {n}: said to be done");
            } else {
                assert!(now == before || now == after, "{what} {how:?} {n}: neither before nor after");
                if how == How::Once {
                    assert_eq!(now, before, "{what} {n}: one failure is taken back at once");
                }
            }
            if !disk.failed.get() {
                steps = n;
                break;
            }
        }
    }
    assert!(steps > 30, "{what}: {steps}");
}

#[test]
fn an_install_that_fails_leaves_everything_as_it_was() {
    every_step_fails("install", false, |l, d| carry_out(&l.c, plan(&l.c, &l.one, &Wish::default())?, d));
}

#[test]
fn an_update_that_fails_leaves_everything_as_it_was() {
    every_step_fails("update", true, |l, d| carry_out(&l.c, plan(&l.c, &l.two, &Wish::default())?, d));
}

#[test]
fn a_removal_that_fails_leaves_everything_as_it_was() {
    every_step_fails("remove", true, |l, d| carry_out(&l.c, plan_removal(&l.c, &installed(&l.c, None)?.unwrap(), Changed::Keep)?, d));
}

#[test]
fn a_failing_registry_takes_everything_back() {
    let mut lab = Lab::new(KNOWN);
    let before = lab.all();
    let p = plan(&lab.c, &lab.one, &Wish::default()).unwrap();
    // Reading finds nothing there, and writing is not possible.
    let folder = lab.pc().join("no such folder").join("registry.dat");
    let good = std::mem::replace(&mut lab.c.registry, Registry::File(folder));
    assert!(carry_out(&lab.c, p, &RealDisk).is_err());
    lab.c.registry = good;
    recover(&lab.c, &RealDisk).unwrap();
    assert_eq!(lab.all(), before);
}

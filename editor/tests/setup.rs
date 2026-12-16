//! `MapMasterSetup.exe` itself, from its command line, on a made-up computer in
//! a temporary folder (`--root`). Nothing of the user's is read or written.
//!
//! With `--release` only: a setup with everything for a debugger in it has 300 MB,
//! more than a release may hold, and every test copies it several times.
#![cfg(all(windows, not(debug_assertions)))]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

/// The size of the game's program that the release is made for.
const GAME: u64 = 120_181_760;

struct Pc {
    dir: tempfile::TempDir,
}

fn put(dir: &Path, path: &str, data: &[u8]) {
    let p = dir.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

impl Pc {
    fn new() -> Pc {
        let pc = Pc { dir: tempfile::tempdir().unwrap() };
        // A release as tools\release.ps1 makes it, with the real setup in it.
        let stage = pc.release();
        fs::create_dir_all(&stage).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_MapMasterSetup"), stage.join("MapMasterSetup.exe")).unwrap();
        for p in ["VodkaEdit.exe", "LICENCE-NOTICE.txt", "THIRD-PARTY.txt", "docs/INSTALL.md", "runtime/mods/VodkaShop.dll"] {
            put(&stage, p, p.as_bytes());
        }
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mods/shop/data");
        for p in ["shop.json", "catalog.json", "builds/b99f876b74d4a77f.json"] {
            put(&stage, &format!("runtime/mods/VodkaShop/{p}"), &fs::read(data.join(p)).unwrap());
        }
        put(&stage, "sdk/data/capabilities.json", include_bytes!("../../sdk/data/capabilities.json"));
        let zip = pc.dir.path().join("MapMaster.zip");
        let out = Command::new(stage.join("MapMasterSetup.exe")).arg("--pack").args([&stage, &zip]).arg("c0ffee").output().unwrap();
        assert!(out.status.success(), "{}", said(&out));
        put(&pc.root().join("Drive/layer"), "vodka.exe", b"not a program");
        pc.game(GAME);
        pc
    }

    fn release(&self) -> PathBuf {
        self.dir.path().join("release")
    }
    fn root(&self) -> PathBuf {
        self.dir.path().join("pc")
    }
    fn app(&self) -> PathBuf {
        self.root().join("LocalAppData/Programs/MapMaster")
    }
    fn mods(&self) -> PathBuf {
        self.root().join("Drive/layer/mods")
    }

    /// A game whose program has this many bytes, all of them zero.
    fn game(&self, bytes: u64) {
        let dir = self.root().join("Drive/Grand Theft Auto VI/game");
        put(&dir, "levels.rpf", b"made up");
        fs::File::create(dir.join("game_scarlett_master.exe")).unwrap().set_len(bytes).unwrap();
    }

    fn run(&self, exe: &Path, args: &[&str], stop_at: Option<usize>) -> Output {
        let mut c = Command::new(exe);
        c.args(args).arg("--root").arg(self.root()).env_remove("MAPMASTER_STOP_AT");
        if let Some(n) = stop_at {
            c.env("MAPMASTER_STOP_AT", n.to_string());
        }
        c.output().unwrap()
    }

    fn setup(&self, args: &[&str]) -> Output {
        self.run(&self.release().join("MapMasterSetup.exe"), args, None)
    }

    /// Every file but Windows' own bookkeeping, with its size and time.
    fn files(&self) -> Vec<(PathBuf, u64)> {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push((e.path(), e.metadata().unwrap().len()));
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root(), &mut out);
        out.retain(|(p, _)| !p.to_string_lossy().contains("registry.dat") && p.parent() != Some(&self.root().join("Temp")));
        out.sort();
        out
    }
}

fn said(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

#[test]
fn installed_checked_repaired_and_removed() {
    let pc = Pc::new();
    let before = pc.files();
    assert_eq!(pc.setup(&["--status"]).status.code(), Some(1), "nothing is installed");
    let o = pc.setup(&["--check-release"]);
    assert!(o.status.success() && said(&o).contains("0 not whole"), "{}", said(&o));
    let o = pc.setup(&["--install", "--dry-run"]);
    assert!(o.status.success() && said(&o).contains("The Runtime goes into"), "{}", said(&o));
    assert_eq!(pc.files(), before, "only looked at");

    let o = pc.setup(&["--install"]);
    assert!(o.status.success(), "{}", said(&o));
    assert!(pc.app().join("VodkaEdit.exe").is_file() && pc.mods().join("VodkaShop.dll").is_file());
    assert!(pc.setup(&["--status"]).status.success());

    // The installed setup repairs the Runtime without the download.
    let own = pc.app().join("MapMasterSetup.exe");
    fs::remove_file(pc.mods().join("VodkaShop.dll")).unwrap();
    let o = pc.setup(&["--status"]);
    assert!(o.status.code() == Some(1) && said(&o).contains("missing: "), "{}", said(&o));
    let o = pc.run(&own, &["--repair"], None);
    assert!(o.status.success() && pc.mods().join("VodkaShop.dll").is_file(), "{}", said(&o));

    // Not while the game runs.
    fs::write(pc.root().join("running.txt"), "vodka.exe").unwrap();
    let o = pc.run(&own, &["--uninstall"], None);
    assert!(said(&o).contains("vodka.exe is running"), "{}", said(&o));
    fs::remove_file(pc.root().join("running.txt")).unwrap();

    // It removes itself too, by a copy of itself.
    put(&pc.mods(), "VodkaShop/shop.json", b"my settings");
    let o = pc.run(&own, &["--uninstall"], None);
    assert!(o.status.success() && said(&o).contains("was changed since it was installed and stays"), "{}", said(&o));
    let start = Instant::now();
    while pc.app().exists() && start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut left = pc.files();
    left.retain(|f| !before.contains(f));
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].0.ends_with("mods/VodkaShop/shop.json"));
}

#[test]
fn an_unknown_build_gets_the_studio_only() {
    let pc = Pc::new();
    pc.game(GAME + 4096);
    let o = pc.setup(&["--install", "--no-shortcut"]);
    assert!(o.status.success() && said(&o).contains("The Runtime is not installed") && said(&o).contains("does not know"), "{}", said(&o));
    assert!(pc.app().join("VodkaEdit.exe").is_file() && !pc.mods().exists());
    assert!(!pc.root().join("AppData/Start Menu/Programs/MapMaster Studio.lnk").exists());
}

/// The program is gone at one step after the other, as in a power cut, and the
/// next start puts everything right.
#[test]
fn a_setup_that_is_cut_short_is_repaired_at_the_next_start() {
    let pc = Pc::new();
    let exe = pc.release().join("MapMasterSetup.exe");
    let before = pc.files();
    let mut cut = 0;
    for n in (0..).step_by(3) {
        let o = pc.run(&exe, &["--install"], Some(n));
        if o.status.success() {
            break;
        }
        assert_eq!(o.status.code(), Some(99), "{}", said(&o));
        cut += 1;
        let o = pc.setup(&["--install", "--dry-run"]);
        assert!(o.status.success(), "{}", said(&o));
        assert!(pc.files() == before || pc.setup(&["--status"]).status.success(), "step {n}: neither before nor after: {}", said(&o));
        if pc.app().exists() {
            assert!(pc.setup(&["--uninstall"]).status.success());
        }
        assert_eq!(pc.files(), before, "step {n}");
    }
    assert!(cut > 10, "{cut}");
    assert!(pc.setup(&["--status"]).status.success());
}

#[test]
fn what_is_not_understood_does_nothing() {
    let pc = Pc::new();
    let before = pc.files();
    for args in [&["--instal"][..], &["--install", "--repair"], &["--install", "--app"], &["--uninstall", "--changed", "maybe"]] {
        let o = pc.setup(args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", said(&o));
    }
    assert_eq!(pc.setup(&["--uninstall"]).status.code(), Some(1));
    assert_eq!(pc.setup(&["--repair"]).status.code(), Some(1));
    assert_eq!(pc.files(), before);
}

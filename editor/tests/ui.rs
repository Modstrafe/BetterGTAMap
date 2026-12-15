//! The editor's own controls, clicked off screen (`--ui-check`).

/// In a process of its own: it redirects settings and map by the environment.
#[test]
#[ignore = "requires a GPU and a windowless GL context"]
fn the_controls_do_what_they_say() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_VodkaEdit")).arg("--ui-check").output().expect("run VodkaEdit");
    assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

# Building

Two independent build systems: the **Rust editor** and the **C++ runtime mods**.
Most contributors only need the Rust side.

## Rust — MapMaster Studio editor (`editor/`)

```sh
cd editor
cargo build --release     # target/release/VodkaEdit(.exe) + vodka-view3d
cargo test -p vodka-editor
cargo test -p vodka-view3d
```

- Crates: `vodka-editor` (binary `VodkaEdit`) and `vodka-view3d` (path dependency:
  eframe/egui + glow renderer, world/scene types).
- The archive reader `editor/gamefiles/` is a **separate, git-ignored** crate; it
  is not required to build the editor and is absent in CI.
- Edition 2021, stable toolchain. Windows is the primary target; the crates also
  build on Linux/macOS for development.

## C++ — runtime mods (`mods/`, `sdk/`, `CMakeLists.txt`)

The mods are Windows DLLs loaded by the VODKA layer. The shared SDK links the
C/C++ runtime statically so a shared mod needs no extra runtime DLL.

- Project: CMake ≥ 3.20, C++20. `mods/`: `shop` (VodkaShop), `probe`, `lab`,
  `hello`; `sdk/` is the shared static library `vmodsdk`.
- Build/install helpers (Windows, PowerShell) in `tools/`:
  - `tools/build.ps1` — configure + build the mods.
  - `tools/install.ps1` — install into the mods folder **with the game closed**.
  - `tools/test.ps1`, `tools/test-property.ps1` — mod test suites.
  - `tools/package.ps1` — the mods alone, as zips for the team.
  - `tools/release.ps1` — everything for players in one zip (see Release).

A portable toolchain (g++ via the bundled contract build) is used for the
property tests; MSVC is used for the audited build. Do not launch the game except
through `tools/game.ps1`, and only when the maintainer has authorized it.

## Dashboard & tooling

```sh
node dashboard/generate.js          # regenerate registry JSON, dashboard, README blocks
node tools/github-sync.mjs           # (maintainer) sync labels/milestones/issues; needs gh + repo scope
```

## Release

```powershell
tools\release.ps1               # tests, then dist\MapMaster-<version>-win64.zip
tools\release.ps1 -SkipTests    # without the unit tests
```

It builds the commit that is checked out (it refuses uncommitted changes) and puts
the Studio, the setup, the Runtime, the SDK headers and the pages for players into
one folder with `release.json`: versions, the game builds it was made for, and the
SHA-256 of every file. `editor/src/release.rs` names the files that may be in it;
any other file stops it, and so does a program that needs a DLL Windows does not
have or that names a folder of the computer it was built on. The zip is written
twice and has to be the same, then it is unpacked, installed and removed again in
a made-up computer inside `dist\`. The archive reader is never part of it.

The version is the one in `editor/Cargo.toml`; the Runtime has its own in
`CMakeLists.txt`. A new build of the game goes into `GAME_BUILDS` in
`editor/src/release.rs`, and a test compares that with the tables of the Studio
and the mod.

The setup is `MapMasterSetup.exe`, in the same crate (`editor/src/setup_main.rs`).
Try it with `--root <folder>`: it then takes that folder for the whole computer,
with a registry of its own, and touches nothing of yours.

CI makes the same zip for every push and keeps it with the run. **Nothing is
published**: no GitHub release, because the licence is not decided.

## Sync

`tools/sync.ps1` pushes the private mirror and makes a verified external backup;
run it after a meaningful verified checkpoint. See [AGENTS.md](../AGENTS.md) and
[../SECURITY.md](../SECURITY.md) for what may and may not be committed or pushed.

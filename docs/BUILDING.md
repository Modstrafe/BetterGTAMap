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
  - `tools/package.ps1` — package a creator bundle.

A portable toolchain (g++ via the bundled contract build) is used for the
property tests; MSVC is used for the audited build. Do not launch the game except
through `tools/game.ps1`, and only when the maintainer has authorized it.

## Dashboard & tooling

```sh
node dashboard/generate.js          # regenerate registry JSON, dashboard, README blocks
node tools/github-sync.mjs           # (maintainer) sync labels/milestones/issues; needs gh + repo scope
```

## Release & sync

`tools/sync.ps1` pushes the private mirror and makes a verified external backup;
run it after a meaningful verified checkpoint. See [AGENTS.md](../AGENTS.md) and
[../SECURITY.md](../SECURITY.md) for what may and may not be committed or pushed.

# Testing

## Running tests

Rust (from `editor/`):

```sh
cargo test -p vodka-editor      # editor logic: packages, setup, checks, world region, geom
cargo test --release --test setup   # MapMasterSetup.exe itself, on a made-up computer
cargo test -p vodka-view3d      # renderer/world types: scene, world tiles, LOD, grid
cargo fmt --all -- --check
```

On a computer with a GPU, also the tests that draw. They open no window:

```sh
cargo test -p vodka-editor -- --include-ignored
VodkaEdit --ui-check pictures   # the real interface, clicked off screen; saves a picture of each step
```

C++ mods: see [BUILDING.md](BUILDING.md) and `tools/test.ps1` /
`tools/test-property.ps1`.

CI runs build + both test suites on Windows and validates that
`node dashboard/generate.js` runs and the registry JSON parses.

## Verification levels

Tests establish the lower verification levels; higher ones need the editor or
the game. Use the exact ladder (highest reached, with evidence):

`NOT IMPLEMENTED → IMPLEMENTED → UNIT TESTED → INTEGRATION TESTED → VERIFIED IN
READER → VISUALLY VERIFIED → VERIFIED IN EDITOR → VERIFIED IN GAME → HUMAN
ACCEPTANCE TESTED`.

- **UNIT/INTEGRATION TESTED** — `cargo test` covers it.
- **VERIFIED IN READER** — confirmed against real archive bytes by the reader
  (requires local game archives; reader is git-ignored).
- **VERIFIED IN EDITOR** — produced/inspected through `VodkaEdit`, e.g. an
  offscreen OBJ from `--world-region`.
- **VERIFIED IN GAME** — observed in GTA VI (maintainer-gated; never automated).

## Synthetic fixtures

Most modules can be developed and tested **without GTA VI** using synthetic
fixtures: hand-built scenes, neutral world-tile CSVs (`cx,cy,cz,sx,sy,sz`),
generated meshes, and sample package files.

Rules:

- **Label synthetic fixtures clearly.** Never present them as authentic GTA VI
  assets, and never commit real game bytes, names, or keys.
- A test that uses a synthetic fixture can reach UNIT/INTEGRATION TESTED and
  (for the editor pipeline) VERIFIED IN EDITOR, but **not** VERIFIED IN READER
  or VERIFIED IN GAME — those require authentic data / the game.

Examples of fixture-friendly work: renderer and material system, world streaming
/ LOD / spatial grid, editor controls, interior construction, vehicle-editor
UI, package management, commerce logic and persistence, dashboard generation.

## Offscreen rendering

The editor supports headless/offscreen output for automated verification without
opening a window, e.g.:

```sh
VodkaEdit --world-region <tiles.csv> [x y radius] [out.obj]
```

The whole editor runs off screen too. `--ui-check` clicks through it on a made-up
house and needs only a GPU. `--ui-world` opens a property at a place of the real
world, waits for its surroundings to load, compares them with the heights measured
in the game when there is a map scan, and measures the frame time. It needs the game
and the reader; its pictures show the game's assets and must not be shared.

```sh
VodkaEdit --ui-check [folder]
VodkaEdit --ui-world <x> <y> <z> [heading] [folder]
```

A release is tried in its real windows, on a desktop that nobody sees, so it disturbs
no one. It finds the buttons by name, through the interface for screen readers, and
needs a GPU but no game. Windows remembers the folders that were picked, as after any
use of its file dialogs.

```sh
powershell -File tools/window-check.ps1            # the release in dist/
powershell -File tools/window-check.ps1 -Release <folder> -Keep
```

`--world-region` streams a view-sized slice through the spatial grid + LOD and writes a
wireframe OBJ you can open in any viewer. Prefer offscreen artifacts as test
evidence; opening visible windows / launching the game is maintainer-gated.

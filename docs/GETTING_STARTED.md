# Getting started

A reproducible setup for working on MapMaster GTA on any machine, without the
maintainer's specific directory layout and — for most modules — without owning
GTA VI.

## Prerequisites

- **Rust** (stable, 2021 edition) — install via [rustup](https://rustup.rs).
- **Node.js** 18+ (for the dashboard generator and GitHub tooling).
- **Git**.
- Windows is the primary target for the editor and the C++ mods; the Rust
  crates also build on Linux/macOS for development and CI.
- Optional, for the C++ runtime mods: a C++17 toolchain and CMake (MSVC on
  Windows). See [BUILDING.md](BUILDING.md).
- Optional, for GitHub tooling: the [`gh` CLI](https://cli.github.com), authenticated.

You do **not** need GTA VI to work on most modules — see the
`environment:no-game-required` label and [TESTING.md](TESTING.md) on synthetic
fixtures.

## Clone and build

```sh
git clone https://github.com/SamoM225/map_masterGTA.git
cd map_masterGTA/editor
cargo build --release          # builds vodka-editor (binary VodkaEdit) + vodka-view3d
```

## Run the tests

```sh
cd editor
cargo test -p vodka-editor
cargo test -p vodka-view3d
cargo fmt --all -- --check     # formatting (advisory in CI for now)
```

## Regenerate the dashboard

From the repository root:

```sh
node dashboard/generate.js
```

This rewrites `docs/*.json`, `dashboard/index.html`, `dashboard/progress.svg`,
and the `STATUS:AUTO` / `CONTRIB:AUTO` blocks in the README. Never hand-edit
those generated regions — change the `R(...)` entries in `dashboard/generate.js`
instead.

## What's git-ignored (and why)

- `editor/gamefiles/` — the archive **reader**. It reads the operator's own
  local game archives with the operator's keys. It, and any game bytes, names,
  or keys, are never committed. You do not need it to work on the tracked crates.
- `docs/research/`, `build-*/`, local caches, and anything under the mods install
  directory.

## Pick a task

Open the [Help Build section](../README.md) or the
[issue tracker](https://github.com/SamoM225/map_masterGTA/issues). Filter by
`good first issue`, `contributor-ready`, or `environment:no-game-required`. Then
read [CONTRIBUTOR_GUIDE.md](CONTRIBUTOR_GUIDE.md).

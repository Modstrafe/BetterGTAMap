# Architecture

How the parts fit, as built. For a mod author's view see [MODDING.md](MODDING.md); for the editor's use see [EDITOR.md](EDITOR.md).

## Parts

```
creator's machine                               player's machine
┌──────────────────────────┐                    ┌──────────────────────────────────────────┐
│ VodkaEdit (Rust, egui)   │   one .vodka file  │ game  ←  VODKA layer  ←  VodkaShop.dll   │
│  project folder          │ ─────────────────► │                              │           │
│  premises\*.json         │                    │  <mod data>\packages\*.vodka │ read at   │
│  vehicles\*.json         │                    │  <mod data>\premises\*.json  │ start     │
│  capability table (same) │ ◄───────────────── │  capabilities.json, packages-state.json  │
└──────────────────────────┘   reports, live    │  ownership record (per save slot name)   │
                               preview files    └──────────────────────────────────────────┘
```

| Part | Where | Language |
|---|---|---|
| SDK: log, JSON, files, hashes, natives, hooks, world, phone | `sdk/` | C++20 |
| Mod core (testable without the game) | `mods/shop/src/` as `shopcore` | C++20 |
| Mod glue: threads, game bridge | `dllmain.cpp`, `gamebridge.cpp` | C++20 |
| Editor | `editor/` | Rust |
| 3D view | `editor/view3d/` | Rust, glow |
| Capability table | `sdk/data/capabilities.json` | JSON, built into both |

The editor and the mod never link each other. They meet in three file formats: a premises file, a package, and the capability table. Each format has a reader on both sides and a test that crosses the boundary (`tools\test-property.ps1`).

## The original world is a reference

Nothing here copies, rewrites or ships the game's data. A property names models; the game supplies them. A package carries the creator's own text and pictures. The mod does not touch the game's files or its save; what it remembers (ownership) it keeps in its own folder.

## Capabilities

One table, `sdk/data/capabilities.json`, lists everything the product could do, with a status:

| Status | Meaning | May content that needs it be activated? |
|---|---|---|
| `verified` | seen in the game at least twice, once after a restart | yes |
| `experimental` | seen once, or only through a developer tool | yes |
| `unverified` | implemented and tested without the game | yes |
| `unsupported` | not implemented, or tried and failed | no |
| `blocked` | waits for a named decision or permission | no |
| `unknown` | nobody has tried | no |

The table is compiled into the mod (CMake turns the JSON into a byte array) and into the editor (`include_str!`). A unit test on each side parses it; the editor's test also fails when `docs/CAPABILITY_MATRIX.md` is not the text generated from it.

At start the mod narrows the table for the run it is in: another build of the game, no native runner, no bridge to the app, a missing native or a setting each turn capabilities off with the reason, and the result is written to `<mod data>\capabilities.json`. The editor lays that report over its built-in table when it opens the folder, and refuses a report from another version of the mod.

Packages are checked against the built-in table, not the narrowed one: they are read before the mod knows how the run went. In a run that cannot list or place anything, an accepted package simply shows nothing.

A status is changed by editing the JSON with the evidence (a finding number). Nothing in code promotes a status.

## Package (schema 2)

A ZIP archive whose entries are stored, not compressed.

| Entry | Content |
|---|---|
| `manifest.json` | schema, id, name, version, creator, description, least runtime version, game builds, required and optional capabilities, dependencies, conflicts, and the size and SHA-256 of every other entry |
| `commerce/properties.json` | `{"properties": [...]}`, each a premises of format 1 |
| `photography/<id>.png` | listing pictures, 512 × 512 |
| `doors/definitions.json` | door plans (needs `door.access`) |
| `vehicles/presets.json`, `commerce/tuning.json` | reserved names; never applied today |

Rules, the same in `package.cpp` and `package/v2.rs`:

- A file over 32 MiB, an entry over 8 MiB, more than 512 entries, a compressed or encrypted entry, ZIP64, a path with anything but `[A-Za-z0-9._-]` parts, a repeated path (case ignored), a wrong CRC, an entry the manifest does not list or lists with another size or hash: the package is refused.
- A package is taken whole or refused whole. Reasons to refuse: too new for this mod, made for another build, a required capability not usable, a missing dependency, a declared conflict, an id already taken.
- Activation runs on a copy of the catalog and is swapped in only when the whole package fits.
- Content behind an optional capability that is not usable is left out, and a note names what and why.
- Nothing in a package is executed. Pictures are decoded and re-encoded by the editor on export and on import, and only unpacked (as PNG, into `packages\.cache\<id>\`) by the mod.

Removal is deleting the file or moving it to `packages\disabled\`. Ownership is kept by property id, so a package put back returns what was bought and does not charge again.

The hash protects against damage and casual edits. It is not a signature: a package does not prove who made it.

## Purchase

The rule: never keep the player's money without giving the property.

```
Buy pressed (game thread)          estate thread                         disk
  request(id) ── accepted ──►  1. note_intent: pending{id, price}  ───►  ownership record (flushed)
  (no I/O)                     2. ask the game for the money
                               3a. taken    → own(id)              ───►  record: owned, pending gone
                               3b. not taken→ drop_intent          ───►  record: pending gone
                               3c. unknown  → stay pending
start of the game              recover(): every pending → owned    ───►  record
```

- One purchase per property can be in flight; a second press is answered "busy".
- If the record cannot be written at step 1, the game is never asked for money.
- "Unknown" (the game accepted the request and never confirmed) resolves in the player's favour at the next start.
- A record that could not be read at start is copied aside and never overwritten; nothing is sold until it is fixed.
- `buy_without_money` exists for development and defaults to off.

`shop::Purchases` holds this logic with no game calls in it; 93 checks drive it through a failure at each step, with a test wallet and a disk that fails on demand.

## Editor

`app.rs` owns the window and all interaction. Around it: `store.rs` (documents and undo), `model.rs` (formats), `checks.rs` (validation), `library.rs` (models), `scene3d.rs` → `view3d` (what is drawn), `terrain.rs`/`overview.rs`/`mapscan.rs` (the height map), `preview.rs`/`live.rs` (files shared with a running game), `package.rs` + `package/v2.rs`, `capability.rs`, `installed.rs` (the packages in the mod's folder; `app/packages.rs` is its screen).

`MapMasterSetup.exe` is a second program of the same crate: `setup_main.rs` (commands), `setup_window.rs`, `setup.rs` (what is put where), `release.rs` (what a release holds), `registry.rs`, `shortcut.rs`. It and the package manager change files only through `txn.rs`: new content is written beside the old and read back, then renamed into place, with a journal from which a change that was cut short is taken back at the next start.

Coordinates: X east, Y north, Z up, metres, as in the game. A property has a position and heading; objects are offsets from it.

What the 3D view shows of the world is a height field measured through the running game. It is labelled approximate, and it is not the game's geometry. Real geometry is blocked (see [ENGINEERING_AUDIT.md](ENGINEERING_AUDIT.md)).

## Decisions taken this cycle

| Decision | Why |
|---|---|
| Write-ahead purchase intent rather than "pay, then record" | A crash between the two cost the player money. |
| The mod reads packages itself | "Import" must not need the editor or a hand edit on the player's side. |
| Stored ZIP, no compression | A few hundred lines of reader that can be fuzzed, in two languages, with no dependency. |
| One capability table for both programs | Two lists drift; a package's "requires" must mean the same on both sides. |
| Doors travel in packages now, applied never | The format should not change when doors start to work; meanwhile the mod says plainly that it ignores them. |
| Schema 1 stays readable, is no longer written | Packages made this morning still open. |

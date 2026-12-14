# Engineering progress

Labels: NOT IMPLEMENTED · IMPLEMENTED · UNIT TESTED · INTEGRATION TESTED · VERIFIED IN EDITOR · VERIFIED IN GAME · HUMAN ACCEPTANCE TESTED · EXPERIMENTAL · BLOCKED · UNSUPPORTED · UNKNOWN. A label is the highest level reached, with evidence.

## Cycle 2 — 14 December 2026

Commits `28ea18e`, `d517473` and the documents after them. Local only.

Conditions: the owner was using the computer, so the game was not run and no editor window was opened. The installed mod in `D:\vodka_gta\mods` was not touched. The archive experiment was not opened.

### Implemented

| What | Label | Evidence |
|---|---|---|
| Purchase as a transaction: intent on disk, then money, then ownership; recovery at start; one purchase per property at a time | UNIT TESTED | `tests/unit/purchase_tests.cpp`, 93 checks |
| Durable file write (flush, then replace) | UNIT TESTED | `sdk/src/util.cpp` |
| Capability table shared by mod and editor; per-run report from the mod | UNIT TESTED | `package_tests.cpp`, `capability.rs` tests |
| Package schema 2: the mod's loader | INTEGRATION TESTED | `package_tests.cpp`; `tools\test-property.ps1` step 4 |
| Package schema 2: editor export, import, inspect, install, disable, enable, remove (command line) | INTEGRATION TESTED | `package/v2_tests.rs`; `tools\test-property.ps1` |
| Editor: "Capabilities" window; export notes; export of doors and pictures | IMPLEMENTED | compiles; not seen on screen |
| SHA-256 and CRC-32 in the SDK | UNIT TESTED | known vectors |
| `docs/CAPABILITY_MATRIX.md` generated from the table | UNIT TESTED | a test fails when they differ |
| 3D view: orbit around the selection (Alt + left drag), pan (middle drag), F on a selected prop, "Go to…" a position in the world | UNIT TESTED (camera math, coordinate parsing); wiring IMPLEMENTED | `view3d/src/camera.rs`, `scene3d.rs` tests; not seen on screen |

### Repaired

| What | Before | Now |
|---|---|---|
| Money taken, then a crash | the property was lost | owned at the next start |
| Ownership record could not be written | the property was given for the run and lost after | the game is not asked for money |
| Ownership record unreadable at start | overwritten with an empty one | kept, copied aside, nothing sold |
| Two quick presses of Buy | could charge twice | the second is refused |
| `buy_without_money` | on by default in code and in the shipped settings | off |
| Package (schema 1) refused doors, any unknown field, any model outside the 18 built in, and an existing target file | — | schema 2 carries doors, leaves unknown fields out with a note, accepts the creator's own tried models, replaces a file the dialog already asked about |

| W/A/S/D with Ctrl or Alt held | moved the camera, so Ctrl+S saved and flew backwards | shortcuts do not fly (UNIT TESTED) |
| Dragging a prop that was lifted, or that stands inside a building | thrown onto the height field, which is the roof | keeps its height; only a prop standing on the ground follows it (UNIT TESTED) |

### Replaced

Schema 1 packages are read and no longer written. The editor's `--export` now takes several ids.

### Changed behaviour a user will notice

- Runtime version 0.1.0 → 0.2.0. Ownership record format 1 → 2 (format 1 is read).
- A shipped `shop.json` now has `"buy_without_money": false`.
- New files in the mod's data folder: `capabilities.json`, `packages-state.json`, `packages\`.

### Tests run

| Suite | Result |
|---|---|
| editor `cargo test --locked` | 108 passed, 0 failed |
| view3d `cargo test --locked` | 45 passed, 0 failed |
| MSVC build | no errors, no warnings |
| `vmod_unit` | 2,581 checks, 0 failed |
| `tools\test.ps1 -Quiet` | all sections 0 failed |
| `tools\test-property.ps1` (g++) | passed |

Editor verification: none. In-game verification: none. Human usability verification: none.

### Blockers

1. BLOCKED — authentic geometry: the archive reader needs key material from the game's executable; the automatic security check refused that twice; not worked around. Owner's decision.
2. BLOCKED — every run of the game: the computer was in use.
3. UNKNOWN — a disposable game profile (`LARP_DATA_DIR`) was never tried.

### Continuation record

State: tree clean after the last commit. Build folder `build-audit` (ignored by git) holds the MSVC build; `build-contract` the g++ one.

To reproduce: the five commands at the top of [ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md).

Next step when the computer is free: "First session in the game" in [ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md), then the door survey.

Next step without the game: [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md), "Next, in this order", item 3.

Things a successor must not do: read key material from the game's executable or open `editor\gamefiles\` without the owner's word; start the game other than through `tools\game.ps1`; write into `D:\vodka_gta\mods` other than through `tools\install.ps1` with the game closed; open windows or run the game while the owner uses the computer.

## Cycle 1 — 14 December 2026 (earlier session)

Commits `8d697c6`, `586df2f`.

- IMPLEMENTED — package schema 1 in the editor, offline studio launcher, per-session preview opt-in, map provenance label, cut plane, solo and label controls.
- UNIT TESTED — editor 93, view3d 41.
- INTEGRATION TESTED — import of a schema 1 package into the mod's premises reader.
- VERIFIED IN EDITOR — two captures of the 3D view in `build-contract\run-6bb0bc1f-ee10-4f61-b355-e9a2ab87a0be`.

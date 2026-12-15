# Engineering audit

Date: 14 December 2026. Baseline: commit `586df2f`. State after this work cycle: commit `d517473` and later (see [PROGRESS.md](PROGRESS.md)).

## Scope and method

Everything in `vodka-mods` was read: the SDK (`sdk/`), the mod (`mods/shop/`), the lab and developer modules (`mods/lab/`, `mods/hello/`), the editor (`editor/`, `editor/view3d/`), tests, tools, and the knowledge base (`docs/kb/`, 43 findings, 21 dead ends, 22 decisions). Three parallel read-only reviews (knowledge base, editor, runtime) were combined with a direct reading of the purchase, catalog, wallet, game-bridge and package code.

Not opened: `editor/gamefiles/` (the archive experiment). On 13 December the automatic permission check refused, twice, the step that reads key material from the game's executable. That refusal stands until the project owner clears it; nothing in this audit works around it.

Not run: the game. The owner was using the computer, and no disposable game profile exists (see "Blockers"). No editor window was opened for the same reason, so nothing in this cycle carries the label VERIFIED IN EDITOR or VERIFIED IN GAME.

Checks that were run, all from a clean tree:

| Check | Baseline | Now |
|---|---|---|
| `cargo test --locked` (editor) | 93 passed | 108 passed |
| `cargo test --locked` (view3d) | 41 passed | 45 passed |
| `tools\build.ps1` (MSVC, `/W4`, static CRT) | builds | builds, no warnings |
| `vmod_unit` | 1,294 checks, 0 failed | 2,581 checks, 0 failed |
| `tools\test.ps1 -Quiet` (unit + 8 host sessions) | all passed | all passed |
| `tools\test-property.ps1` (g++, editor ↔ mod contract) | 1 chain | 3 chains, all passed |

## What the project is

A mod (`VodkaShop.dll`) loaded by the VODKA compatibility layer into the Xbox Series build of the game (build id `b99f876b74d4a77f`), and a standalone Rust editor (`VodkaEdit`). The layer offers a mod nothing beyond loading its DLL: no mod API, no virtual file system, no asset hooks. Everything the mod does in the game goes through natives called at fixed addresses (checked against the file's bytes) from a hook on one native, and through direct edits of the Real Estate app's data model on the game's heap.

## Classification

Categories as the directive defines them. "In game" always means the owner's game on this build.

### Runtime (the mod)

| Component | Class | Basis |
|---|---|---|
| Loading by the layer, logging, settings | Verified functional | F-0001…F-0010, every later run |
| Native runner (hook on `PLAYER_PED_ID`, calls on the script thread) | Verified functional | F-0033; 6 natives verified, the rest checked on the file only |
| Listings in the Real Estate app (`gamebridge.cpp`) | Functional but insufficient | Works (F-0032, F-0036, F-0038). At most 16 listings; the header count stays the game's own (S-015); "Owned" cannot be shown (S-014); no message after a purchase. A 16 MB heap search runs on the game thread each time a sheet opens. Raw writes into game objects are guarded only by a type check on the first field. |
| Listing pictures | Experimental | F-0030, F-0038: 512 × 512, 32 per run, seen in one run |
| Purchase with the game's money | Was broken, now implemented and unit tested | Before: money first, record later, a failed write still gave the property; a default setting sold for free. Now a write-ahead order (see [ARCHITECTURE.md](ARCHITECTURE.md)). The new order has not run in the game. |
| Ownership record | Verified functional in its old form; new form unit tested | F-0038 across restarts. The record is the mod's own file, not part of the game's save. Version 2 adds pending purchases and refuses to overwrite a record it could not read. |
| Objects at a property | Functional but insufficient | 18 models verified (F-0033, F-0036). Every object of every owned property is created at start; no streaming by distance, no retry, no removal on package removal within a run. |
| "Set Destination", "View on Map" | Experimental | Both move the player to the property. No blip or route native is known. |
| Live preview, player position | Experimental | F-0038, F-0042 |
| Height scan of the map | Experimental | F-0040…F-0043. 9,787 tiles on this machine. Top surface only. A 125-minute scan once left the player stuck (F-0043). |
| Door lab (`worldlab.cpp`: `look`, `fan`, `ent`, `hide`, `unhide`) | Experimental, never run | Shape tests and entity natives are wired with public names; none was called in the game. |
| Existing interiors, new interiors, transitions | Missing | No code. |
| Vehicles (spawn, looks, handling, persistence) | Missing | A spawn native is in the table; never called. |
| Tuning commerce, own phone app | Missing | The game's phone has 14 apps and none for vehicles (F-0019, F-0026). A lab module once showed an inert tile (F-0028). |
| Photography in game | Missing | No camera control known. |
| Capability table and per-run report | New: implemented, unit tested | `sdk/data/capabilities.json`, `capabilities.cpp`, `capability.rs` |
| Package loader (schema 2) | New: implemented, unit and integration tested | `package.cpp`; with the capability table 1,194 checks, including a fuzz of the ZIP reader |
| Developer console export (`VodkaShop_Exec`, includes `buy`) | Functional, a risk | Exported from the DLL for the hot-reload tool. See "Open risks". |
| Fake host (`tests/host`, `fake_title`) | Functional but insufficient | Exercises loading, the generic shop and the phone lab. It never runs the estate thread or the game bridge, so the real-game path has no integration test. |

### Editor

| Component | Class | Basis |
|---|---|---|
| Documents, undo/redo, save, checks | Functional but insufficient | 200-step undo per document, one selection, no multi-select, copy/paste, scale or autosave. Edits go straight into the opened folder, which may be the live mod folder. |
| 2D plan | Functional | |
| 3D viewport (`view3d`) | Functional but insufficient | Flat-shaded boxes and a height field. Free-fly camera only: no orbit, no "focus selected", no jump to coordinates. No gizmos. No textures, instancing or frustum culling. The cut plane affects map meshes only. No wireframe or see-through mode. |
| Authentic world geometry, textures, collision, placements | Blocked | Needs the archive reader, which stops at the encrypted table of contents. |
| Looking behind a wall or door | Missing | The cut plane removes drawn surfaces; with a height field there is nothing behind them to see. |
| Terrain tiles and overview | Functional, approximate | Built from the height scan; labelled as such in the UI. |
| Prop library | Functional | 18 tried models plus the user's own list. |
| Doors | Partially implemented | Stored plans (label, offset, lock intent). One boolean-like field, not the capability model the directive asks for. Travel in packages since this cycle; the mod does not act on them and says so. |
| Vehicles | Partially implemented | Stored drafts; since 15 December 2026 the game's own models to choose from and to photograph; no delivery. |
| Photography | Missing | A cover is a picture file the creator chooses. |
| Packages | Was insufficient, now implemented and tested | Schema 1: one property, no doors, 18 built-in models only, read by the editor only. Schema 2: see [ARCHITECTURE.md](ARCHITECTURE.md). |
| Capability display | New: implemented, not seen on screen | "Capabilities" window and export notes. |
| `app.rs` | Technical debt | About 3,400 lines holding layout, input, polling and persistence. |

Defects found by reading. Fixed later in this cycle, with unit tests and not yet seen on screen: dragging with "follow ground" broke placement inside or above a building; W/A/S/D moved the camera while Ctrl was held, so Ctrl+S also moved it. Not fixed: number fields clamp a loaded value that is out of range without telling (inferred from the code, not reproduced); the live-preview write does a disk flush on the UI thread.

### Build, tests, tooling

| Component | Class |
|---|---|
| `tools\build.ps1`, `tools\test.ps1` | Verified functional (this cycle) |
| `tools\test-property.ps1` | Verified functional; now also the only test that crosses the editor/mod boundary |
| `tools\install.ps1`, `tools\game.ps1`, hot reload | Functional per the knowledge base; not exercised this cycle |
| Version control | Local git, no remote, by decision |
| Licence | Undecided (README). Builds stay local. |

## Blockers

1. **Authentic geometry.** `asset.archives` is blocked: archive headers are read, the table of contents is encrypted, and the key material sits in the game's executable. Reading it was refused twice by the automatic security check and was not worked around. This blocks the 1:1 map, real building models, looking behind doors from data, door placements, interior lists, vehicle models. Owner's decision.
2. **Runs of the game.** The owner was at the computer. Every item labelled "unknown" in the capability table needs runs.
3. **No disposable profile.** The layer documents `LARP_DATA_DIR`; it was never tried. Until it is, every run touches the owner's own save. Earlier incidents on that save (purchases that had to be refunded, deaths during a scan, a stuck player) are the reason this is listed as a blocker and not as an inconvenience.

## Open risks, in order

1. The game bridge writes into game objects found by a heap search, on assumptions verified for one build. A game or layer update turns these into crashes. The build id check stops the mod on another build; nothing checks the layer's version.
2. `VodkaShop_Exec` is exported and accepts `buy`. Any code in the process can call it. It is a developer tool and should not exist in a build meant for players.
3. Prices of $20,000 or more cannot be paid (the pocket holds less). The editor's checks refuse such a price; the mod itself lists it and the purchase then fails.
4. Objects are created once and never reconsidered; a model that fails to load is not retried.
5. The fake host does not cover the estate path. Purchase logic is tested through `shop::Purchases` in isolation; the glue in `dllmain.cpp` is not.

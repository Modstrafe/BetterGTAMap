# Modules

Module boundaries, where they live, what works, what's missing, and which
requirements they map to. Status is authoritative in
[requirements.json](requirements.json); this is the human map.

| Module | Primary source | Requirements | State on 16 December 2026 |
|--------|----------------|--------------|---------------------------|
| archive | `editor/gamefiles/`* | ARCH-01/02/03 | Table of contents and nested archives are read. Ciphered entries stay closed by decision ([SECURITY.md](../SECURITY.md)). |
| geometry | `editor/gamefiles/`* | GEOM-01/02/03 | Models become meshes with texture coordinates; other carriers (GEOM-03) not started. |
| texture | `editor/gamefiles/`* | TEX-01..05 | BC1 to BC7 and BC6H decode; small mips and arrays (TEX-05) in part. |
| material | `editor/gamefiles/`*, `editor/src/surfaces.rs`, `editor/src/app/paint.rs` | MAT-01..05 | Textures by name and slot, several materials a model. The game's colour palettes are not found, normal maps are open (MAT-04); a colour given by hand is an aid, not the game's. |
| rendering | `editor/view3d/` | REND-01/02/03 | The viewport and off-screen pictures use the same renderer. |
| world | `editor/src/worldload.rs`, `worldscene.rs`, `gamedetect.rs`, reader* | WORLD-01..04 | Real regions load around the open place; streaming along with the camera in part (WORLD-03). |
| inspector | `editor/view3d/src/inspect.rs`, `editor/src/collision.rs`, `surroundings.rs` | INSP-01/02/03 | Free camera, cuts, wireframe, hidden rooms, collision view. |
| editing | `editor/src/app/`, `arrange.rs`, `recovery.rs` | EDIT-01 | Several objects at once, handles, clipboard, list of contents, recovery of unsaved work. |
| doors | `editor/src/doors.rs`, `view3d/src/doorway.rs` | DOOR-01/02 | Doors of the game are found, measured and planned. Opening them is not started (DOOR-02). |
| interiors | `editor/src/builder.rs`, `rooms.rs`, `swing.rs`, `transitions.rs`; `mods/shop/src/leaf.cpp`, `transition.cpp` | INT-01/02/03 | Rooms of one's own size with doorways, doors that turn, whole rooms of the game joined and furnished, entrances that move the player. Unlocking the game's interiors is not started (INT-01). |
| vehicles | `editor/src/vehicles.rs`, `app/garage.rs` | VEH-01/02 | All vehicles of the game as whole models, with a paint that is chosen and saved. The mod delivers none. |
| photography | `editor/src/photo.rs`, `app/studio.rs` | PHOTO-01 | A studio with any size, lens, light and a series. Pictures by the running game are open. |
| commerce | `mods/shop/`, `editor/src/store.rs` | COMM-01/02/03 | Listings, purchase and ownership in the game's Real Estate app. A tuning marketplace is not started. |
| packages | `editor/src/package/`, `made.rs`, `installed.rs`; `mods/shop/src/package.cpp`, `reload.cpp` | PKG-01..04 | `.mmgta` (and `.vodka`): made, checked, installed, updated, rolled back and removed, in the editor and in the mod. |
| runtime | `mods/shop/src/premises.cpp`, `stream.cpp`, `sdk/` | RUN-01 | Objects near the player, hooks of one build of the game. |
| compatibility | `sdk/data/capabilities.json`, `editor/src/capability.rs` | PROD-03 | One table says what works in which build; both sides read it. |
| product | `editor/src/setup*.rs`, `release.rs`, `tools/release.ps1` | PROD-01/02 | Setup with update, repair and removal; portable ZIP with checksums. |
| infra | `dashboard/`, `.github/`, `tools/` | INFRA-01..04 | Registry, dashboard, CI, two mirrors, backups. No public release. |

None of what came after 13 December 2026 was seen in the running game: see
[IN_GAME_TEST_PLAN.md](IN_GAME_TEST_PLAN.md).

\* `editor/gamefiles/` is the git-ignored archive **reader**; its findings are
preserved structurally in [world-format.md](world-format.md) and other docs. The
tracked editor does not depend on it.

## Interfaces worth knowing

- **Neutral world interchange** — the reader emits `cx,cy,cz,sx,sy,sz` CSV (no
  asset names/keys); `vodka_view3d::world::parse_world_tiles` consumes it;
  `editor::worldregion::WorldRegion` streams/LODs it; `VodkaEdit --world-region`
  drives it headlessly. This is the seam between authorized local data and
  committed code.
- **Package schema** — `.mmgta` is the format, `.vodka` its first name. The editor
  (`package/v2.rs`) and the mod (`package.cpp`) each have a reader of their own;
  `tools/test-property.ps1` holds them together.
- **What a room or door may say** — `swing.rs` and `transitions.rs` repeat the
  limits of `leaf.h` and `transition.h`; their tests use the same cases.
- **Registry** — `dashboard/generate.js` `R(...)` entries are the single source
  of truth for status; everything else (JSON, dashboard, README blocks, issues)
  is generated or derived.

For each module's deeper design see [ARCHITECTURE.md](ARCHITECTURE.md) and the
module-specific docs ([world-format.md](world-format.md), [EDITOR.md](EDITOR.md),
[MODDING.md](MODDING.md), [MAP-SCAN.md](MAP-SCAN.md)).

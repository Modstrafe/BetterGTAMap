# Implementation plan

The backlog, ordered. Statuses use the labels of [PROGRESS.md](PROGRESS.md). "Needs" names what stops an item; an item with no "needs" can be worked on today.

Three things stop most of what is left. They are the owner's to decide and are listed first because the order of everything below depends on them.

| # | Decision | What it unlocks |
|---|---|---|
| D1 | When the computer is free for runs of the game | Every `unknown` capability; verification of this cycle's work |
| D2 | A disposable game profile (`LARP_DATA_DIR`, untried) or runs on the owner's save with a backup | Any run that buys, moves the player or scans |
| D3 | Whether the archive reader may read key material from the game's executable | Authentic geometry, the 1:1 map, door and interior data, vehicle models |

## Milestone 0 — Audit, baseline, records

| Item | Status |
|---|---|
| Local git baseline, no remote | done (`8d697c6`) |
| Audit with classification | done ([ENGINEERING_AUDIT.md](ENGINEERING_AUDIT.md)) |
| Build and tests reproducible from a clean tree | done ([ACCEPTANCE_TESTS.md](ACCEPTANCE_TESTS.md)) |

## Milestone 1 — Commerce that cannot lose money

| Item | Status | Needs |
|---|---|---|
| Transactional purchase, recovery at start | UNIT TESTED | D1+D2 to verify in game |
| Record never overwritten when unreadable | UNIT TESTED | |
| `buy_without_money` off by default | IMPLEMENTED | |
| Editor refuses a price the pocket cannot hold ($20,000 and more) | UNIT TESTED (was there already: `checks.rs`) | |
| Remove `buy` from the exported developer console in player builds | NOT IMPLEMENTED | |
| Integration test of the estate glue in the fake host | NOT IMPLEMENTED | a fake of the app's data model |
| Correct "N Properties Available" | UNSUPPORTED (S-015) | D1: find where the app keeps the number |
| "Owned" on a bought listing | UNSUPPORTED (S-014) | D1 |
| A message to the player after a purchase | UNSUPPORTED | D1: a native for notifications |
| Destination as a map marker, not a teleport | EXPERIMENTAL (teleports) | D1: blip or waypoint natives |

## Milestone 2 — Capabilities and packages

| Item | Status | Needs |
|---|---|---|
| One capability table in mod and editor | UNIT TESTED | |
| Per-run report by the mod, read by the editor | UNIT TESTED (both ends apart) | D1 to see a real report |
| Package schema 2: mod loader | INTEGRATION TESTED | D1 to verify in game |
| Package schema 2: editor export, import, inspect, install, disable, remove | INTEGRATION TESTED (command line) | a window session to verify the buttons |
| Package manager window in the editor (list, switch, remove) | VERIFIED IN EDITOR | "Packages", off screen, cycle 45 |
| Objects of a removed package disappear within a run | NOT IMPLEMENTED | |
| Publisher identity (signature) | NOT IMPLEMENTED | a product decision on keys |
| Layer version in the build check | NOT IMPLEMENTED | D1 |

## Milestone 3 — A real 3D editor

| Item | Status | Needs |
|---|---|---|
| Orbit camera, pan, focus on selection, go to coordinates | UNIT TESTED (camera math, parsing); wiring IMPLEMENTED | a window session |
| Keyboard: modifiers must not move the camera | UNIT TESTED | a window session |
| Move/rotate gizmo, multi-select, copy/paste | NOT IMPLEMENTED | |
| Placement above ground and inside (no forced ground follow) | UNIT TESTED | a window session |
| Work on a project copy, publish to the mod folder on demand | NOT IMPLEMENTED | |
| Split `app.rs` | NOT IMPLEMENTED | best done with the items above |
| Authentic geometry, textures, collision | BLOCKED | D3 |
| See-through and wireframe inspection of real geometry | BLOCKED | D3 |

The camera, input and gizmo math lives in `view3d` and can be unit tested without a window; what is drawn needs a window session.

## Milestone 4 — Doors and existing interiors (Journeys A, B)

| Step | Status | Needs |
|---|---|---|
| Door survey with the lab module: shape tests around the player, entity under the crosshair, model, collision | never run | D1+D2 |
| Is a door an object of its own or part of the building? Can it be hidden, moved, or its collision turned off? | UNKNOWN | D1+D2 |
| Is there anything behind it (interior id at a point, collision probes)? | UNKNOWN | D1+D2, or D3 |
| Door data model: identity, kind, state, lock, collision, what is behind, evidence per field | NOT IMPLEMENTED | the survey's answers |
| Apply a door definition from a package; restore on removal | NOT IMPLEMENTED | `door.access` |

No substitute is planned here. A stuck-on door or a teleport does not count as a door that opens. The doors of one's own in a room that somebody builds (`door.leaf`, cycle 49) are a part of Milestone 5 and close nothing here.

## Milestone 5 — Changing and building interiors (Journeys C, D)

Needs Milestone 4 and `interior.existing`. Furniture in an existing interior is the same mechanism as objects at a property once an interior can be entered.

## Milestone 6 — Photography

| Item | Status | Needs |
|---|---|---|
| Pictures from the editor's view | VERIFIED IN EDITOR for vehicles and places, off screen; any size, light and a series with the photo studio | colours of painted surfaces; shadows and lamps |
| Pictures from the game with a controlled camera | UNKNOWN | D1: camera natives, hiding the interface |

## Milestone 7 — Vehicles (Journeys F, G)

| Item | Status | Needs |
|---|---|---|
| Spawn a vehicle | UNKNOWN | D1+D2 |
| Looks, handling, persistence | UNKNOWN | D1+D2 |
| Vehicle model in the editor | VERIFIED IN EDITOR, off screen (15 December 2026), with a chosen paint | the game's own paints and detailed wheels |
| An app in the game's phone to sell from | EXPERIMENTAL (inert tile, lab only) | D1 |

## Milestone 8 — Sharing, removal, recovery (Journeys H, I, J)

| Item | Status |
|---|---|
| Share one file, recipient needs no map | INTEGRATION TESTED without the game |
| Disable or remove a package | INTEGRATION TESTED without the game; world overrides do not exist yet |
| Incompatible package, missing dependency, unsupported operation → clear error, nothing changed | UNIT TESTED |
| Failed or interrupted purchase | UNIT TESTED |
| Interrupted connection to the game (preview, scan) | partly; F-0043 is unresolved |

## Milestone 9 — Production

Licence decision, dependency licences, a build for players without developer exports, a second machine.

## Next, in this order

1. With D1 and D2: install the build, verify purchase order and package loading in game, read the first real `capabilities.json`.
2. Same session: the door survey (Milestone 4, first three rows). Its result decides the door data model.
3. Without the game, any time: Milestone 3 gizmo and multi-select, working on a project copy, the package manager window, removing `buy` from the exported console.
4. A window session with the owner away or watching: see everything listed as "not yet seen on screen" in [EDITOR.md](EDITOR.md).

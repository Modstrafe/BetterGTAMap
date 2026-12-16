# Acceptance tests

## Automated, without the game

From `vodka-mods`, on Windows with Rust, Visual Studio's C++ tools, and MinGW g++ with CMake and Ninja on the path. None of these opens a window or touches the game, its saves, or the installed mod.

```powershell
cargo test --locked --manifest-path editor/Cargo.toml          # 193 tests
cargo test --locked --manifest-path editor/view3d/Cargo.toml   # 45 tests
.\tools\build.ps1 -BuildDir build-audit                        # MSVC, /W4
.\tools\test.ps1  -BuildDir build-audit -Quiet                 # unit: 5,772 checks; the host sessions
powershell -NoProfile -File tools\test-property.ps1            # editor <-> mod, built with g++
powershell -NoProfile -File tools\test-session-prepare.ps1     # the session script, on made-up folders: 56 checks
```

`-Quiet` leaves out the host checks that show a window. `test-property.ps1 -Visual` adds two screenshots of the editor and does open its window.

### What `test-property.ps1` proves

It builds the debug editor and the mod's core with a second compiler, then in a fresh `build-contract\run-<guid>` folder:

1. The editor writes the "Workshop yard" template; the script adds a 640 × 360 picture and a door plan, as a creator would.
2. `--export` writes a package. `--package info` reads it back.
3. `--package install` puts it into an empty mod folder.
4. The mod's own loader (`package::add_folder`, the function `VodkaShop.dll` calls at start) takes it: one listing at $4,500 with 11 objects; the picture unpacked into the cache as a 512 × 512 PNG; a note that the door plan is not applied; a second read adds nothing; with `world.props` switched off the package is refused whole.
5. `disable`, `enable`, the loader again, `remove`; no file is left.
6. The mod's code writes a package; the editor reads it.
7. The packages for a session in the game are written and read back, each with the result the plan expects of it.
8. `--import` unpacks the first package into another project; `--check` passes; the mod's premises reader takes the result.

A failure in any step stops the script with a non-zero exit code.

## Journeys

Status against the directive's final criteria. A journey counts only when a person has done it in the game.

| Journey | Status | What exists | What stops it |
|---|---|---|---|
| A. Discover an existing interior | BLOCKED | nothing usable: a height field has no doors | archives (D3), or a door survey in game (D1+D2) |
| B. Unlock without construction | UNKNOWN | door plans travel in a package; a lab module with untried door probes | D1+D2 |
| C. Modify an existing interior | UNKNOWN | objects can be placed at a point | B |
| D. Create a new interior | NOT IMPLEMENTED | — | walls, collision and a way in are unsolved; B's findings first |
| E. Sell a property | partly VERIFIED IN GAME (earlier), partly UNIT/INTEGRATION TESTED | listing, picture, purchase with game money, ownership after restart were seen in game (F-0038) with the old loader and purchase order; package import and the new order are tested without the game | D1+D2. The listing count is wrong (S-015), so E cannot pass in full yet. A photo is a chosen file, not a photograph. |
| F. Configure a vehicle | UNKNOWN | drafts in the editor | D1+D2, D3 for the model |
| G. Sell tuning | UNSUPPORTED | — | no app in the game's phone to sell from; F |
| H. Share content | INTEGRATION TESTED without the game | one file, read by the mod's loader, no map needed | D1 on this machine; a second machine |
| I. Remove content | INTEGRATION TESTED without the game | disable/remove; ownership kept | with live reload and streaming on, its objects go in the same run (not seen in the game yet); no world overrides exist to restore |
| J. Recover from failure | UNIT TESTED | refused packages leave the catalog untouched; purchases recover; an unreadable record is kept | D1+D2 for the purchase cases in game; F-0043 (scan) open |

## First session in the game

The objects near the player, the transitions and the packages that change during a run have a plan of their own, with the preparation that every session needs: [IN_GAME_TEST_PLAN.md](IN_GAME_TEST_PLAN.md). Its preconditions, a lawfully obtained copy of the game first, hold for this list too, and its backup and proof replace step 2.

Before anything else, in this order, and stop at the first surprise:

1. Record the game build, the layer version and the installed mod version. Close the game.
2. Try `LARP_DATA_DIR` with an empty folder and see whether the layer starts with a fresh profile. If it does, every later step runs there. If it does not, back up `%APPDATA%\app.skuza.vodka\data\7952987A\saves` (copy, with hashes) and the mod's ownership record, and get the owner's word before continuing on the real save.
3. Install the build with `tools\install.ps1`.
4. Start through `tools\game.ps1`. Read `capabilities.json` and `packages-state.json`.
5. Install the contract test's package. Restart. Is the listing there with its picture?
6. Note the pocket money. Buy. Was the money taken once, is the property there after a restart, does the record show it owned and nothing pending?
7. Kill the game between "Buy" and the confirmation, twice. Start again. Expected: owned, charged at most once.
8. Remove the package. Restart. Listing gone; record keeps the purchase. Put it back: owned, not charged.
9. Cleanup: remove the test package; on the real save, restore the ownership record from the backup and return the money as the knowledge base describes for earlier test purchases.

Then the door survey.

## Door survey (never run)

The question it answers: what is a door of the game, seen from a script? The answer decides the door data model and whether Journeys A and B are possible on this build without the archives. It uses the lab module `WorldLab.dll` (commands in the head of `mods/lab/worldlab.cpp`), loaded with `tools\probe.ps1`; the natives it calls have public names only and were never called by this project, so every step is one command, read the log, then decide.

Pick three doors beforehand: one the game opens itself (a shop), one of a building that is closed, one garage door. At each, standing 2 m in front and looking at it:

| Step | Command | What to write down |
|---|---|---|
| 1 | `look` | Did the ray hit an entity with a model of its own, or the building? Model hash, position, heading. A crash or a refused native ends the survey for that native. |
| 2 | `fan` at heights 0.3, 1.0, 1.8 | The outline of the wall and the door at three heights; is anything behind the door plane within 15 m? |
| 3 | `ent` with `"collision": false` | Is the change read back? Can the player walk through? What is seen behind: a room, nothing, the sky? |
| 4 | `ent` with `"heading"` +90 | Does the door turn about its hinge or about its centre? Does it stay turned? |
| 5 | `ent` with `"visible": false`, then `hide` | Which of the two removes it from view, and does collision go with it? |
| 6 | `unhide`, `ent` with the first values | Is everything as before? If not, restart the game and note that the change did not survive (or did). |

Stop rules: any freeze or crash; the player stuck, falling or dead; anything that is still changed after step 6 and a restart. Record each as a finding in `docs/kb/nalezy.md` and set the statuses of `door.discover`, `door.state`, `door.access`, `door.replace`, `interior.detect` and `world.entity_override` in `sdk/data/capabilities.json` from what was seen, not from what was hoped.

## A person at the editor

Not done this cycle. In an offline project:

1. Press "Capabilities": the list opens, "Find" narrows it, unknown items read UNKNOWN.
2. Export the selected property, import it into an empty project, and compare. The notes under "Export…" name the door plans when there are any.
3. In the 3D view: select a prop, hold Alt and drag with the left button (the camera goes around the prop, the prop is not moved); drag with the middle button (the view slides); press F (the prop fills the view); press Ctrl+S (the file is saved, the camera stays).
4. "Go to…": type `-461, 1223.5` and press Enter; the camera looks at that point.
5. Lift a prop with Shift + drag, let go, drag it sideways: it keeps its height. Drag a prop that stands on the ground across a building: it climbs onto the roof, as before.

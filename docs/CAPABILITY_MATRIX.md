# Capability matrix

Generated from `sdk/data/capabilities.json` with `VodkaEdit --capabilities --markdown`. Edit that file, not this one. The same table is built into the mod and the editor.

Runtime 0.3.0 · table of 2026-12-16 · game build `b99f876b74d4a77f` (Xbox Series master 1.0.2.1, VODKA 0.6.3)

| Status | Meaning | Count |
|---|---|---|
| VERIFIED IN GAME | Seen working in the game at least twice, once after a restart of the game. | 3 |
| EXPERIMENTAL | Seen working in the game once, or only through a developer tool. May fail. | 11 |
| IMPLEMENTED, NOT VERIFIED IN GAME | Implemented and tested without the game. Not yet seen in the game in this form. | 9 |
| UNSUPPORTED | Not implemented, or tried in the game and it did not work. | 6 |
| BLOCKED | Cannot be done until a named decision or permission is given. | 1 |
| UNKNOWN | Nobody has tried it in this build of the game. | 11 |

## Commerce

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Listings in the game's Real Estate app (`estate.listing`) | VERIFIED IN GAME | F-0032, F-0036, F-0038 | At most 16 listings of the mod. They need at least one listing of the game's own in the app to copy from. |
| Correct "N Properties Available" header (`estate.listing_count`) | UNSUPPORTED | S-015 | The header keeps the game's own number. One attempt to change it failed; the place of the number is not found yet. |
| Own picture on a listing (512 x 512) (`estate.photo`) | EXPERIMENTAL | F-0030, F-0038 | At most 32 pictures per run of the game. Larger than 512 pixels was not tried. |
| Buy with the pocket cash of the game (`estate.purchase`) | IMPLEMENTED, NOT VERIFIED IN GAME | F-0034, F-0038 for the earlier order of steps; unit tests for the new one | The purchase is written down before the money is asked for (since runtime 0.2.0). That order has not run in the game yet. A price of $20,000 or more cannot be paid: the game's pocket holds less. |
| Ownership kept across restarts of the game (`estate.ownership`) | VERIFIED IN GAME | F-0038 | Kept by the mod per slot name, not inside the game's save. Loading an older save of the game does not take a property away. |
| "Owned" shown on a bought listing (`estate.owned_label`) | UNSUPPORTED | S-014 | A bought listing shows an empty price line. Own texts with the game's formatter did not work. |
| Set Destination and View on Map (`estate.destination`) | EXPERIMENTAL | F-0038 | Both buttons move the player to the property. No route or map marker is set: no native for a blip or waypoint is known in this build. |
| Message to the player after a purchase or a refusal (`estate.feedback`) | UNSUPPORTED | F-0038 | The app's sheet closes without a message. The reason is written to the mod's log only. |
| Own app tile in the game's phone (`phone.app_tile`) | EXPERIMENTAL | F-0028 | Shown once in a lab module; selecting it does nothing. Not part of the mod. |
| Tuning packages sold in the game's phone (`tuning.listing`) | UNSUPPORTED | F-0019, F-0026 | No vehicle, car-sales or tuning app is known in the game's phone. Needs phone.app_tile first. |
| Whole vehicles sold in the game's phone (`vehicle.sale`) | UNSUPPORTED | none | Not implemented. Needs vehicle.spawn, vehicle.persist and phone.app_tile. |

## World

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Objects of the game placed at a property (`world.props`) | VERIFIED IN GAME | F-0033, F-0036 | 18 object models were seen to appear. Other model names are untried and may not exist. |
| Turning a placed object (`world.prop_heading`) | EXPERIMENTAL | F-0039 | Turned about the vertical axis only. Seen in one run. |
| Objects appear and disappear with distance (`world.prop_streaming`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit tests (stream, premises against stand-ins); F-0033 | Implemented, not verified in game. Made within 120 m, taken away beyond 160 m, nearest first, a few at a time, 256 at once. Making an object is proven; deleting one only from the script that made it, and that script may have ended: the object then stays and is not made twice. Switch: prop_streaming. |
| Hiding, moving or changing objects the game placed itself (`world.entity_override`) | UNKNOWN | none | The natives are in the lab module with public names only; none was ever called in the game. |
| New models and textures that are not in the game (`world.custom_models`) | BLOCKED | D-019 | Needs rebuilt game archives and a patched signature check. Outside the project's rules. |
| Ground heights measured through the running game (`world.heightmap`) | EXPERIMENTAL | F-0040, F-0041, F-0042 | The top surface only: roofs, no walls, nothing under a roof. Not the game's own geometry. |

## Assets

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Reading the game's own archives (models, textures, placements, collision, interiors) (`asset.archives`) | EXPERIMENTAL | docs/world-format.md; VodkaEdit --ui-world at four places (15 Dec 2026) | The owner cleared reading key material from their own copy of the program (14 Dec 2026). Placements, models and textures of the world are read and shown in the editor at their real places, the ground with all its textures; heights agree with those measured in the running game (median difference 0.00 m). The game's interiors are read with their rooms, openings and furniture, and the collision of the map and of objects. Not read: tint palettes, files with a cipher of their own. One build was validated. Keys stay in process memory; nothing from the game is committed, logged or packaged. |

## Doors

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Finding the doors the game already has (`door.discover`) | EXPERIMENTAL | VodkaEdit --ui-world at four places, docs/PROGRESS.md cycle 33 (15 Dec 2026) | The editor lists and measures the doors that are objects of their own around a place, from the game's files. Doors that are part of a wall's mesh are found only by clicking them. Nothing was compared with the doors of the running game; the shape tests in the lab module were never called. |
| Reading whether a door of the game is open, closed or locked (`door.state`) | UNKNOWN | none | IS_DOOR_CLOSED has a public name only. |
| Unlocking, locking or opening a door of the game (`door.access`) | UNKNOWN | none | No door setter has a public name in this build. Packages may carry door plans; the mod does nothing with them and says so. |
| Replacing a door that is an object of its own (`door.replace`) | UNKNOWN | none | Needs world.entity_override. |
| A door of one's own: an object with a hinge that opens for the player (`door.leaf`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit tests (leaf, premises against stand-ins) | Since runtime 0.3.0. Implemented, not verified in game. A prop with "swing" is turned about its hinge while the player is near and back when they leave, by moving and turning an object of the mod. It has no lock, and whether it pushes or blocks the player while it moves is unknown. Not a door of the game (see door.access). Switch: door_leaves; without it the door stands open. |

## Interiors

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Telling what is behind a door or wall (`interior.detect`) | EXPERIMENTAL | VodkaEdit --ui-world at four places, docs/PROGRESS.md cycle 33 (15 Dec 2026) | The editor tells it from the loaded geometry of real buildings and knows the game's own interiors with their rooms and ways in. The height map cannot answer it. Not compared with the running game. |
| Using an interior the game already has (`interior.existing`) | UNKNOWN | none | Interior natives have public names only. Where the game's interiors are is known from its files (2,590 places); none was used through the running game. |
| A new interior built from objects of the game (`interior.custom`) | UNSUPPORTED | none | Not implemented behind a door of the game. A room that stands by itself is interior.room. The game has hardly any single walls or floors to build with, and no way to open its doors is proven. |
| A whole room of the game placed as one object and furnished (`interior.room`) | IMPLEMENTED, NOT VERIFIED IN GAME | VodkaEdit --ui-world at three places, docs/PROGRESS.md cycles 39 and 40 (16 Dec 2026) | In the editor 59 rooms, 44 with a way in, each solid; placed, joined, checked against the world and furnished there. The mod takes their numbers in place of names. None was put up in the running game: whether it loads them, lights them and hides the rain in them is unknown. |
| An entrance that moves the player to an interior elsewhere (`interior.transition`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit tests (transition, premises against stand-ins); F-0033, F-0038 | Implemented, not verified in game. Standing in an entrance a package describes moves the player to its spot inside, and back at the way out: a move, not a door. Moving the player is proven; that the floor of a room made of objects carries them is not, so a fall puts them back. The mod cannot tell whether the player sits in a vehicle. Switch: interior_transitions. |

## Vehicles

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Making a vehicle of the game appear (`vehicle.spawn`) | UNKNOWN | none | The native's address is checked on the file; it was never called by this project. |
| Paint, wheels, parts and other looks of a vehicle (`vehicle.customize`) | UNKNOWN | docs/research/editor-map-vehicles-doors.md | Public sources say this build has no colour setter; looks are built from part "recipes". Nothing was tried. |
| Engine, brakes, grip and other handling of a vehicle (`vehicle.handling`) | UNKNOWN | none | Sources are silent. |
| A vehicle or its tuning kept across restarts of the game (`vehicle.persist`) | UNKNOWN | none | Nothing public about garages or saved vehicles. |
| The vehicle's real model in the editor (`vehicle.view3d`) | EXPERIMENTAL | docs/world-format.md; VodkaEdit --ui-world (15 Dec 2026) | All 328 vehicles of one build are listed and shown in full detail. Paint is white, wheels are plain discs, and the files hold no names of vehicles. |

## Preview

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Live preview of a property in the running game (`preview.live`) | EXPERIMENTAL | F-0038, F-0042 | Places and moves objects and can move the player. Does not touch money or ownership. |
| Where the player is, shown in the editor (`preview.player_position`) | EXPERIMENTAL | F-0042 |  |

## Photography

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Pictures rendered by the editor (`photo.editor`) | IMPLEMENTED, NOT VERIFIED IN GAME | VodkaEdit --ui-check and --ui-world, docs/PROGRESS.md cycles 41 and 46 (16 Dec 2026) | A property is photographed from its 3D view, a vehicle from its own, 512 x 512 for the game; the photo studio takes a property in any size up to 4096 x 4096, in a chosen light, and in a series. The light is the editor's: no shadows, no lamps. Such a picture was not seen in the game's phone yet. It shows the game's own models and is left out of packages. |
| Pictures taken in the game with a camera the editor controls (`photo.game`) | UNKNOWN | F-0037 | The game's window can be captured by a developer tool. No camera control and no way to hide the game's interface is known. |

## Packages

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| One package file (.mmgta or .vodka) read by the mod itself (`package.v2`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit and contract tests | Since runtime 0.2.0. The file goes into the mod's packages folder; it is read at the start of the game, and with package.live_reload while it runs. |
| Packages picked up without restarting the game (`package.live_reload`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit tests (reload) | Implemented, not verified in game. The packages folder is looked at every two seconds; a file that cannot be used leaves things as they were. Property files of the premises folder are still read once, and a listing's changed picture shows at the next start. Switch: package_live_reload. |
| A higher version takes the place of a package, and the last copy that worked is kept (`package.update`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit tests (reload) | Implemented, not verified in game. Of two files with one package the higher version is used. When a file cannot be used, its last copy that worked is, and packages-state.json says so. Switch: package_updates. |

## Safety

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| A separate game profile for tests (`save.isolated_profile`) | UNKNOWN | none | The layer documents LARP_DATA_DIR for moving its data folder; it was never tried. Until it is, every test in the game runs on the player's own save (with a backup). |

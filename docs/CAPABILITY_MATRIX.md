# Capability matrix

Generated from `sdk/data/capabilities.json` with `VodkaEdit --capabilities --markdown`. Edit that file, not this one. The same table is built into the mod and the editor.

Runtime 0.2.0 · table of 2026-12-14 · game build `b99f876b74d4a77f` (Xbox Series master 1.0.2.1, VODKA 0.6.3)

| Status | Meaning | Count |
|---|---|---|
| VERIFIED IN GAME | Seen working in the game at least twice, once after a restart of the game. | 3 |
| EXPERIMENTAL | Seen working in the game once, or only through a developer tool. May fail. | 8 |
| IMPLEMENTED, NOT VERIFIED IN GAME | Implemented and tested without the game. Not yet seen in the game in this form. | 2 |
| UNSUPPORTED | Not implemented, or tried in the game and it did not work. | 10 |
| BLOCKED | Cannot be done until a named decision or permission is given. | 2 |
| UNKNOWN | Nobody has tried it in this build of the game. | 13 |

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
| Objects appear and disappear with distance (`world.prop_streaming`) | UNSUPPORTED | none | Not implemented: all objects of all owned properties are made at the start of the game. |
| Hiding, moving or changing objects the game placed itself (`world.entity_override`) | UNKNOWN | none | The natives are in the lab module with public names only; none was ever called in the game. |
| New models and textures that are not in the game (`world.custom_models`) | BLOCKED | D-019 | Needs rebuilt game archives and a patched signature check. Outside the project's rules. |
| Ground heights measured through the running game (`world.heightmap`) | EXPERIMENTAL | F-0040, F-0041, F-0042 | The top surface only: roofs, no walls, nothing under a roof. Not the game's own geometry. |

## Assets

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Reading the game's own archives (models, textures, placements, collision, interiors) (`asset.archives`) | EXPERIMENTAL | docs/research/archive-reader.md Step 2; editor/gamefiles tests + gamefiles-toc (inventory/tree/extract-scan/mesh) on the 12 archives | The owner cleared reading key material from their own copy of the program (14 Dec 2026). The reader decrypts the table of contents with the game's own encoded block cipher, fully validates the columnar entry table (all 12 archives valid, 0 directories), recurses into nested archives (0 bad magic), and extracts resources: chunk-table decode plus an own DEFLATE/zlib decoder, verified on 400/400 unencrypted levels.rpf resources decompressing to the exact declared size. Drawable (.zdr) geometry is decoded to a compact triangle mesh (positions + normals + indices): verified on 200 real levels.rpf drawables (2.27M vertices, 3.44M triangles; decoded positions fall exactly inside each drawable's own bounding box; meshlet counts self-consistent in 7,770/7,770 geometries). Textures (.ztd, type 5) are decoded to images: header/mip-layout parse verified on 2,629 textures, Gfx10 4 KiB de-tiling and format decode (R8G8B8A8, B8G8R8A8, BC1, BC3, BC4, BC5) verified on screen by decoding real textures to PNG. Not yet: BC7 (the majority format, needs its lookup tables) and BC6H; the other model carriers (.zdd/.zft/.zvert) and map placements; per-file AES-CTR; texture-coordinate/material mapping to show a textured mesh; and wiring into the editor's 3D view. Keys stay in process memory; nothing from the game is committed, logged or packaged. |

## Doors

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Finding the doors the game already has (`door.discover`) | UNKNOWN | none | Needs either asset.archives (door placements) or the shape-test natives in the running game. The shape tests are in the lab module and were never called. The editor can measure a door that is clicked in loaded geometry; so far only made-up houses were measured. |
| Reading whether a door of the game is open, closed or locked (`door.state`) | UNKNOWN | none | IS_DOOR_CLOSED has a public name only. |
| Unlocking, locking or opening a door of the game (`door.access`) | UNKNOWN | none | No door setter has a public name in this build. Packages may carry door plans; the mod does nothing with them and says so. |
| Replacing a door that is an object of its own (`door.replace`) | UNKNOWN | none | Needs world.entity_override. |

## Interiors

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Telling what is behind a door or wall (`interior.detect`) | UNKNOWN | F-0040 | The height map cannot answer it. The editor can tell from loaded geometry, tested on made-up houses only. Needs decoded buildings (asset.archives) or probing through the running game. |
| Using an interior the game already has (`interior.existing`) | UNKNOWN | none | Interior natives have public names only. No list of interiors exists. |
| A new interior built from objects of the game (`interior.custom`) | UNSUPPORTED | none | Not implemented. Objects can be placed (world.props), but walls, floors, collision and a way in are not solved. |
| An entrance that moves the player to an interior elsewhere (`interior.transition`) | UNSUPPORTED | F-0033 | Not implemented. Moving the player works; a trigger at a door and a way back do not exist. A fallback, not the goal. |

## Vehicles

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Making a vehicle of the game appear (`vehicle.spawn`) | UNKNOWN | none | The native's address is checked on the file; it was never called by this project. |
| Paint, wheels, parts and other looks of a vehicle (`vehicle.customize`) | UNKNOWN | docs/research/editor-map-vehicles-doors.md | Public sources say this build has no colour setter; looks are built from part "recipes". Nothing was tried. |
| Engine, brakes, grip and other handling of a vehicle (`vehicle.handling`) | UNKNOWN | none | Sources are silent. |
| A vehicle or its tuning kept across restarts of the game (`vehicle.persist`) | UNKNOWN | none | Nothing public about garages or saved vehicles. |
| The vehicle's real model in the editor (`vehicle.view3d`) | BLOCKED | D-022 | Needs asset.archives. |

## Preview

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Live preview of a property in the running game (`preview.live`) | EXPERIMENTAL | F-0038, F-0042 | Places and moves objects and can move the player. Does not touch money or ownership. |
| Where the player is, shown in the editor (`preview.player_position`) | EXPERIMENTAL | F-0042 |  |

## Photography

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| Pictures rendered by the editor (`photo.editor`) | UNSUPPORTED | none | The editor photographs a scene file off screen (VodkaEdit --photo). Not offered in the window, and not yet for a property. |
| Pictures taken in the game with a camera the editor controls (`photo.game`) | UNKNOWN | F-0037 | The game's window can be captured by a developer tool. No camera control and no way to hide the game's interface is known. |

## Packages

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| One package file (.mmgta or .vodka) read by the mod itself (`package.v2`) | IMPLEMENTED, NOT VERIFIED IN GAME | unit and contract tests | Since runtime 0.2.0. The file goes into the mod's packages folder; it is read at the start of the game. |
| Packages picked up without restarting the game (`package.live_reload`) | UNSUPPORTED | none | Not implemented: packages and property files are read once, at the start of the game. |

## Safety

| Capability | Status | Evidence | What to know |
|---|---|---|---|
| A separate game profile for tests (`save.isolated_profile`) | UNKNOWN | none | The layer documents LARP_DATA_DIR for moving its data folder; it was never tried. Until it is, every test in the game runs on the player's own save (with a backup). |

# Engineering progress

Labels: NOT IMPLEMENTED · IMPLEMENTED · UNIT TESTED · INTEGRATION TESTED · VERIFIED IN EDITOR · VERIFIED IN GAME · HUMAN ACCEPTANCE TESTED · EXPERIMENTAL · BLOCKED · UNSUPPORTED · UNKNOWN. A label is the highest level reached, with evidence.

## Cycle 57 — 16 December 2026 — slanted and round walls, stairs with a landing (INT-02)

EVIDENCE: UNIT TESTED by walking along the walls, over the floor, up every step and over the
landing; VERIFIED IN EDITOR, off screen, through the real controls (`--ui-check`), with made-up and
plain pieces, and the pictures looked at. Not seen in the game. No archive was read.

- **Slanted and round walls**: corners are dragged on the plan, cut or rounded. Six shapes with
  corners of 45 to 270 degrees are tested with two sizes of pieces: no gap in a wall, none in the
  floor, nothing that reaches into the room. Floor pieces reach out under a slanted wall, and the
  window says how far.

- **Landing**: the second half of the stairs comes back beside the first; tested turned four ways,
  with 1.9 m of air over the feet.
- **Closed corners**: walls reach round the outer corners, where a notch was left. On at first.
- INT-02 stays partial: no wall or floor of the game comes with the library, and none of it was
  tried in the game.

Editor 326 unit tests (+11 ignored), view3d 117.

## Cycle 56 — 16 December 2026 — rooms of any shape, windows, storeys (INT-02)

EVIDENCE: VERIFIED IN EDITOR, off screen, through the real controls (`--ui-check`), with made-up
pieces; the shapes are UNIT TESTED by walking along the walls, over the floor and up the stairs.
Not seen in the game. No archive was read.

- **Own shape**: any walls that meet at right angles. They are dragged on the plan, a double click
  makes a bay; doorways and windows stay where they are (`editor/src/floorplan.rs`).
- **Windows** with wall under and over them, and a piece that stands in them.
- **Storeys**, up to ten, with stairs at the same place in each and an opening over them. A test
  walks every step of two flights in four directions with 1.9 m of air over its feet.
- **Plain pieces** made by the program (`editor/src/basics.rs`), for a project with nothing in its
  library. Four rows make a room, three reach over the door. The game does not have them; the
  checks of the property say so. A house of 4 x 5 m with two storeys fits into the 256 objects.
- **Corrected:** models a user had brought in could not be chosen as pieces.
- **Found by looking at the pictures:** the window had grown taller than a small screen; a wall
  whose height the user had given was drawn 0.8 m high after it was built; stairs a hand's breadth
  from a wall left a strip no floor piece fits in. All three are corrected and checked.
- Not done then: slanted and round walls, stairs with a landing (cycle 57 has both).

Editor 317 unit tests (+11 ignored), view3d 117.

## Cycle 55 — 16 December 2026 — lawful product scope + end-to-end verification (SCOPE, M-SHIP)

EVIDENCE: a release built from committed HEAD `a728204`, then its real windows driven through
the whole user workflow on a desktop nobody sees, in a made-up computer where no game was read.
The game was not run and no archive was read.

- **Scope decision (maintainer, 2026-12-16).** The authentic-GTA core — extracting the game's
  world/assets and verifying changes inside a running game — has no lawful source on this machine
  ([SECURITY.md](../SECURITY.md)) and is **out of scope**. The shipped product is the lawful Studio +
  Runtime + SDK on own, imported (glTF) and synthetic data. The registry marks the 6 such
  requirements (ARCH-03, GEOM-03, DOOR-02, INT-01, VEH-02, COMM-03) out of scope — kept in the
  full-scope denominator so the headline is **not** inflated — and reports a separate lawful-product
  figure. MAT-04 and PKG-01 stay in scope as "known limitations". Dashboard, README (EN + SK),
  `docs/requirements.json` and milestones regenerated; M-DOORS retired as out of scope.
- **Lawful shipped product: 92.8 % implemented / 66.2 % verified over 45 requirements** (full
  original scope 85 % / 60.7 % over 51).
- **Release (INFRA-02).** `tools/release.ps1` on a clean worktree built MapMaster 0.2.0
  (Runtime 0.3.0), packed the zip twice byte-identical (sha256 `8fa55ee7…`), 49 files, 0 not whole,
  installed and removed on a made-up computer. Setup, ui and editor tests pass.
- **End-to-end (M-SHIP).** `tools/window-check.ps1` drove the real setup and Studio windows through
  install → template → a room of 54 pieces → save (66 props) → write a package → install it as a
  player → off/on → update → roll back → remove → put back → a vehicle saved and reopened →
  uninstall; what was made stayed. Final line: "The windows did what they should." Off screen,
  hidden desktop, no game.

Editor 306 unit tests (+11 ignored), view3d 117; setup 4, ui 1 (GPU-gated).

## Cycle 54 — 16 December 2026 — what of others may be used, and packed glTF (EDIT-02)

EVIDENCE: the list is checked by a program against the crates and the registry. The unpacking is
UNIT TESTED and was compared on files of Khronos. The game was not run and no archive was read.

- **[THIRD_PARTY.md](THIRD_PARTY.md)** has every library, tool, format, data source and host program:
  its licence, whether its use here is permitted, what it can do, what is connected, what is missing
  and what stands in the way. It also sorts the open requirements by what really blocks them.
- **What was found:** thirteen of the fifteen open requirements need an
  authorized source of the game's data or an authorized game to run. One of them has data with a
  cipher of its own; the others do not. The publisher's public notices of December 2026 are named in
  [SECURITY.md](../SECURITY.md).
- **Files packed with meshopt are read**, both versions and all filters. The vertex decoder is
  written here: the linked crate knows the older version only, and its filter for rotations is wrong
  for negative numbers. MeshoptCubeTest: vertices byte for byte as in its plain twin.
- Not checked against files of others: differences turned by bits ("channel mode 2"). No sample uses
  them; the test packs them itself, and the direction was read in the source of meshoptimizer.
- A release of 5f4318b was packed twice with the same result, with the C++ tests and those of the setup passing,
  installed on a made-up computer and removed again.

Editor 317 unit tests, 4 of the setup program, 1 of the interface; view3d 117.

## Cycle 53 — 16 December 2026 — a world that follows the camera (WORLD-03)

EVIDENCE: VERIFIED IN EDITOR, off screen, in the production renderer, with worlds of one's own. The
game's own world is still loaded one region at a time: cutting it up is new work on its archives.

- **"Import a world"** cuts a town into parts of 64 m, each in three levels of detail, with the
  textures once for all of them. "Which world" in the Map menu changes between it and the game's.
- **The 3D view loads what is near** as the camera moves, within a budget of memory, and keeps
  the nearest in full, the rest simplified, the horizon as one mesh for each part.
- Measured on a made-up town of 4 x 4 km with 33 million triangles, 5.6 km of flight, RTX 5060 Ti:
  median 10.4 ms a picture, 95 in 100 under 17.9 ms, longest 40.1 ms, 677 MB of memory at most.
- `--fly-world` repeats that measurement; `--ui-check` imports a town and flies through it.

Editor 311 unit tests, 1 of the interface; view3d 117.

## Cycle 52 — 16 December 2026 — materials, models of one's own, looks (MAT-04, VEH-02)

EVIDENCE: VERIFIED IN EDITOR, off screen; colours of materials measured in pictures of the GPU.

- **Materials** are drawn with normal maps, roughness, metal, occlusion, glow and lacquer.
- **glTF models and vehicles** come in with all of that, with their size, their maker and the
  licence the file names. Tests damage files byte by byte; nothing crashes.
- **Looks:** finish, trim, wheels and parts. Wheels and parts are real models that were brought in;
  nothing made up stands in for one that is missing. A look with a name is a tuning file.

Editor 304 unit tests, 1 of the interface; view3d 117.

## Cycle 51 — 16 December 2026 — the released programs in their real windows (INFRA-02)

EVIDENCE: the programs of a release, in real windows of Windows, with Windows' own file dialogs;
driven by a program on a desktop nobody sees, in a made-up computer. No person has done it, and
the game was not run.

- **`tools/window-check.ps1`** installs a release by the window of the setup, picks the mod folder,
  makes a place from a template, adds a thing, takes it back, builds a room, saves, and checks the
  file. It writes a package, sees it refused where the place itself is, puts it in as a player,
  switches it off and on, updates it, goes back to the version before, takes it out and puts it
  back. A vehicle for sale is saved and opened again. Closing with changes asks; "Cancel" and "Discard" do what
  they say. The setup then removes the programs and leaves what was made. It goes as on a computer where no game was ever read.
- **The Studio and the setup can be read by a screen reader.** They could not be before. Switches,
  rows of lists and the choices of "Build a room" say their names.
- **F12 saves a picture of the Studio's window** for a report. It is read from what the Studio drew,
  never from the screen.
- A release could not be packed with the new release notes: the list of files it may hold did not
  know them. Found by making the release.

Editor 282 unit tests, 4 of the setup program, 1 of the interface; view3d 114.

## Cycle 50 — 16 December 2026 — rooms that meet, lamps, release 0.2.0 (INT-02, PHOTO-01)

EVIDENCE: VERIFIED IN EDITOR, off screen; the lamps also by a picture of the GPU whose colours
are measured. Not seen in the game.

- **A room can leave out a wall** where another one has its own; its floor reaches under the
  shared wall. A test walks from one room into the other and looks for holes and for walls.
- **The room is dragged on the plan**, as its doorways are.
- **Lamps of the property shine** in the photo studio, so a room at night is lit from within.
  No shadows: the light goes through walls.
- The Runtime is 0.3.0 and the Studio 0.2.0. An older Runtime would leave doors closed for good,
  so packages of this Studio ask for the new one.

Editor 281 unit tests, 4 of the setup program, 1 of the interface; view3d 114.

## Cycle 49 — 16 December 2026 — doors of one's own, and the plan (INT-02)

EVIDENCE: the turning UNIT TESTED with stand-ins for the game's commands; from the editor through
a package into the mod INTEGRATION TESTED; the window VERIFIED IN EDITOR, off screen, with
made-up pieces. Not seen in the game.

- **Any object can be a door** with a hinge: the mod turns it open when the player comes near,
  away from them if wanted, and closes it behind them. The hinge stays where it is in every
  step. Switched off, the door stands open, so that nobody is shut in.
- A door is stopped before its object is taken away; nothing moves an object that is gone.
- **"Build a room" hangs doors** in its doorways, a pair where two fit, and says what stays open.
- **Doorways are dragged on the plan** from wall to wall. Entrances and doors are drawn there too.
- The plan's grid was drawn in plain white since it was made; it is faint now, as it was meant.
- This is no step towards opening the game's own doors (DOOR-02).
- Looked for a lawful copy of the game again: there is none on the computer ([SECURITY.md](../SECURITY.md)).

C++ unit tests pass; editor 279 unit tests, 4 of the setup program, 1 of the interface.

## Cycle 48 — 16 December 2026 — colours for white surfaces (MAT-04)

EVIDENCE: VERIFIED IN EDITOR, off screen, on a synthetic house. Not tried on the real world.

- **"Colour a surface..."** in the "View" menu: a click chooses a surface of the world or of a
  prop, and it gets a colour of one's own, for that part or for everything with its texture.
- A surface is known by its shape and texture, not by a number that changes at every load, so
  the colour is there the next time.
- This does not close MAT-04: the game's own palettes are still not known.

Editor 269 unit tests, 4 of the setup program, 1 of the interface.

## Cycle 47 — 16 December 2026 — packages with versions, needs and changes, made in the Studio (PKG-01)

EVIDENCE: VERIFIED IN EDITOR, off screen, on a synthetic project. No person has used it yet.

- **The Studio could not make an update.** "Export" always wrote version 1.0.0 with one
  property, and the mod takes only a higher version. The new window takes several properties
  and offers the next version; one that went out already is refused.
- **What a package needs and refuses** is chosen from the packages that are known. The mod and
  the Packages screen understood it before; nothing in the Studio could say it.
- **Only the changes** can be written, and are put in through "Packages".
- It says when a property would go from the game with the update, and when two packages of the
  project hold the same one.
- The check makes a package, puts it into a mod's folder, makes the next version as a change
  and updates it.

Editor 267 unit tests, 4 of the setup program, 1 of the interface.

## Cycle 46 — 16 December 2026 — the photo studio (PHOTO-01)

EVIDENCE: VERIFIED IN EDITOR, off screen, on a synthetic house. No person has used it yet.

- **"Studio..."** beside the property's picture: any size from 64 to 4096 a side, lens, sun,
  shade, sky or one colour, five ready lights. The 3D view shows what the picture will be.
- **A series from all round** is taken beside the window, with progress and a stop. The first
  try went around the place from inside a room, and so through its walls; under a ceiling the
  camera now turns on the spot.
- The light is a part of the renderer's style; without the studio it is what it always was.
- The shortcut test failed on GitHub and not here: it read the shortcut through a part of
  Windows that knows only the letters of the computer's own code page. The shortcut itself was
  right. The test reads it as Explorer does, with letters of no code page here.

Open: pictures by the game's own renderer. The editor's light has no shadows and no lamps.

Editor 262 unit tests, 4 of the setup program, 1 of the interface; view3d 114.

## Cycle 45 — 16 December 2026 — a release with a setup, and the package manager (PROD-01..03, PKG-04, INFRA-02)

EVIDENCE: INTEGRATION TESTED on made-up computers; the Packages screen VERIFIED IN EDITOR, off
screen. Nobody has installed it for real yet, and nothing was published.

- **`MapMasterSetup.exe`** installs, updates, repairs and removes, with a window or from a
  command line. It needs no administrator's rights. A cut-short setup is taken back at the next
  start. What a player changed is kept beside the new file, and purchases are never touched.
  Beside a game build the release does not know, only the Studio is installed.
- **`tools\release.ps1`** makes one zip from a commit, the same every time. The archive reader
  is not in it, and neither is the mod's developer console.
- **"Packages" in the Studio**: what the mod will do with each package and why; install, switch
  off and on, update, roll back, remove, put back.
- The package manager and cycle 43's mod were made side by side and disagreed: the mod already
  took the higher of two versions and fell back on the last copy that worked. They agree now,
  with the mod's updates off and on, and a test asks the mod's own code.

Editor 259 unit tests, 4 of the setup program, 1 of the interface; C++ 5,772 checks.

## Cycle 44 — 16 December 2026 — entrances and rooms of one's own size (INT-02, INT-03)

EVIDENCE: VERIFIED IN EDITOR, off screen, on a synthetic house. No person has used it yet,
and nothing was tried in the game.

- **An entrance is made by two clicks** in the 3D view: where one goes in, then the floor
  where the player arrives. Circles, arrows and labels show it; a form beside the doors
  changes every part. What the mod would refuse is refused at the click.
- **"Build a room"**: a rectangle, a corridor or an L with doorways, floor and ceiling, or
  stairs, of any size, from models of the library. It is drawn before it is built, and says
  where pieces overlap, stick out, do not fit or are not solid. The library itself brings no
  wall or floor pieces.
- A model that was not tried is warned about once, not once for each object.
- A list under the fold now scrolls into view when it is opened.

Editor 219 tests, view3d 114; `--ui-check` passed whole.

## Cycle 43 — 16 December 2026 — the mod: transitions, changing packages, objects by distance (INT-03, PKG-03, RUN-01)

EVIDENCE: UNIT TESTED and INTEGRATION TESTED without the game. Nothing was tried in it.

- **An entrance can move the player inside and back** (`interiors/transitions.json` in a
  package). It asks who may enter, waits for the objects at the other end, and puts the
  player back outside after a fall or when the package goes. It is a move and is called that.
- **Packages are picked up while the game runs.** The higher version replaces the lower one;
  when a file goes bad, the last copy that worked is used. Purchases are not touched.
- **A refused package says why**, and which other package is the reason.
- **Objects near the player only**: ready, and shipped off. Making all of them at the start
  is what was seen to work, so it stays until the new way was seen too.
- **A session in the game is prepared, not run** ([IN_GAME_TEST_PLAN.md](IN_GAME_TEST_PLAN.md),
  `tools/session-prepare.ps1`). Its first condition is a lawfully obtained copy of the game.
  The script never starts the game and refuses unless the player's own save is proven safe.

**Assumed about the running game:** objects can be deleted and made again many times; turning
the player works; a floor made of objects carries the player; `LARP_DATA_DIR` does what its
documentation says.

C++ 5,772 checks (2,600 before), editor 209 tests, session script 56 checks on made-up folders.

## Cycle 42 — 16 December 2026 — several objects at once, and where the game copy comes from (EDIT-01, ARCH-03)

EVIDENCE: VERIFIED IN EDITOR, off screen, on a synthetic house. No person has used it yet.

- **Several props are one selection**: Ctrl+click, Ctrl+A, or a frame drawn in the plan.
  They are moved, turned as one piece, lined up, spread evenly, put down, duplicated and
  deleted together. "Repeat" makes rows and curves of copies.
- **Handles in the 3D view**: three arrows, a square for the ground, a ring. Steps of 10 cm
  and 15°; with Shift 1 cm and 1°. One drag is one undo step.
- **The clipboard** carries props with their arrangement, also to another property.
- **"Contents"** lists what is in the property, to find, hide and fix it. Hiding and fixing
  are for the editor only and are not saved.
- **Unsaved work is kept aside** every 20 s and offered at the next start. The property's
  files do not change until one saves.

**Work on the game's archives has stopped.** The release note in the game folder says that a
group published this build and its executable without the publisher's consent. Until now the
project called it the owner's own copy; nobody had checked. No further keys are read from it,
entries with a cipher of their own stay closed, and the reader is not extended or shipped.
ARCH-03 is therefore open and not pursued. Whether it would have worked was not tried.
[SECURITY.md](../SECURITY.md) has the rule. The white surfaces of MAT-04 stay white for the same reason.

Editor 204 tests with the GPU ones, view3d 114 (2 asset-dependent ones ignored).

## Cycle 41 — 16 December 2026 — a property photographed in the editor (PHOTO-01)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer, at two real places. Not seen
in the game's phone.

- **"Take" beside "Picture"** photographs what the 3D view shows: the square in its middle,
  512 x 512, smoothed, without labels, outlines or X-ray. It takes 0.3 to 0.6 s with the
  world loaded, and "Undo" takes it back.
- **It stays here.** Such a picture shows the game's own models, so the property remembers
  that it was taken and an export leaves it out, with a note. A picture chosen from a file
  travels as before.
- `--ui-check` compares the picture with the middle of the view, part by part.

**Open:** light and time of day, pictures by the running game.

Editor 195 tests with the GPU ones, view3d 109 (2 asset-dependent ones ignored), reader 50.

## Cycle 40 — 16 December 2026 — rooms joined, and what is behind the doors (INT-02, DOOR-01)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer, at three real places.
Nothing was tried in the running game.

- **Rooms are joined doorway to doorway** with "Join to…": the room is moved and turned, its
  floor is level with the other's, and one sees from one into the other. The properties say
  what a room is joined to, count rooms as being in each other's way, and warn when no
  doorway is left to come in by.
- **A room can be put behind a door of a building** in the same way. The editor then says
  three things: whether anything of the building is in the room, how much of it sticks out
  of the building, and whether the wall has an opening behind the door at all.
- **None of 37 door-like objects at three places is ready for a room of one's own.** 27
  have an opening, but a room of 15 m² there has something of the world in it or stands in
  the open. The other 10 are on a closed wall. A new interior behind an existing door therefore needs
  more than opening the door: the wall, or what is behind it, would have to go too. Nothing
  is known about doing that in the running game.

**Corrected:** 44 rooms have a way in, not 47 as cycle 39 said. What leads from one half of a
model to the other had been counted.

**Defects found by looking at the pictures:** among the "doors" are an electricity panel and
a metal flower. The first count, 3 of 12 doors with space behind them, rested on these two and one more on
a closed wall.

**Open:** door leaves in the doorways of rooms, telling doors from other things of their
size, everything in the running game.

## Cycle 39 — 16 December 2026 — rooms to build interiors from (INT-02)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer, at three real places. The
mod's part is UNIT TESTED. Nothing was tried in the running game.

- **Single walls and floors are hardly there.** Among the game's solid models, upright
  pieces are nearly all door leaves and door frames. But 59 models are a whole room in one
  piece, solid and with something to see from inside; 47 (corrected in cycle 40: 44) have a way in, mostly a doorway of
  1.2 by 2.3 m. The reader finds them by looking around inside every model with level rays.
- **They are in the library**, in pictures cut open from above. A room goes down with its
  floor just over the ground, and its properties say whether the world reaches into it and
  whether one can walk in. "Find a clear spot" moves and turns it to the nearest place
  where both are right; "Look inside" goes in; things put there stand on its floor.
- What counts is what one bumps into and what one sees: bushes stop nobody, but a room
  with one in it is not clear.
- The mod takes the number of a model (`0x` and 16 digits) where a name was needed: the
  game's files hold no names for these.
- All 59 are closed around their middle, and their doorways are where the list says.

**Defects found by looking at the pictures:** the toolbar over the 3D view was too wide
and had pushed the view under the right panel, hiding the Map button and the compass. A
stair landing had passed for a room. Ground showed through a room's floor although nothing
was above it: kerbs and markings are drawn a little nearer than they are, so a floor now
keeps 3 cm of air. Counting corners missed large triangles that cross a room; they are cut
to the room now.

**Open:** joining rooms, doors in their doorways, everything in the running game.

Editor 192 tests with the GPU ones, view3d 109 (2 asset-dependent ones ignored), reader 50,
C++ 2,600 checks.

## Cycle 38 — 15 December 2026 — objects are solid; things stand on things (INT-02)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer, at three real places.

- **The collision of objects is read.** Furniture, doors, trees and lamps bring their own
  with the model, as meshes or plain shapes ([world-format.md](world-format.md), "Of
  objects"). 5,424 models checked: each fits the box it states.
- It is shown with the map's, or left out ("also of objects" in the View menu).
- **Things stand on the property's own props**, as they are turned. "Put down" and the End
  key let a prop down on what is under it. All 18 models of the library are solid; one
  stands at 0.90 m on the workbench and at 0.40 m on the sofa.
- A prop chosen in the view now brings its properties into view.

**Corrected:** mixed with the map's, the collision of objects seemed to make the agreement
with the measured heights worse (98 to 89 %). The scan had asked the game for the height of
the ground, which leaves objects out. The two are now compared apart, objects with
what one sees: 91 % of 3,840 spots at the market, 6 % when moved aside by 2 m.

**Open:** walls, floors and ceilings to build rooms with; everything in the running game.

Editor 190 tests with the GPU ones, view3d 109 (2 asset-dependent ones ignored), reader 48.

## Cycle 37 — 15 December 2026 — the ground with all its textures; paint on vehicles (MAT-02, MAT-04, VEH-02)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer, at three real places.

- **The ground is right.** Grass, soil, sand, paving and much of the roads are made of
  four textures each, mixed corner by corner. Until now only the first was drawn, once over
  a whole piece of land: a brown blur. The shares, the textures and how often they repeat
  are all in the model ([world-format.md](world-format.md), "Ground"). Some 46,500 models
  use this. Where one of the four textures cannot be had, the others take its share.
- The renderer mixes them on the GPU; a test with four plain colours checks every share.
  Median frame in the whole editor at the market 5.8 ms, as before; in a park 2.9 ms.
- **Which part of a vehicle is which** is written in every corner of its model, with the
  same numbers in all 328: bonnet, doors, wings, tyres, seats. With that the editor paints
  the body and leaves tyres, trim and cabin alone. The colour is chosen in the vehicle's
  form, is saved in its file and is on its picture.
- A third way of storing textures (64 KiB tiles, 4 bytes a pixel) is read, and the
  databases in `pack/` are opened: 4,650 textures more, none of which the main map lacked.
- What has a picture that cannot be had is grey now, not white.

**Defects found:** the reader stopped with an error in a region that has a model of
nothing but decals without a picture (near -3900, 700). The number of a vehicle's part
was first taken for a row of a palette; a picture in test colours showed otherwise.

**Looked at again:** the palettes of tinted walls (MAT-04). 94,899 different names for
94,903 uses, so nearly every model has its own; but the reference is like any other, and
no pixels are stored with the model. Still blocked.

**Open:** the relief of the ground (its normal maps are known now), the tint of the grass,
grass itself. How the game uses `TintTexture` and the colour in slot 24 is not proven, so
neither is drawn.

Editor 188 tests with the GPU ones, view3d 109 (2 asset-dependent ones ignored), reader 46.

## Cycle 36 — 15 December 2026 — all vehicles of the game in the editor (VEH-01)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer.

- **328 vehicles**, found through the game's own tables, with no list of names: type 11
  in a form of sections not read before ([world-format.md](world-format.md)).
- **Each one whole.** The detailed model has no wheels; it gets those of the coarse one,
  placed by its bones. All 328 were built (33 s, 42 million triangles) and looked at.
- **The Vehicles tab** shows the vehicle of the file in 3D and all of them in pictures to
  choose from: 3.3 s the first time, then from the cache. A name somebody types is hashed
  and finds its vehicle, or is called wrong.
- **"Take picture"** gives the file a 512 x 512 picture from the side one looks from.
  A picture now fills its frame exactly (`Camera::fit_points`).
- `--ui-check` goes through it with two made-up vehicles; `--ui-world` with the game's
  own, one of each kind in full detail, its size against the box in the game's table.
- `VodkaEdit --contact-sheet` puts pictures of many models into one, for looking over.

Open: paint (with MAT-04), detailed wheels, names, tuning parts (VEH-02).

Editor 183 tests with the GPU ones, view3d 108 (2 asset-dependent ones ignored), reader 45.

## Cycle 35 — 15 December 2026 — the props of a place as the game's own models (INT-02)

EVIDENCE: VERIFIED IN EDITOR, off screen, at the market (-2850, 750) and on the made-up house.

- **Props are drawn as what they are.** The library's 18 models are all in `levels.rpf`;
  the reader gets them by name (`models`) in 1.8 s, once, and the editor keeps them in
  its cache. Until a model is there, and without the game, the box stays.
- **The boxes were wrong in more than their size.** Every model stands on its origin, but
  many are not in the middle of it: the sofa reaches 0.81 m back and 0.16 m forward. The
  outline, the click, the drag, the plan and "go to" now use the measured shape. What a
  place's file says did not change.
- The library and the panel of a prop give the measured size.

Editor 181 tests with the GPU ones, view3d 107 (2 asset-dependent ones ignored), reader 42.

**Next**: rooms built in the editor; vehicles by the same way of reading.

## Cycle 34 — 15 December 2026 — the game's collision; dense places in half the time (INSP-03, WORLD-03)

EVIDENCE: VERIFIED IN EDITOR, off screen, production renderer (RTX 5060 Ti). The build
before and the build after, one after the other, at the same place:

| Market (-2850, 750) | Before | After |
|---|---|---|
| a frame, median of 72 | 10.3 ms | 4.9 ms |
| the longest frame while the world arrives | 698 ms | 17 ms |

- **Meshes share buffers.** Each mesh had a vertex array of its own, and switching it was
  most of a frame: the same loop without it took 1.1 of 16 ms. Now up to a million
  vertices lie in one page, and meshes are drawn page by page.
- **New meshes come over several frames**, 8 ms of each, the nearest first. The whole
  market is there after about a second, and the window does not stand still.
- What would not fill a pixel is not drawn. Pictures of before and after differ in at
  most 0.4 % of their pixels, the path in the toolbar included.

**Collision** (type 6), open until now, is read: all 88,719 files, 504 million
primitives, none refused.

- **It agrees with the running game better than anything before.** The heights of what
  stops people are within 0.25 m of those the mod measured at 97.6, 99.3 and 99.3 % of
  the points of three places. At a fourth it is 77.6 %, and every one of the other points
  is on a lake: the scan has its surface, collision its bed.
- **"View" shows it**, over the world or alone, for people, vehicles or bullets.
- **Things stand on it.** What is added, dropped or clicked into place goes on the floor,
  shelf or roof under the mouse, and not through it onto the height scan.
- **The reader unpacks about twice as fast** (a new decoder, the same bytes out) and keeps the archive
  open: 2.8 GB in 2.2 s instead of 8.2. The index of the world takes 32 s; with
  the collision in it and the old way of reading it was 95 to 143 s.

Editor 177 tests with the GPU ones, view3d 106 (2 asset-dependent ones ignored), reader
42. The cached regions are made anew (version 5). **Not measured**: frame times with
collision shown; another program had the GPU at 97 %.

**Next**: what interiors switch on; the region following the camera; the collision of
objects; editing rooms.

## Cycle 33 — 15 December 2026 — real interiors and real doors; batches turned the right way (WORLD-01, WORLD-02, INSP-02, DOOR-01)

EVIDENCE: VERIFIED IN EDITOR, off screen — the whole editor with the production renderer
(RTX 5060 Ti) on the installed game. No window was opened and the game was not started.
Nobody has used it in an open window yet, and no door was opened in the game. Editor 174
tests with the GPU ones, view3d 104 (2 asset-dependent ones ignored), reader 35.

- **The game's interiors are in the world.** 2,590 places with 1,706 different interiors,
  their furniture, rooms and openings, read by the game's own schemas and put at their
  true places. Seen: a storeroom of 9.7 x 7.0 x 3.6 m at the market with 311 objects and
  readable labels; the game's opening lies exactly on its roller door.
- **"Doors and rooms"** lists the interiors and the doors around the place, measured.
  17, 7, 16 and 2 doors at the four reference places. A glass door of a garage measures
  1.00 x 2.20 m; the model's own box is 1.02 x 2.20 m.
- **The door survey on real buildings** found what synthetic houses could not: a leaf has
  several parts (frame, glass) that must be measured as one; a part of a building's model
  with a material of its own is *not* a door of its own; a gate has holes between its
  bars; a door to a raised floor is not a window. Each has a test now.

**Wrong before, and corrected.** Everything placed by batches (23.3 million places) was
turned the wrong way round: right for trees and posts, wrong for fences, barriers and
doors. Comparing heights did not show it; two things at one place with mirrored turns
did. 1 million distance copies were drawn together with what they stand for. Agreement
with the heights measured in the game rose at all four places: 92 → 94 %, 85 → 86 %,
87 → 88 %, 71 → 73 %. Regions in the cache are made anew (version 4).

**Not measured again**: the time of a frame. Another program was using the GPU during
this run, so its figures (2.7 to 28 ms) say nothing against those of cycle 32. See
cycle 34.

**Next**: frame time in dense regions; collision (type 6); what interiors switch on;
finding a way to open a door in the running game (needs a session with the game).

## Cycle 32 — 15 December 2026 — the game's world in the editor, with its textures (WORLD-01, WORLD-02, MAT-02, MAT-03, MAT-04, REND-02)

EVIDENCE: VERIFIED IN EDITOR, off screen — the whole editor with the production renderer
(RTX 5060 Ti), on the installed game. No window was opened and the game was not started.
Nobody has used it in an open window yet. Editor 171 tests with the GPU ones, view3d 97
(2 asset-dependent ones ignored), reader 32.

- **A real place loads by itself.** Opening a place in the 3D view loads the game's
  buildings, roads, terrain and objects around it, in the background, and the line above
  the view says so. About 35 s once for an index of the world, then 3 to 9 s for a new
  region, under 3 s for one in the cache. `Map` has "Load the world at the camera".
- **The whole placement data**: 113,506 maps, 1.67 million entities, 23.3 million batched
  places, read by the game's own schemas instead of searching for patterns.
- **The textures of the world**: 352,461 in paged databases next to the archives.
  City region: 97 % of 58.7 M triangles have their texture; market: 95 % of 12.1 M.
- **Checked against the running game**: the heights of the loaded geometry and those the
  mod once measured in the game differ by a median of 0.00 m at four places; 71 to 92 %
  of the points are within 0.25 m, and 23 to 54 % when the world is moved 10 m aside.
- **Renderer**: compressed textures with mip levels, one copy of a mesh for all its
  places, and surfaces that are cut out, laid on, or see-through. The height scan has a
  round hole where the real geometry stands. 1.8 to 13.8 ms a frame.
- **`VodkaEdit --ui-world <x> <y> <z>`** repeats the check at any place.
  `--build-region` now takes a position and a radius.

**Wrong before, and corrected.** The counts of placements of cycles 20 to 26, the "direct
drawable at +0x78", the way through type-74 archetypes, and textures in type 4 or 67:
[world-format.md](world-format.md) was rewritten. `--build-region` took its arguments one
place too far, so its first one was never used.

**Defects found by looking at the pictures**: levels of small textures read from the wrong
place (black patches); textures with a single level read 2 KiB too far (black furniture);
stand-ins for the distance drawn over what they stand for (white boxes); cards of plants
(white slabs in flower beds); leaves that vanished at a distance.

**Blocker: tint palettes (MAT-04).** Surfaces stored in white and coloured by a palette
stay white. No palette's content was found in any readable file; details and what was
tried are in the registry and in world-format.md. Work that does not depend on it:
collision, doors and interiors on real buildings.

**Next**: the door survey on a real building; collision (type 6); frame time in dense
regions; the maps and textures in `pack/`.

## Cycle 31 — 15 December 2026 — doors measured in the 3D view; view modes; the interface clicked off screen (DOOR-01, INSP-01, INSP-02)

EVIDENCE: INTEGRATION TESTED on SYNTHETIC houses, through the real interface and the
production renderer, off screen (RTX 5060 Ti). view3d 95 passed (2 asset-dependent
ones ignored), editor 163 passed with the GPU tests. Nothing here was seen in the
game, and no door of an authentic building was measured.

- **"Inspect door"** (`view3d::doorway`, `editor::doors`): click a door or a wall. The
  editor says what it is, how big, which way it faces and what is behind it, and
  "Add to this property" stores it with its measurements. Missing geometry is
  reported as missing, never as an empty room. Every plan for the door (unlock,
  change, build, replace) is "plan only": the capability table knows no proven way
  to open a door of the game.
- **"View" menu**: X-ray, wires, hidden walls/floors/ceilings, walkable ground, one
  storey. Done in the production shaders.
- **`VodkaEdit --ui-check [folder]`**: the real editor without a window. It clicks
  the buttons a person would click on a made-up house, checks the outcome and the
  picture, and can save the pictures. Settings, map and mod folder are temporary.
- **Defects fixed**: the loaded world region was drawn centred on the property
  instead of at its place in the world; the crop around a probe dropped walls whose
  corners lie outside it; occupancy grids could grow without limit; geometry
  inspection also ran on the height scan, whose blocks look like closed rooms;
  textures had no mipmaps and nothing outside the view was skipped; the bars above
  the 3D view had no background.
- The window is now called MapMaster Studio. The program, its settings folder and
  its commands keep the name VodkaEdit for now.

**Packages.** The editor installed packages as `.mmgta`, and the mod looked only for
`.vodka`, so a package installed by the editor of cycles 30k and 30l never reached the
game. The mod now reads both names, and refuses a delta with the reason instead of
taking it as a whole package. `vmod_unit`: 2,590 checks, 0 failed;
`tools\test-property.ps1` passes with a `.mmgta`. One check in `package_tests.cpp` had
been out of date since cycle 4: CI did not build the C++ side. It does now.

**README.** Starts with the numbers, the progress over time (read out of the git
history of the registry), the modules, blockers and open tasks. The text about the
mod moved to [RUNTIME.md](RUNTIME.md).

**The 192-placement region, looked at again.** Cycle 30f says that building shells are
"present", judging by vertex counts. Rendered at its place, it shows small scattered
objects and no recognisable building. It is good for regression tests of the
renderer, and no evidence of a reconstructed building. The automatically loaded
cache can also be older than the reader: its stamp covers the game's build only.

## Cycle 30l — 15 December 2026 — PKG-01 delta pipeline: merge, transactional install, rollback

EVIDENCE: INTEGRATION TESTED — the `.mmgta` delta pipeline is complete and wired into
the CLI. **151 editor tests pass** (+3 delta-engine tests, 7 package tests total touch
merge/install/rollback). Release builds clean. No game data.

- `editor/src/package/v2.rs`:
  - **`apply_delta(base, delta)`** merges a delta onto the base it patches (same id,
    exact from-version). Delta properties override the base's by id, new ones are
    added, a `removes` list is dropped, pictures and per-property door plans are
    merged, and the result is a **full** package carrying no `base`. Missing data is
    never invented: removing a property the base lacks, or a base/version mismatch, is
    an error, not a silent no-op.
  - **`install_delta`** resolves the installed base by id, checks it is enabled,
    readable and at the exact version the delta patches (base dependency resolution +
    version compatibility + conflict detection), merges, and re-checks the result the
    way the mod would. It is **transactional**: it snapshots the base, then replaces it
    with an atomic rename; a failed replace leaves the base untouched and drops the
    snapshot. **`rollback_delta`** restores the pre-patch bytes; `remove` cleans the
    snapshot; `has_rollback` reports one is waiting.
  - The patch model: a delta names its own package as base at an older version
    (enforced in `from_json` and `export`); the earlier add-on guard was replaced.
- Wired into the editor binary (not left disconnected): `VodkaEdit --package
  install-delta <folder> <file>`, `--package rollback <folder> <id>`, and `--package
  list` now shows `[rollback available]`.
- Registry: PKG-01 → implemented / integration_tested. Remaining for in-game use: the
  mod-side C++ reader accepting `.mmgta` and merged packages, then VERIFIED IN GAME.
  Dashboard: impl 66.5% / verified 42.2%.

## Cycle 30k — 15 December 2026 — `.mmgta` package format, the MapMaster superset of `.vodka` (PKG-01)

EVIDENCE: UNIT TESTED — `.mmgta` is now the MapMaster package extension, a superset
of the schema-2 `.vodka` container. **148 editor tests pass** (+4 new). No game data;
pure product infrastructure, no RE dependency.

- `editor/src/package/v2.rs`:
  - **Dual extension**: `is_package_path` accepts `.mmgta` and the legacy `.vodka`
    (case-insensitive). `export()` writes to either; `install()` now stores packages
    as `.mmgta`; the installed-folder scan reads both. `import()` already keys off the
    ZIP magic, so a `.mmgta` imports unchanged.
  - **Manifest superset** (schema stays 2): a `format` marker (`"mmgta"`) and an
    optional `base {id, version}` that makes a package a **delta** on top of a named
    base. `from_json` tolerates a legacy manifest with neither key — a `.vodka` reader
    ignores the extra keys, so the format stays a true superset.
  - **Deltas are never mistaken for full packages**: `inspect`/`install` recognise a
    delta (`Manifest::is_delta`) and refuse it with a clear reason, because this
    version cannot resolve and merge its base — silently taking it as full would drop
    everything the base holds. Same principle as the inspector's "missing ≠ empty".
    `export(meta.base)` writes a delta; a delta naming itself as base is rejected.
- 4 new tests: both extensions export + carry the `mmgta` marker; a legacy manifest
  without `format`/`base` still opens; a delta round-trips and is refused (not applied
  as full) on inspect and install; export writes a delta from `meta.base`.
- Registry: PKG-01 → partial/unit_tested. Remaining: delta **apply** (base resolve +
  3-layer base/delta/override merge at install) and the mod-side C++ reader accepting
  `.mmgta` names. Dashboard: impl 65.3% / verified 41.4%.

## Cycle 30j — 15 December 2026 — geometry inspection INTEGRATED into MapMaster Studio (INSP-02 / INSP-03 / INT-02)

EVIDENCE: INTEGRATION TESTED — the `view3d::inspect` analysis is now wired into the
editor, not a disconnected library. **view3d 77 pass** (2 ignored), **editor 144 pass**
(+3 new cross-module tests). Release binary builds clean. No game data; the
192-instance scene path and renderer are untouched.

- Per the "/goal" INTEGRATE-COMPLETED-COMPONENTS directive. The inspection module is
  reachable from actual editor controls, with a meaningful classified readout:
  - `view3d::analyze_instances` gained a **region radius**: it merges only triangles
    within a Chebyshev neighbourhood of the probe (`merge_instances_near`), so
    occupancy grids and the merged mesh stay bounded over a km-scale streamed world.
  - `scene3d::GeomInspect` (+ `space_label`, `probe_marker`): editor-side state,
    the five-state colour map, and the probe glyph.
  - `app.rs geom_inspect_ui`: a "Geometry inspection" panel — probe XYZ, clearance /
    walk-slope / region sliders, a **"Known interior"** flag, a **"Show probe"**
    toggle, an **Analyze** button, and a colour-coded readout: *confirmed interior /
    empty enclosed / obstructed / **missing geometry (no data — not empty)** /
    unknown*, plus triangles, walkable floor m², occupancy %, enclosed volume m³ and
    headroom. Analysis runs on demand over the **live merged map/world meshes**; a
    probe marker is drawn once a result exists.
- **Missing data is never auto-interpreted as an empty interior**: outside the
  geometry's bounds → MissingGeometry; inside-bounds-but-not-enclosed → Unknown;
  only a genuinely enclosed, unobstructed space → EmptyEnclosed; the "Known interior"
  flag (external metadata, not geometry) is what promotes it to ConfirmedInterior.
- Registry: INSP-02 / INSP-03 / INT-02 → verify **integration_tested** (cross-module
  editor→view3d analyze path, 3 editor tests). impl stays **partial**: interior
  *discovery* from the real world is still blocked on type-6 decode (WORLD-03); a
  visual collision **overlay** in the viewport and the interior **construction** UI
  are not yet built; interactive VERIFIED IN EDITOR is window-gated. Dashboard
  regenerated: impl 64.1% / verified 40.9%.

## Cycle 30i — 15 December 2026 — geometry-inspection primitives for the editor (INSP-02 / INSP-03)

EVIDENCE: UNIT TESTED — new `view3d::inspect` module, **9 tests pass** on clearly
synthetic fixtures; full view3d suite 69 pass (2 ignored), editor 141 pass. No game
data, no change to the 192-instance scene path or the renderer.

- Parallel-workstream functionality per the directive (don't spend every iteration
  on geometry/texture RE). A format-agnostic inspection module the editor runs over
  any `MeshData`, written to serve the tooling the world's **collision** geometry
  (type-6 phBound) enables once decoded — but exercised now on synthetic meshes:
  - `cross_section_z` — horizontal slice → XY segments (building cross-sections).
  - `walkable_surface` — up-facing triangles within a slope limit → floor area.
  - `vertical_hits` / `headroom_above` — doorway clearance & headroom.
  - `box_overlaps_geometry` — exact tri/AABB (Möller) object-placement validation.
  - `occupancy` — coarse 3-D voxel occupancy grid (spatial occupancy analysis).
  - `point_in_mesh` — off-axis ray-parity enclosure test (is a point interior?).
  - `enclosed_volume` — divergence-theorem volume of a closed mesh (room volume).
- Explicitly **does not** treat collision geometry as the visible production map;
  these measure occupancy/clearance/walkability of whatever mesh they are handed.
- Registry: INSP-02 → partial/unit_tested (space-classification primitives done;
  interior *discovery* still blocked on WORLD-03), INSP-03 → partial/unit_tested
  (analysis layer ready, awaiting type-6 decode), INT-02 → partial/unit_tested
  (interior-construction validation primitives: enclosure, volume, placement,
  clearance). Dashboard regenerated. 11 inspect tests, 71 view3d, 141 editor.

## Cycle 30h — 15 December 2026 — type-6 base-geometry (roads/terrain) is a quantized-BVH format, not an embedded drawable (WORLD-03)

EVIDENCE: VERIFIED IN READER on `levels.rpf` (`res-hex`, `tile-drawable`,
`bvh-inner` at 4 GiB descent). Structural, recorded in `docs/world-format.md`.

- The census surfaced **7,512 type-6 `BvhDrawableStore` tiles (861 MB)** — the
  world's base roads / terrain / building-footprint layer. Decoded the header:
  world AABB/transform at +0x20..+0x58, scale lane at +0x60, pointer table at
  +0x70..+0x88, quantized BVH nodes from ≈+0xb0.
- **`extract_drawable` finds 0 geometry in 400 tiles** at the root, at every
  8-byte offset, and through every stored pointer (`bvh-inner` exhaustive). So the
  triangles live in the **BVH's quantized leaf format**, not an embedded
  `rmcDrawable`; rendering them needs a dedicated dequantising decoder (scale
  @+0x14, origin @+0x20). Logged as the next geometry RE target.
- Net: the two sources that would make a scene read as a real region — base
  geometry (type-6, quantized BVH) and world albedo (type-104 VT page table) — are
  **both** deep RE problems. The decodable entity layer (type-2 via archetypes)
  stays authentic but prop-heavy. Promise remains correctly unemitted.

## Cycle 30g — 15 December 2026 — world texture-storage landscape mapped; main-world albedo is NOT a classic dictionary (MAT-02)

EVIDENCE: VERIFIED IN READER on the owner's local archives (`dict-probe`,
`tex-scan`, `type-census`, `res-hex` at 4 GiB descent). Reader-only (git-ignored);
structural findings recorded in `docs/world-format.md`. Honest narrowing of MAT-02.

- **Ruled out the easy answers.** The main-world albedo store is not type-4/67/78
  dictionaries: type-4 `parse_dictionary` is a **false positive** (dims like
  38579×49184, dxgi 0); type-67 (11–170 in `levels.rpf`) and type-78 (absent) are
  negligible. Raising the descent limit 64→512→4096 MiB does **not** change the
  reachable type-5 count (plateaus at 1,009), so reachability is not the blocker.
- **Parser re-validated on a control.** `data.rpf` type-5 yields **880 textures =
  880 distinct hashes**, real BC1/BC3/BC7 (UI/frontend) — the reader's dictionary
  layout is correct. `levels.rpf` type-5 collapsing to **9 distinct** hashes is a
  property of those resources (dxgi-56 data/height textures), not a bug.
- **`levels.rpf` type census** (first 60,000 resources): type-2 15,014, type-3
  **15,843** (≈ 1:1 with drawables), type-6 BvhDrawable **7,512** (861 MB; the
  roads/terrain/base layer), type-73 17,602, type-104 **1,476**. type-3 is a
  per-drawable **shader/param** resource (pointer table + small phys block, not a
  dict; `tex-scan` mostly false positives). **type-104 is a virtual-texture page
  table** (0x10-stride records of 128×128 pages, phys 0, 0 texture headers).
- **Conclusion.** GTA VI's main-world material system diverges from the classic
  RAGE type-5 txd model; the strongest lead is **type-104 as a VT page table**
  backed by a pixel store, plus story000's type-67/78. This is a multi-step RE
  problem, not a filter-widening fix. Geometry stays untextured; the promise's
  "textured" criterion remains genuinely unmet. Per directive, geometry
  verification proceeds without waiting on textures.

## Cycle 30f — 15 December 2026 — building-mass selection refuted (virtual_size ≠ geometry); world diffuse confirmed absent from the reachable type-5 path (WORLD-02 / MAT-02)

EVIDENCE: VERIFIED IN READER on the owner's local `levels.rpf`. Reader-only
change (git-ignored); no tracked crate affected. Honest negative + a located
texture blocker.

- **Refuted: resource `virtual_size` as a building-mass proxy.** Cycle 30e picked
  the densest 3×3 cell by raw placement count. A follow-up experiment ranked cells
  by Σ `virtual_size` of each placement's resolved drawable (TOC-cheap, no
  decompress) and picked the largest type-2 drawable per archetype def by the same
  measure, on the theory that a building shell's resource is larger than a prop's.
  **It regressed badly:** the top-ranked cell held only **11 placements / 7
  drawables / 717 verts (max 125)** — a sparse pocket whose few drawables merely
  have large *resource* size (shader + texture pages), not large *geometry*. So
  `virtual_size` is **not** a usable proxy for vertex count. Reverted both changes
  (density ranking + first-type-2-drawable-per-def). The restored run reproduces
  the Cycle-30e block exactly: **192 instances, 86 distinct drawables, 168,563
  verts / 142,309 tris**, AABB X[−1500.4..−1059.1] Y[753.4..1199.9] Z[1.3..26.4],
  with genuine building shells present (drawables of 13,257 / 12,183 / 10,290 /
  9,183 / 9,004 / 6,098 / 5,776 / 4,706 verts). A true building-mass ranking would
  need an up-front *extraction* pass to read real vertex counts (future:
  `VODKA_REGION_BY_VERTS`); it was not worth the regression risk this cycle.
- **MAT-02 located, not yet solved.** On this 86-drawable world block the diffuse
  resolve decoded **0** textures: the archive-wide type-5 walk reached only **270**
  `.ytd`-style dictionaries from the top of `levels.rpf` and matched **none** of
  the drawables' texture-hash candidates. This corroborates that world building
  diffuses are **not** in the reachable type-5 dictionary path — they live in the
  undecoded **type-4/67 main-world texture store** (the standing MAT-02 blocker).
  Embedded grcTexture headers are rare in world drawables (1 of 86), and the one
  found parses to non-mult-of-4 dims (2055×2762, dxgi 54), i.e. not a
  block-compressed albedo — likely a heuristic false positive, so the embedded
  route is not the main path. Next MAT-02 step: RE the type-4/67 store header.
- Geometry remains **untextured**; the promise's "textured" criterion is therefore
  genuinely unmet. No inflation: this cycle restores known-good geometry and
  pins down where the textures are, nothing more.

## Cycle 30d — 15 December 2026 — GPU visual-regression test through the production renderer (REND-03)

EVIDENCE: VERIFIED on the real machine (RTX 5060 Ti, windowless); GPU-gated
`#[ignore]` so CI without a GPU stays green. 141 editor tests pass (2 ignored).

- Complements the Cycle-30 **software** rasteriser regression test with a genuine
  **GPU** one through the PRODUCTION renderer (`editor::headless` →
  `view3d::render_offscreen`), per the directive to use the verified headless GPU
  renderer for visual regression, not only the software path. Over a clearly
  SYNTHETIC cube it asserts (1) **byte-for-byte render determinism** across two
  passes, and (2) the cube **occludes the sky in the frame centre** — the centre
  differs from a geometry-free render through the same renderer and camera,
  proving the GPU actually rasterised the geometry (not just the sky gradient).
- Both GPU-gated tests (`offscreen_render_produces_a_nonuniform_image`,
  `offscreen_cube_render_is_deterministic_and_occludes_the_sky`) pass on the
  RTX 5060 Ti with no visible window.

## Cycle 30e — 15 December 2026 — archetype route integrated into region-scene; 192-instance block rendered through GPU (WORLD-02, intermediate)

EVIDENCE: VERIFIED IN READER + VISUALLY VERIFIED (intermediate, honest). Render
PNGs kept locally only (git-ignored `docs/research/renders/`); nothing
proprietary committed or distributed.

- **`region-scene` now combines both resolution routes and aggregates spatially.**
  It builds the `joaat → drawable` map, collects **every** resolvable placement
  across `levels.rpf` with its world position (direct `+0x78` preferred, else
  archetype `+0x0c`), bins them into 150 m cells, takes the densest 3×3 block, and
  bakes the type-2 geometry into a neutral `.mmscene`.
- **Measured:** 7,496 resolvable placements collected; densest ~450 m block =
  **192 placements (64 direct + 128 archetype), 86 distinct drawables, 168,563
  verts / 142,309 tris**, AABB ≈ 440×446 m, Z 1.3–26.4 m. Rendered offscreen
  through the **production GPU renderer** (RTX 5060 Ti, windowless) + 4 studio
  angles.
- **Honest assessment:** the archetype route doubles instances over direct-only
  and the set *contains* building shells (vert distribution min 8 / median 148 /
  **max 13,257**; 8 drawables ≥ 4,700 verts), BUT the block renders as
  predominantly small-object scatter (props/kerbs/fences), **not** a coherent
  building-rich cityscape. Geometry + placement + GPU render path are confirmed on
  authentic data; a representative building region is **NOT yet demonstrated**.
- **Next:** (a) per def pick the *largest* drawable (hi-LOD shell) not the first
  type-2 key; (b) rank regions by building-geometry density, not placement count;
  (c) confirm a large archetype→drawable is a building by a close render.
  Orientation still identity; textures (MAT-02) separate. Promise NOT emitted.

## Cycle 30c — 15 December 2026 — entity→archetype link IDENTIFIED: record+0x0c = joaat-32 archetype name (WORLD-02)

EVIDENCE: VERIFIED IN READER (reader `arch-joaat`, git-ignored; 1,798
real-placement CMapData resources / 13,819 records; controlled baseline).

- The long-open entity→archetype reference is **identified and validated**:
  **`record+0x0c` is a joaat-32 archetype-name hash**. `arch-joaat` builds two
  key sets from type-74 payloads — ALL hash-like `u32` (53.1 M, baseline 1.237 %)
  and a structurally-isolated **def-name** set (value repeating at +0x00/+0x08
  with a small count at +0x04 = the `CBaseArchetypeDef` header; 226 k, baseline
  **0.0053 %**) — then tests every entity 32-bit offset.
- Result: **+0x0c matches a def name in 66.40 %** of records (≈ 12,500× over
  baseline); every other offset is noise; the direct-drawable halves +0x78/+0x7c
  (which lit up against the catch-all) correctly score **0 %** against the
  def-name set, confirming they are drawable keys, not archetype names.
- The 66 % (not 100 %) is expected: mixed record strides (0x70/0x90) and the
  ~18 % pure +0x78 direct-drawable placements. This supersedes the "joaat-32 or
  index" uncertainty from Cycle 30b.
- **Chain completed + measured (same cycle, reader `arch-resolve`):** building a
  `joaat-32 → drawable name_hash64` map from the type-74 defs (78,659 entries)
  and resolving `levels.rpf`'s 13,819 real-placement records gives: direct +0x78
  route 18.0 % (unchanged sanity check), **archetype route `+0x0c → def →
  drawable` resolves 50.8 %** (7,016 records) with **1,590 distinct drawables**.
  So the full chain `entity.+0x0c (joaat-32) → type-74 def → drawable
  name_hash64 → type-2 geometry` is established end-to-end, lifting resolvable
  placements from 18 % → ~51 % and pulling in real geometry variety (building
  shells, not just the +0x78 rock/prop scatter).
- **Next slice (docs/world-format.md):** extend reader `region-scene` to the
  archetype route (resolve +0x0c via the map, fall back to +0x78, bake position,
  decode type-2 geometry, emit `.mmscene`) and render offscreen through the GPU
  path — the visual confirmation of building shells. Textures (type-4/67,
  MAT-02) remain separate.

## Cycle 30b — 15 December 2026 — "local archetype table" refuted; defs are in levels.rpf, link is not name_hash64 (WORLD-02)

EVIDENCE: VERIFIED IN READER (reader `arch-table`, git-ignored; 10 real-placement
CMapData resources). Structural finding only — no names/hashes/keys committed.

- The last in-resource hypothesis for the entity→archetype link (a per-resource
  archetype **dependency table** reachable from a `CMapData` header block pointer,
  indexed by the entity record) is **refuted**. `arch-table` follows every
  in-range header block pointer as a `name_hash64` array (stride 8 and 0x20) and
  also scans the whole resource for keys: **0 `levels.rpf` type-74 archetype keys
  appear anywhere** in any of the 10 resources; the only keys present are a few
  **type-2 drawable** keys (the direct +0x78 refs for the ~18 % subset).
- **`arch-global` refinement (same cycle):** building the type-74 key set across
  `levels.rpf` + `common.rpf` + `data.rpf` + `packs.rpf` shows the extras add
  **~0** keys (union 5,674 vs 5,672) — so the archetype defs **are in
  `levels.rpf`**, not a separate global pack — and the per-offset `name_hash64`
  match against that global set is still **≈ 0 %** (peak +0x50 = 0.07 %).
- **Net conclusion:** the entity→archetype reference is **not a `name_hash64` in
  any form**; the archetypes live in `levels.rpf` and are referenced by a
  **joaat-32** hash or a **local slot index**, resolved via `GetSlotByHash`.
- **Next slice (documented in `docs/world-format.md`):** extract the type-74
  **joaat-32 archetype-name array** (`m_names`: length = def count, all hash-like
  `u32`) straight from bytes, then test the entity record's 32-bit fields against
  it (candidates: the varying id near +0x48, a 32-bit half of +0x3c). The +0x78
  direct-drawable route continues to render meanwhile.

## Cycle 30 — 15 December 2026 — visual-regression guard for the diagnostic software rasteriser (REND-03)

EVIDENCE: UNIT TESTED (2 new tests; 141 editor tests pass).

- **Synthetic-fixture visual-regression test** over `editor::sceneraster` (the
  supplementary software rasteriser kept per directive §2). The fixture is a
  plain 8-vertex / 12-triangle cube, clearly labelled SYNTHETIC per
  `docs/TESTING.md` — never presented as an authentic GTA VI asset. The test
  locks three things that a baseline relies on: (1) **byte-for-byte render
  determinism** (two renders of the same scene produce identical pixels — no
  hashed iteration order, no uninitialised reads); (2) a coarse **8×8 occupancy
  silhouette** (the four centre cells painted, the four frame corners empty) that
  survives single-pixel jitter but catches any projection / framing / cull /
  z-buffer regression; (3) a sane painted-fraction band. A second test guards the
  `solo = Some(out_of_range)` path (draws nothing). This hardens the diagnostic
  path without touching the production GPU renderer (REND-03 headless GPU, Cycle
  29) or claiming a content milestone.

## Cycle 29c — 15 December 2026 — per-build compatibility profiles + safe handling of unknown builds (PROD-03)

EVIDENCE: UNIT TESTED (2 profile tests; 139 editor tests pass) + VERIFIED on the
real machine (`--detect`).

- **`gamedetect::profile_for(&BuildId) -> BuildProfile`.** A `KNOWN_BUILDS` table
  keyed by program byte length maps a detected build to its capabilities
  (`Caps{world_read, textures}`). An unrecognised build returns a **safe,
  degraded** profile (all caps off, world reading gated) so a game update never
  makes the tool silently misread an archive it was not validated against —
  directive §6 "per-build compatibility adapters" + "safe handling of
  unsupported builds".
- **`VodkaEdit --detect`** now prints the profile line (supported / SAFE MODE +
  per-cap flags). VERIFIED: `scarlett-120181760 → supported, world_read=true,
  textures=false` (honest — main-world textures still in progress).

**World RE note:** the type-74 (CMapTypesData) archetype layout is pointer-chased
(a hash-map of index pairs behind the +0x08 array, scattered def objects behind
the other header pointers) — byte-guessing it is the discouraged path; the
entity→archetype link needs Ghidra-level class identification (deferred as a
dedicated RE task, not repeated here). The render path and all product modules
continue independently per blocker-recovery.

## Cycle 29b — 15 December 2026 — offscreen Photography Studio (PHOTO-01) on the headless renderer; direct-ref region density exhausted

EVIDENCE: VISUALLY VERIFIED (4 studio photos through the production renderer,
offscreen) + UNIT TESTED (3 GPU-free camera tests; 138 editor tests pass).

- **`editor::photo` (tracked).** Renders a studio set of a scene through the
  production renderer (`crate::headless`) with no window: four auto-framed angles
  (front / three-quarter / side / top). `VodkaEdit --photo <in.mmscene>
  <out_prefix> [size]` writes one PNG per angle. The camera/framing logic is pure
  and unit tested without a GPU. VERIFIED on the real machine: four 768×768
  photos of the authentic cached region, offscreen. The in-game-renderer half of
  PHOTO-01 remains for runtime integration.
- **World negative result (prevents a repeat experiment):** `region-scene` over
  `levels.rpf` with `min_resolved=50` finds **no** CMapData region with ≥50
  directly-resolvable `+0x78` drawables. The direct-reference subset is genuinely
  sparse prop/rock scatter; representative buildings/roads therefore **require**
  the entity→archetype *indirect* resolution (no denser direct-ref region exists
  as a shortcut). Next actionable world step: resolve `CEntityDef.archetypeName`
  (likely a joaat32 into a per-resource archetype list or via the streaming
  GetArchetype/GetSlotByHash path) — a dedicated RE task, not another value-match.

## Cycle 29 — 15 December 2026 — headless GPU rendering through the production renderer (REND-03), offscreen, no window

EVIDENCE: OFFSCREEN VISUALLY VERIFIED (real NVIDIA hardware GL 3.3) + UNIT/
INTEGRATION TESTED (GPU-gated test passes; 135 editor + 60 view3d tests green).
Directly delivers directive §2 (genuine headless GPU rendering path). No visible
window is ever shown.

- **`view3d::render_offscreen` (tracked).** Renders a `Scene` through the exact
  production `Renderer` (same shaders, materials, `frame::build`, `MeshCache`)
  into an off-screen framebuffer (colour texture + depth renderbuffer), reads the
  pixels back (top-left origin). Reuses the live-viewport pipeline — no renderer
  rewrite. The host supplies the GL context, matching view3d's design.
- **`editor::headless` (tracked, Windows WGL).** Creates a *windowless* hardware
  GL 3.3 context with glutin: a hidden, never-shown helper window only so WGL can
  initialise, a hardware-accelerated config (a software config yields a GL 1.1
  context with no FBOs — the bug that cost two tries), a window surface used only
  as the default framebuffer while rendering targets the off-screen FBO. Non-
  Windows builds compile to a clear "unavailable" stub, so CI is unaffected.
- **`VodkaEdit --render-scene-gl <in.mmscene> <out.png> [size]`** drives it.
  **VERIFIED on the real machine:** `3.3.0 NVIDIA 621.40 / RTX 5060 Ti`, a
  1024×1024 PNG of the authentic cached region rendered through the real renderer
  (sky gradient + ground grid + lit solids), peak memory ~157 MB, **no window**.
- **GPU-gated integration test** (`offscreen_render_produces_a_nonuniform_image`,
  `#[ignore]`) passes on this workstation; ignored in CI (no GPU) so the suite
  stays green without a display.
- **This removes the visual-evidence blocker for the promise** (gate 3): visual
  verification through the *actual* MapMaster Studio renderer no longer needs a
  visible window. The software rasteriser (`--render-scene`) is kept as a
  supplementary diagnostic.
- **Still not the acceptance milestone.** The region shown is the sparse `+0x78`
  prop/rock subset (not representative buildings — WORLD-02 entity→archetype link
  open) and **untextured** (main-world type-4/67 store — MAT-02 open). Both are
  *content* blockers, not render-path blockers.

## Cycle 28 — 15 December 2026 — production integration: automatic game/build detection, per-build asset cache validation, and automatic viewport world loading (PROD-02)

EVIDENCE: UNIT TESTED (6 gamedetect tests, 133 editor tests pass) + VERIFIED on
the real machine (`--detect`) + IMPLEMENTED (viewport auto-load fallback).
Continues the primary goal's production-integration mandate while the main-world
texture store (Cycle 27) stays blocked on deep RE — texture research does not
block this unrelated work.

- **Automatic install + build detection (`editor/src/gamedetect.rs`, tracked).**
  `detect_game()` locates the `game` folder with no user input: the
  `VODKA_GAME_DIR` override first, then common launcher layouts (Rockstar, Steam,
  Epic, library folders) probed across every drive letter. Detection only
  *locates* files — it never opens an archive or needs the game's keys. Build id
  is the program's byte length (`scarlett-<len>`), cheap and update-sensitive.
- **Per-build asset cache with validation/invalidation.** `AssetCache` keys a
  cache directory per build label and writes a `build.stamp`; `is_fresh_for`
  rejects a mismatched/missing stamp and `invalidate_if_stale` removes an old
  build's cache, so a game update is a clean new cache and stale indices/scenes
  are never reused.
- **Automatic world loading into the live viewport.** `load_world_overlay()` now
  prefers `VODKA_WORLD_SCENE` (engineering override) and otherwise falls back to
  `gamedetect::auto_scene_path()` — the extracted `region.mmscene` in the fresh
  cache of the detected build. Normal usage needs no path, env var or manual
  file; a stale cache is refused even if its scene file is present.
- **Reader bridge — the cache is filled automatically.** `gamedetect::ensure_region`
  locates the local git-ignored reader (`locate_reader()`: `VODKA_READER` then
  conventional build paths; the editor runs it as an external process and does
  **not** depend on the reader crate, so CI still builds without it), reuses a
  fresh cached region, else runs `region-scene` into the build's cache with the
  reader's progress/errors streaming through. `VodkaEdit --build-region [min]
  [tex_index_dir]` drives it.
- **End-to-end pipeline VERIFIED on the real machine.** `--build-region` with no
  env var: detected `scarlett-120181760` → ran the reader over `levels.rpf`
  (81,367 type-2 drawable keys) → extracted an **authentic** region of **9
  instances / 3 distinct drawables (8,035 + 8,852 + 3,650 verts) / 67,918
  triangles**, real world AABB X[-2461..-2182] Y[-2032..-1952] → wrote
  `region.mmscene` (2.08 MB) to the cache. `--detect` then reports the region
  "will auto-load"; `--scene-info` loads all 9 instances into the live renderer
  types, **all valid and renderer-ready**.
- **`VodkaEdit --detect`** reports the full chain (folder/program/world, build,
  cache state, region readiness), all with no env var set. CLI retained as an
  engineering/testing tool.
- **Still untextured / not the acceptance milestone.** The extracted region is
  **0 textured** — it is authentic geometry at authentic world positions, but
  the main-world albedo store (Cycle 27) is still undecoded, and the live-viewport
  *visual* verification needs a window (not launched). WORLD-02's textured
  acceptance milestone remains unmet.
- **Open (PROD-02 last mile):** trigger `ensure_region` automatically from the
  GUI open path (background thread + on-screen loading progress), rather than the
  `--build-region` CLI step; validate normal/emissive/transparency once the
  albedo store is decoded.

## Cycle 27 — 15 December 2026 — persistent texture index (decode-by-hash verified) + authentic scene into the live renderer types; world-albedo store located as the blocker

EVIDENCE: VERIFIED IN READER (texture index + decode-by-hash) + UNIT TESTED
(the `.mmscene` → live-renderer loader) + IMPLEMENTED (interactive viewport hook).
Heavy local I/O was authorised this session, which unblocked the texture work.

- **Persistent, resumable texture index (`tex-index`, reader).** A random-access
  on-disk index (`.mmtexidx`: numeric hashes + structural offsets + chunk framing
  only — no names, keys or pixels) mapping each texture `name_hash` → the exact
  resource (absolute offset + chunk table + its slot in the dictionary). Idempotent
  and resumable at dictionary granularity (a resource already indexed is skipped
  without decompressing); flushes periodically. `tex-decode <archive> <index>
  <hash> <out.png>` decodes any texture by hash with **no re-walk and no keys**
  (only the TOC is encrypted; resource payloads are not). **VERIFIED IN READER:**
  decoded an authentic 2560×1440 BC7 image straight from `textures.rpf` by hash
  through the index.
- **Texture storage mapped — split by archive family.** type-5 dictionaries
  (decodable today) live in the game's **`pack/` directory**:
  `pack/core_restofworld/core_restofworld.rpf` = **145 type-5 dicts / 217 textures
  / 99 albedo-sized BCn** (indexed, matches prior MAT-02). `textures.rpf` type-5 =
  **UI / loading art** (1,972 hashes). But the **main-world albedo store is NOT
  type-5**: `levels.rpf` has only **9 distinct** type-5 hashes; `pack/story000`
  (20 GB) and top-level `packs.rpf` have **no type-5 at all** — large **type-4 /
  type-67 / type-78** resources instead (story000 type-67 ≈ 1.5 GB) that
  `parse_dictionary` does not decode. Drawables carry a shader group but **0
  embedded dicts** (`drawable-probe`); levels.rpf is **not** encryption-gated
  (`cipher-probe` ≈ 0). The resolved billboard/prop regions reference this
  non-type-5 store, so they resolve only small generic textures (a 4×4 default,
  filtered at ≥64 px; a 64×64) — **not** authentic materials. **Next RE target:
  decode the type-4/67 header + the shader-group texture slot.**
- **Index-based association (`region-scene … <tex_index_dir>`).** Resolution now
  consults the prebuilt indices and attaches, per drawable, the **largest colour
  texture whose hash the drawable actually references**, filtered to ≥64 px so a
  4×4 engine-default placeholder is **never** presented as the authentic material.
  On the test region the only index match was that 4×4 default → honest **0
  textured** (no fake textures baked).
- **Authentic scene → the live renderer types (tracked, UNIT TESTED).** New
  `editor/src/worldscene.rs` loads a `.mmscene` into the renderer's own
  `MeshInstance`/`MeshData`/`TextureData` (flat per-face normals generated, UVs
  kept, region recentred), with 3 unit tests. `VodkaEdit --scene-info` validates a
  scene through those types headlessly (authentic region: 5 instances, all
  valid, renderer-ready). `VODKA_WORLD_SCENE` makes the editor draw the region in
  the **same glow viewport** as the map tiles — the interactive path the software
  rasteriser does not exercise. 127 editor tests pass.

NOT satisfied (WORLD-02 stays partial, no promise): the **textured** acceptance
still needs the world-albedo store decoded (type-4 RE, above); on-screen
**VERIFIED IN EDITOR** of the live viewport needs the maintainer to run it (no
windows are opened here). Reader code stays git-ignored; `worldscene.rs`,
`--scene-info`, the viewport hook and docs are tracked.

## Cycle 26 — 15 December 2026 — end-to-end authentic-geometry render: region resolver → neutral .mmscene → offscreen rasteriser

EVIDENCE: VERIFIED IN READER (resolver) + VERIFIED IN EDITOR (offscreen render).
First working path from authentic archive data to a rendered 3D world region.

- **`entity-ref2` (full-value test):** tests full 64-bit `name_hash64` membership
  per record offset. **record+0x78 = a genuine full type-2 drawable name_hash64**
  (18.0%, confirming Cycle 25's half-test was a true direct reference). **Type-74
  archetype `name_hash64` ≈ 0% at every offset** — this **corrects** Cycle 24/25:
  the ~82% non-+0x78 placements do **not** carry a type-74 def key at a fixed
  record offset (+0x3c's constant `0x4030caf3_d67c630d` is not a def key). The
  entity→archetype link is a joaat/index into the CMapData header archetype
  table — now the primary open RE problem (and the route to building shells).
- **Region resolver (`region-scene`, reader):** picks the densest real-placement
  CMapData region, resolves +0x78 → type-2 drawable, extracts authentic geometry
  (positions/UVs/indices), bakes world position (identity orientation for now),
  emits a neutral **`.mmscene`** (world metres + UVs + indices + decoded RGBA
  only; no names/hashes/keys).
- **Offscreen rasteriser (`sceneraster` / `--render-scene`, editor, 4 unit
  tests):** software, perspective, z-buffered, textured/shaded render to PNG,
  **no GL, no window** (≈20–30 MB peak). A solo render of a resolved drawable
  shows **solid, coherent, correctly-shaded low-poly rocks** — authentic 3D world
  geometry at authentic coordinates. 124 editor + 60 view3d tests pass.

NOT satisfied (WORLD-02 stays partial, no promise): (a) **textures** — confirmed
**external, not embedded** (in-resource texture-header probe = 0 across resolved
drawables); the shared texture dict is in a **multi-GB package** (only ~270
type-5 dicts reachable under the 64 MB descend limit, ~1,009 under 256 MB–1 GB,
none holding the region's hashes). The resolver already carries each drawable's
referenced-hash candidates + an archive-wide type-5 resolve with early-stop;
it needs the big texture package in scope — a deliberate, I/O-heavy index step
(deferred: no heavy sustained I/O while the user is at the PC). (b)
**representative content** — +0x78 is ~18% (terrain detail/props); building
shells need the archetype route; (c) **orientation/scale** — packed rotation near
+0x60..+0x78 undecoded, baked identity. docs/world-format.md updated. Reader
git-ignored; rasteriser + scene format are tracked.

## Cycle 25 — 14 December 2026 — direct entity→drawable reference (+0x78, 18%); placement-count correction

EVIDENCE: VERIFIED IN READER. New `entity-ref` command: over real-placement
resources only (non-degenerate world AABB), test whether a record holds a 64-bit
pair whose both halves are type-2 drawable-store keys, at each offset.

- **record+0x78 resolves at 18.0%** (2,489/13,819 records); all other offsets
  ≈0%. Chance for both halves of a random 64-bit to be in the 162,733-key set is
  ≈0%, so +0x78 is a **real direct drawable reference** for ~18% of placements;
  the other ~82% reference via the type-74 archetype (def+0x40). Resolver gets two
  paths: entity→archetype→drawable (primary) and entity+0x78→drawable (direct).
- **Placement-count correction:** real-AABB filtering gives 1,798 resources /
  13,819 records, far below 94,475 — that figure conflated normalized/matrix
  (unit-AABB) non-placement resources. True count is above 13,819 (the ≥5 m span
  filter drops tight clusters) but well below 94,475.

Editor already has the render target (view3d::scene::TexturedModel from neutral
MeshData+TextureData; type-2 geometry 100% decoded with UVs; BC7/BC6H textures
decoded). NEXT: build the region resolver (position + quaternion + drawable →
neutral textured scene → offscreen render in MapMaster Studio), starting with the
directly-resolvable +0x78 subset. docs/world-format.md updated. Reader git-ignored.

## Cycle 24 — 14 December 2026 — real entity-record layout (position + 64-bit ref + quaternion); family red-herring

EVIDENCE: VERIFIED IN READER. `mapdata-hdr` dumps a whole type-73 CMapData and
locates the real transform array by in-AABB Vec3 density, correcting the
stride-family picture.

- The `arch-link` stride "families" mixed two resource kinds. A stride-0x20
  resource has a **degenerate unit AABB** (X[-0..0] Y[-0..1] Z[-1..0]) and
  rotation-matrix records — **not a world placement** (normalized/interior). And
  "stride-0x90 field +0x08" was just position Z. So the earlier per-family
  offset table does not describe placements.
- A real **stride-0x90** resource (AABB X[-696..-693] Y[6642..6645] Z[1.7..3.7],
  a street cluster) gives the first trustworthy record layout (0x90 B): position
  Vec3 @ +0x00; a **64-bit reference @ +0x3c** (huge-magnitude = hash, constant
  across the resource's entities; arch-link scored +0x3c at 52% into type-74) —
  the archetype/drawable reference; a per-entity id/index @ +0x48; and a
  **rotation quaternion @ ~+0x70** (−0.707, 0.707 = 90°). Rotation was previously
  UNKNOWN; scale is likely the 1.0,1.0 pair @ +0x1c.

So for real placements: position(+0x00) + archetype ref(+0x3c) + quaternion
(~+0x70). Written up in `docs/world-format.md`. NEXT: test whether +0x3c resolves
as a type-74 archetype or a type-2 drawable, filter placement resources (real
AABB) from normalized/interior ones, then a region resolver. Reader git-ignored.

## Cycle 23 — 14 December 2026 — correction + byte-level confirmation of the archetype → drawable def

EVIDENCE: VISUALLY VERIFIED (def → drawable); entity → archetype PARTIAL. A
byte-level dump of real type-74 defs both **corrects Cycle 22** and nails the
drawable link.

Correction: Cycle 22's "entity holds a direct archetype name hash, 95–100 % into
type-74 at per-family offsets" was **inflated by structural constants**
(`0x00010001`, `0xffff0000`, `0x01000000` — NaN/packed/flag values that occur in
every resource and passed the filter). Tightening `hashlike` to reject any value
with a zero byte (a real name hash has all four bytes populated) removes them.
After the fix the clean small families still resolve ~100 % (0x24→+0x20 73 refs,
0x40→+0x04 14, 0x60→+0x1c 23, 0x28→+0x3c 84), but the dominant 0x20 family (82k
records) is diffuse and 0x90 exposes none — so the per-entity archetype field is
**located for several families, still open for the two largest**. Union of clean
references: 1,038 (was 1,809).

Confirmed by reading def bytes: a type-74 archetype def is keyed by a
`name_hash64` at **def+0x00**, holds **64-bit reference pairs** (lo,hi) often
**duplicated across LOD slots** with small count fields, and one pair — around
**def+0x40** — is the **drawable**: both its 32-bit halves are type-2
drawable-store keys (`0x8bd74105`/`0x0463a7e7`, `0x9734761e`/`0x2fd491ac`; chance
≈ 0.004 %/word) and it varies per def. def-to-def stride ~0x114–0x2a0 B
(subclass-dependent). So **archetype → drawable is a 64-bit name-hash reference**,
readable in bytes. Written up in `docs/world-format.md`.

Also dumped the CMapData container (`mapdata-hdr`): header block pointers at
+0x08/+0x28/+0x38/+0x40 with packed counts at +0x48 and the 0DRP+0x7a tag at
+0x10; block B is a shared `{name_hash64, flags, ptr, size}` reference array
(identical entries across resources). And found a real limitation: `stride_lock`
can mis-locate the entity array on a resource whose count/rotation-matrix region
sits inside the AABB (it locked one at +0x44 = counts + matrix rows, not
positions), and near-zero floats like `0xb58637bd` slip past the hash filter —
so the per-entity archetype field needs the **structural block-pointer parse**,
not statistical record-offset probing. NEXT: parse the block pointers + counts
to enumerate the reference entries and classify blocks (transforms vs archetype
refs vs data), then a region resolver (the gate for a textured render). Reader
stays git-ignored.

## Cycle 22 — 14 December 2026 — entity → archetype → drawable chain traced (the #28 keystone)

EVIDENCE: VERIFIED IN READER. The reference chain from a placed entity to its
original drawable is located statistically with the new `arch-link` command.

Method: intersect small, clean candidate sets against the words present in
type-74 (`CMapTypes`) payloads, with a chance baseline. Two filters make the
signal legible — exclude floats (a joaat name hash is uniform 32-bit; coordinate
floats cluster in a narrow exponent band and swamp the overlap) and segment the
entity candidate offsets by stride family.

Findings (5,407 type-73 and 5,672 type-74 resources; type-74 word set 40.0 M;
162,733 type-2 drawable keys; chance ≈ 0.93 %):

- The entity record holds a **direct archetype name hash** at a per-stride-family
  offset (0x20→+0x1c, 0x24→+0x20, 0x28→+0x3c, 0x40→+0x30, 0x60→+0x1c), resolving
  into type-74 at 75–100 % (75–99× chance). Reference cardinality is low (heavy
  prop reuse). Union of resolving references: **1,809 hashes**.
- The "contiguous local archetype table" model is **refuted**: 245,629 non-float
  hash runs resolve into type-74 at only 2.0 % (≈ chance).
- Type-74 archetype defs are variable-length (~0x38–0x50 B; gap histogram peaks
  0x38); every one of the 5,672 type-74 resources contains ≥2 of the 1,809
  references.
- Each def's name hash is followed by a **type-2 drawable name hash at ≈ +0x40**
  (delta histogram peaks +0x40/+0x44; chance vs the 162 k-key set ≈ 0.004 %).

Chain: `entity.record[+familyOffset] → type-74 archetype def → def[≈+0x40] →
type-2 drawable → material/texture`. Positions were already reliable; this
locates the per-object mesh reference. Written up in `docs/world-format.md`
(Evidence: entity → archetype → drawable reference chain). NEXT: byte-level def
layout per subclass, the 0x90 family's reference, and a resolver that walks the
chain for a region (the gate for a textured render). Reader code stays
git-ignored; only structural offsets are recorded, no asset names or keys.

## Cycle 21 — 14 December 2026 — reliable entity parse (AABB-gated, stride-locked) + honest correction of the Cycle-20 count

EVIDENCE: VERIFIED IN READER. Replaces the Cycle-20 quaternion heuristic with a
structural parse validated against the engine's own extents field, and corrects
the placement count.

CMapData header read directly from bytes (not inferred): the resource is a RAGE
paged resource with the `0DRP` tag at +0x10 and a pointer+count array shell;
the **streaming-extents AABB is at +0xf0** and the **entities-extents AABB at
+0x110** (each Vec4 min+max, `.w` duplicates `.x`, entities nested in
streaming). `mapdata-probe 73` validates this nested double-AABB at the fixed
+0xf0 slot for 60.9% of resources and by header scan for most of the rest. Type
74 (`CMapTypes`) has the identical shell (same `0DRP` tag, a count of 20 at
+0x20 on one resource).

New `mapdata-xform 73` command — the reliable parse. Per resource: read the
entities-extents AABB, require each record's leading **Vec3 at record+0x00** to
lie inside it, recover the dominant record stride from the spacing of in-AABB
hits, and keep the longest on-lattice run. Position is at record+0, independently
confirmed by a `world-coords` scan that finds the same clean rows (a stride-0x90
resource steps one record every 144 bytes through tightly clustered world
coordinates). Across the archive: **94,475 entity records in 3,882 resources**,
span X[−11900..4674] Y[−8448..10201] Z[−2540..1700]; stride families 0x90 (1213
resources, world-coords-validated), 0x2c, 0x20, 0x30, 0x24, 0x28.

Honest correction: the Cycle-20 `mapdata-entities` probe reported 46,735
placements from a unit-quaternion signature. Re-validated against each
resource's own entities-extents AABB, only **142 of 46,735** (0.3%) actually lie
inside the engine's declared entity extents — the rest were rotation-matrix rows
and sliding float matches. The quaternion count is therefore not reliable; the
AABB-gated `mapdata-xform` parse supersedes it. `mapdata-entities` now also
reports its AABB-confirmed subset so the two commands agree.

- IMPLEMENTED — `cmapdata_entities_aabb` (fixed-slot +0xf0 then header scan),
  `mapdata-xform` (AABB-gated, stride-locked, per-record archetype-field probe),
  AABB confirmation added to `mapdata-entities`.
- VERIFIED IN READER — header offsets, 94,475 records, stride families, the
  46,735 → 142 correction.
- VERIFIED IN EDITOR — the 94,475-record CSV streams through the committed
  `--world-region` pipeline (grid 1,812 cells, 89,989 streamed at 4 km, 88,000
  after LOD, 81 MB peak) and renders to an offscreen OBJ.
- NOT RESOLVED — the per-record archetype reference (a probable name-hash after
  the position) resolves to a type-74 archetype, not a type-2 drawable, so it is
  ~0 against the drawable set. Next slice: parse the `CMapTypes` archetype array
  (type 74) to get the per-archetype name-hash set and the archetype → drawable
  link, closing the placement → archetype → drawable → texture chain. Positions
  are reliable; per-object mesh is not resolved until then. The textured world
  region depends on this slice.

## Cycle 20 — 14 December 2026 — BREAKTHROUGH: type 73 (CMapData) carries the entity transform array (placement)

Corrects the Cycle-16/17 refutation of type 73. EVIDENCE: VERIFIED IN READER.

Established that type-6 BvhDrawable resources carry NO rmcDrawable geometry at
all: a `bvh-inner 6` pass that scans the WHOLE virtual block (every 8-byte offset
and every stored pointer, up to 128 KB) decodes 0% — so type 6 is genuinely
bounds/BVH only, and the renderable geometry is all in type 2 (local archetype
drawables). Rendering the authentic world therefore needs the entity placement
(which archetype goes where), not type-6 geometry.

Found the placement: a new `mapdata-entities <type>` probe scans each resource
for a unit rotation quaternion with a world-range position just before it (the
`CEntityDef` signature). **Type 73 is the strongest and only world-scale match**:
records whose positions are realistic world coordinates at ground level, with
rotations that cluster. The richest type-73 resource holds 231 such records; a
representative cluster is pos ≈ (1053.6, 3955.4, 31.5), (1068.6, 3955.3, 31.5),
(1053.4, 3949.1, 31.5) — nearby positions all sharing the **identical**
quaternion (0.891, 0.454, 0, 0). Clustered identical rotations at world
positions are the fwMapData signature and cannot be float coincidence. Other
types: 74 (archetypes) and 4 match the probe but with local, non-world positions
(archetype-local data, not placement).

Corrected model:
- **Type 73 = `CMapData` placement** — metadata header (the "hash/pointer table"
  seen in Cycle 16) FOLLOWED by the entity transform array (position + rotation;
  archetype hash + scale alongside). This is the real WORLD-02 placement source.
- Type 2 = local archetype drawable geometry (100% decodable).
- Type 6 = world bounds / BVH (collision, visibility) — a parallel positioning
  signal, not the entity list.
- Resolution chain: entity (type 73) → archetype hash → `GetSlotByHash` →
  archetype (type 74) → drawable (type 2). All by name hash (Cycle 19).

Record structure: type-73 resources are fixed-stride record arrays whose record
size varies by resource (strides **0x50 / 0x60** seen). Each record has a world
position with ground-level Z, a rotation, and int/hash fields; consecutive
records step smoothly in space (X 2043.877→2043.872→2043.870) — a row of props,
which only real placement produces. Integer fields include a probable archetype
name hash (`0x7324e3d9`). (The resource also holds rotation matrices that a naive
quaternion scan false-matches; a world-scale position filter separates real
records.)

Actionable extract: `mapdata-entities 73` over the whole archive detects
**46,735 entity placements** in 4,725 resources, full-world extent
(X[−13874..13627], Y[−15994..15964]). They load through the committed editor
`--world-region` pipeline and render to an offscreen OBJ (3 km slice = 29,909;
LOD 17,457). These are heuristically detected placements (a dense real subset),
not yet the full verified entity set.

NOT complete: the exact `CEntityDef` field offsets (position, rotation form,
archetype-hash offset, scale) are the next slice, then archetype → drawable
resolution and rendering placed geometry. World placement stays PARTIAL until
real archetypes are positioned and verified.

## Cycle 19 — 14 December 2026 — store architecture via Ghidra; offscreen OBJ verification wired end-to-end

Ran the authorized headless Ghidra analysis of the owner's executable (import
completed, cached for the session) and decompiled the drawable store path.
EVIDENCE: VERIFIED IN READER (decompilation) + VERIFIED IN EDITOR (offscreen OBJ).

Store architecture (proven from decompiled code):
- The `BvhDrawableStore` vtable is 40 `fwAssetStore` slots. One slot is
  `GetSlotByHash`: a 64-bit name hash → chained hash table →
  `(module & 0x3f) << 22 | (slot & 0x3fffff)` packed stream index. **Stores are
  keyed by name hash**, so placement→archetype→drawable references resolve by
  name hash (classic RAGE), which is why type-6 BVH bytes hold no raw drawable
  pointers.
- Every store-vtable slot is slot-pool management or the hash lookup — **the
  resource parser is not in the store vtable**. Each paged resource is built by
  its own `datResource` constructor registered with the paging resource-type
  system. Those constructors (`CMapData` entity layout; the `BvhDrawable`
  header) are the next RE entry point; the store is a dead end for layout.
- Reader confirmed the geometry split by actual vertex coordinates: type-2
  vertices lie within ±32 m (local 64×64 cells → placed archetype geometry);
  type-6 has no plain-drawable geometry at a shallow offset (`BvhDrawable`
  header).

Offscreen verification + streaming wired into the committed editor:
- `editor::worldobj::region_wireframe_obj` writes the streamed tile slice as a
  wireframe OBJ (openable in any viewer; no GL window). `--world-region` gained
  an optional `[out.obj]`. VERIFIED IN EDITOR: a focus at the city centre with a
  1500 m radius streams 9967 tiles via the spatial grid (7097 cells), LOD trims
  to 8543, and a 9967-box wireframe OBJ is written; 15 MB peak.
- The `--world-region` streaming query now uses `TileGrid`/`scene_lod`
  (WORLD-03) rather than a brute-force scan.

Tests: view3d 60, editor 116. Committed knowledge in docs/world-format.md
(store architecture, name-hash keying, resource-constructor frontier).

## Cycle 18 — 14 December 2026 — WORLD-03: spatial index + LOD over the placed tiles

Committed, tested scaffolding for streaming the ~40k placed world tiles.
EVIDENCE: UNIT TESTED (editor 114).

- `editor::worldregion::TileGrid` — a uniform grid bucketing tiles by centre;
  `near()` visits only the cells a query radius can reach, so cost scales with
  the view, not the tile count. A test asserts `grid.near` equals brute-force
  `near` at every tested radius.
- `WorldRegion::scene_lod(grid, full, coarse, min_footprint)` — a level-of-
  detail scene through the grid: full detail within `full` m, only large-
  footprint tiles out to `coarse` m, nothing beyond. Tested.

Open (WORLD-03): instancing, GPU culling, and wiring the grid-driven streaming
set into the live viewport (window-gated).

## Cycle 17 — 14 December 2026 — geometry layer found: type 2 = local tile drawables (100% decode); type 6 is a BvhDrawable wrapper

Verified where the renderable world geometry lives, and corrected a Cycle-16
over-statement. New reader command `tile-drawable <type> [limit]` runs the
existing GEOM-01 drawable decoder over every resource of a type and reports
decode rate, vertex/triangle totals, and the range of the drawable's own bound
vectors (local vs world). EVIDENCE: VERIFIED IN READER (levels.rpf).

- **Type 2 = the geometry layer.** 600/600 sampled type-2 resources decode
  (100%) to real meshes — **6.1M vertices, 8.7M triangles** in the sample. Their
  bounds are uniform and **local**: bound_a ≈ (−32,−32,z), bound_b ≈ (32,32,z),
  i.e. a 64×64 m footprint centred on the origin. So type-2 geometry is stored
  in local tile space and *placed* elsewhere — it is not pre-positioned.
- **Type 6 is NOT a plain drawable.** 0/1500 sampled type-6 resources decode
  with the plain-drawable decoder: type 6 is a *BvhDrawable* with a different
  header. Its world-space AABB (the Cycle-16 placement layer) is real, but its
  inner geometry is not reachable by the type-2 path. This corrects the
  Cycle-16 wording "each type-6 resource is a world-positioned drawable whose
  geometry/BVH follow": the *bounds* are world-space; the *geometry* is behind a
  BvhDrawable header.

Refined model: **type 2 = local drawable geometry (100% decodable now), type 6 =
world-positioned BVH bounds (the placement layer)**. The committed type-6 AABB
placement (Cycle 16) stands as the positioning layer.

Follow-up probe (`bvh-inner`): tried the plain-drawable decoder at every 8-byte
offset 0..0x200 from the root and through every stored pointer in the first
0x100 bytes of each type-6 resource — **0% decode** (the same probe decodes
**100%** of type-2 at root+0x000, so it is sound). So **type 6 carries no
embedded plain-drawable geometry at a shallow offset**: it is bounds-only, and
the type-6→type-2 link is an index/association, not embedded geometry. Next
slice: resolve that link (a BVH→drawable index, or matching a type-2 local
extent to a type-6 world AABB; the engine BvhDrawable layout would settle it),
after which the existing GEOM-01/MAT pipeline renders each positioned tile
directly. Committed knowledge in docs/world-format.md.

## Cycle 16 — 14 December 2026 — WORLD-02: authentic world region reconstructed from placed type-6 tiles

Cycle 15 left WORLD-02 pointing at `MapDataStore` (type 73) as the placement
source. Reading the bytes refuted that and settled where placement actually
lives. (EVIDENCE: VERIFIED IN READER + VERIFIED IN EDITOR.)

Findings:
- **Type 73 (`MapDataStore`) is NOT entity transforms.** Dumping a type-73
  resource shows a tagged hash/pointer metadata table (a 4-byte tag at +0x10,
  hash pairs, pointers, high-entropy name hashes) — not positions/rotations/
  scales. The "placement is a separate map-data store" guess is refuted by its
  own bytes.
- **Type 6 (`BvhDrawableStore`) tiles ARE world-positioned.** Each type-6
  resource header carries a world-space bounding sphere + AABB in its first
  0x50 bytes (radius at +0x14; world (x,y) points at +0x20/+0x30/+0x40). So
  type 6 is both the spatial/physics/visibility structure (Cycle 15) *and* the
  placement anchor: the set of type-6 resources tiles the whole map.
- **World extent extracted:** a reader pass (`world-tiles 6`) auto-detects each
  resource's largest valid world AABB and resolves **41678 of 41701** type-6
  tiles (99.9%). Placed world extent: X −10240..9126 (19366 m), Y −8704..11863
  (20567 m), Z −7346..7761 m ≈ **19.4 × 20.6 km**.

Implementation (committed, no game bytes/names in the repo — the reader writes a
neutral `cx,cy,cz,sx,sy,sz` CSV):
- `view3d/src/world.rs` — `parse_world_tiles` / `bounds` / `tiles_to_boxes` /
  `WorldTile::into_box`. EVIDENCE: UNIT TESTED (6 tests; view3d lib 60 pass / 2
  ignored).
- `editor/src/worldregion.rs` — `WorldRegion`: load the CSV, centre on a focus,
  select the streaming slice within a radius, and build a `view3d::Scene` in
  scene space (`scene = world − focus`). EVIDENCE: UNIT TESTED (4 tests).
- `editor/src/main.rs` — headless `--world-region <tiles.csv> [x y r]`: reports
  the placed world's extent and the streaming-slice tile count. EVIDENCE:
  VERIFIED IN EDITOR — on the real extraction it loads 41678 tiles, reports the
  19366 × 20567 m extent, and a 3 km-radius camera at the city centre streams
  21410 tiles. No window; peak memory 13 MB.
- `docs/world-format.md` — committed, reproducible record of the format and the
  evidence (engine class names + structural offsets only; no asset names/keys),
  so the RE knowledge no longer lives only in git-ignored dirs or memory.

Status: WORLD-02 world placement = IMPLEMENTED + VERIFIED IN EDITOR for position
and footprint. Open (next slices): per-tile rotation/scale (UNKNOWN), archetype
association via `MapTypesStore` type 74 → original meshes/textures/materials
(NOT IMPLEMENTED), and streaming/LOD/collision from the preserved per-tile BVH
(NOT IMPLEMENTED). NOT marked complete: entities are positioned by AABB, not yet
resolved to their archetypes.

## Cycle 15 — 14 December 2026 — DEFINITIVE binary RE: type 6 = BVH bounds, not placement

Ghidra 12.2 provider live (installed Cycle 14, picked up after a full client
restart; a ~31-min one-time import+analysis of the 115 MB executable is cached for
the session). Reverse-engineered the RAGE asset-store registration path.

Findings (proven from the game's own code; EVIDENCE: VERIFIED IN READER via
decompilation of the shipped executable):
- One base store constructor registers 28 streaming stores. Each passes a store
  name, a module index, and a resource VERSION field.
- **levels.rpf resource type 6 is handled by `BvhDrawableStore` and
  `BvhFragmentStore` — it is embedded BVH bounds over drawables/fragments, i.e.
  spatial/physics bounds data, NOT entity placement.** This DEFINITIVELY resolves
  the Cycle-11 open question and overturns the earlier working guess "type 6 =
  placement". It explains Cycle-13's zero archetype-hash matches: a BVH bound store
  holds no by-name archetype references. The structural BVH (1491 nodes, grid table,
  AABB floats) found earlier is exactly a BvhDrawable's BVH.
- **Real world placement (fwMapData / .ymap-equivalent) is a separate store,
  `MapDataStore`** — the only sampled store flagged as having dependencies
  (consistent with placement referencing archetypes). This is the correct RE target
  for WORLD-02, not type 6.

Impact on the plan:
- WORLD-01 (type 6 identity): CLOSED — type 6 proven = BVH bounds. The editor can
  treat type-6 resources as bounds/occlusion geometry, not entities.
- WORLD-02 (authentic placement): retarget from type 6 to MapDataStore. Next RE
  step: settle which census type_byte MapDataStore consumes (candidates 73 vs 0 —
  must be read from the loader dispatch, not assumed) and decompile its resource
  constructor for the entity-record layout (archetype ref + transform).
- Detailed addresses/strings kept in git-ignored docs/research/world-structure-notes.md.

## Cycle 14 — 14 December 2026 — Ghidra provider installed (pending client restart) + translate-gizmo axis math

Binary RE (owner consented to the install):
- Installed Ghidra 12.2 (ghidra_12.2_PUBLIC_20261016.zip, 569,712,708 bytes) to
  `C:\Users\Samo\ghidra\ghidra_12.2_PUBLIC`; JDK 25 (Temurin 25.0.2) already present.
- Set `GHIDRA_INSTALL_DIR` persistently and ran `rea setup --yes`: wrote the REA MCP
  registration into `.claude.json` (backup saved). `rea setup` doctor reports the
  Ghidra provider **configured + available, version 12.2, all 10 host checks healthy**
  (configuration, platform, architecture, installation, version, headless,
  native_decompiler matches win32/x64, java, native_authority, temp_directory).
- STATUS: the rea MCP server already running in this session predates the
  registration, so it still reports `install_dir: null` (provider_unavailable).
  A one-time **Claude Code restart** is required for the server to relaunch with
  the new environment; after that the type-6 parser RE can proceed. BLOCKED only on
  that restart, nothing else.

Editor (parallel, unblocked):
- Added `pick::ray_axis(ray, origin, axis)` — the closest point on an axis line to
  the mouse ray, the mathematical core of axis-constrained translate-gizmo dragging
  (complements the existing `ray_plane`/`ray_ground` plane handles). Pure, handles
  non-unit axes, rejects rays parallel to the axis. EVIDENCE: UNIT TESTED
  (`ray_axis_projects_onto_the_handle`, view3d lib 54 pass / 2 ignored).

## Cycle 13 — 14 December 2026 — type-6 reference test: zero matches against the full resource-identifier set

Goal: without installing any new tool, add free data-driven evidence on whether
type 6 is entity placement (which must reference archetype identifiers) or a
physics/BVH bound store (which references nothing by name).

Method: broadened the TOC name-hash collector with a `VODKA_HASH_ALL=1` switch so
it gathers the name hash of **every** resource type (not only type-2 drawables),
then re-ran `world-coords 6` over the first substantial type-6 resource and
counted how many of its u32 words equal a known resource identifier.

Result (levels.rpf, first type-6 resource, virt=73872):
- drawables-only identifier set (~80,000 u32 ids): refs = **0**
- all-types identifier set (~79,460 u32 ids, drawables + bounds + archetypes + …): refs = **0**

Reading: against ~80k genuine resource identifiers, type 6 matches none. This is
consistent with the **physics/BVH bound-store hypothesis** (type 6 holds no
by-name resource references) and inconsistent with a naive ".ymap of TOC-name
references". EVIDENCE LEVEL: corroborating, NOT decisive. The collector is
budget-capped (40000 resources) so the set is not exhaustive, and — the known
false-negative risk from Cycle 11 — RAGE placement records reference archetypes
by a JOAAT of the asset name, which need not equal the RPF TOC name hash. A real
placement block could therefore also score 0 here. So this test can only
strengthen, never prove, the physics-bound reading.

Conclusion: the free data-driven avenue is now exhausted. Deciding type-6
semantics for certain requires reading the game's own parser (binary RE with a
disassembler provider). That is gated on a one-time Ghidra install (~1 GB; JDK 25
already present) + owner consent (the RE tool itself mandates asking, and team
policy forbids installing third-party tooling without a security check). Pending
that consent, WORLD-02 authentic reconstruction proceeds on the EXPERIMENTAL
type-6 reading, clearly labelled, and parallel editor work continues unblocked.

## Cycle 12 — 14 December 2026 — renderer integration: authentic model → viewport types

Git-tracked crates (`editor/view3d`, `editor`) and the git-ignored exporter.
No window opened; verified by unit + integration tests on real data.

- IMPLEMENTED + UNIT TESTED — the viewport mesh type now carries textures end to
  end at the data level: `MeshData.uvs` with `from_obj` parsing `vt` and
  `a/t/n` faces (dedupe by (pos, uv, normal), OBJ v flipped to top-left);
  `mesh::textured_floats` / `TEXTURED_FLOATS` CPU vertex packing; a
  dependency-free `TextureData` (RGBA8 + validate) with a first-party `.mmtx`
  container (`to_mmtx`/`from_mmtx`: magic `MMTX`, v1, u32-LE w/h, RGBA8); an
  `mtl` `map_Kd` parser; and `TexturedModel::load` that assembles OBJ + MTL +
  `.mmtx` into a mesh+texture pair. view3d suite 54 tests.
- INTEGRATION TESTED (authentic data) — the git-ignored `textured-export` now
  also writes a `.mmtx` sidecar (same stem as the PNG) from the already-decoded
  RGBA8. A real GTA VI drawable exported to `model.obj` + `model.mtl` +
  `tex_00e60030.mmtx` (1024×512) loaded cleanly through `TexturedModel::load`:
  2037 vertices / 3246 triangles / 2037 UVs (one per vertex) and a 1024×512
  texture of exactly 2 097 152 bytes. So the authentic asset pipeline feeds the
  viewport's own mesh+texture types, proven without opening a window.
- IMPLEMENTED (not visually verified — needs a window) — the GL textured-draw
  path. `MeshInstance`/`MeshDraw` carry an optional `TextureData`; the solid
  shader gained `a_uv`/`v_uv`, a `u_tex` sampler and a `u_textured` flag (a `TEX`
  macro maps `texture`/`texture2D` per GLSL interface); `GpuMesh::new_textured`
  uploads the RGBA8 texture and the 11-float vertex layout (adds `a_uv` at offset
  36); `sync_meshes` builds a textured mesh only when the texture validates and
  every vertex has a UV; the draw binds the texture on unit 0 and sets
  `u_textured`. Strictly additive and opt-in — a mesh with no texture renders
  exactly as before. Builds clean; full suite green (view3d 53, editor 108). The
  one remaining step — seeing the textured model on screen — is window-gated.
- Also this cycle: dashboard-first README — a generated status block (impl /
  verified %, counts, test total, top open work) and an SVG progress-by-module
  chart (`dashboard/progress.svg`) are written from the registry into README.md
  between `STATUS:AUTO` markers, so headline numbers are never hand-set. Replaced
  the stale hand-written status paragraph.

## Cycle 11 — 14 December 2026 — reliability correction: type-6 semantics unproven

Cycles 9–10 progressively narrowed WORLD-01 and Cycle 10 labelled type 6
"placement data (`.ymap`)". That label is an **inference, not verified**, and is
hereby downgraded — the owner's directive forbids unverified assumptions in
production.

What *is* verified in reader (unchanged, structural): type-6 resources hold
world-space float positions in coherent per-sector clusters, a quantised BVH
(1491 nodes × 16 B at 0x090f0), a u16 grid-index table (0xb0) and the pointer
graph linking them.

What is **not** established: that those positions are *entity placements*. A
decisive test failed to confirm it — type-6 resources score **0** matches
against the drawable/archetype `name_hash64` set, yet a real `.ymap` must
reference archetypes. Two hypotheses remain open:
1. type 6 is **not** placement but a **physics bound composite**
   (`phBoundComposite`-equivalent): world-space child-bound transforms + a BVH,
   with no archetype name references — fully consistent with what was observed.
2. type 6 **is** placement, but references archetypes by a **different hash
   function** (e.g. JOAAT) than the `name_hash64` tested, so the match test gave
   a false negative.

Neither can be resolved reliably from byte patterns alone. The decisive,
owner-authorised method is to read the game's own resource parser (binary RE of
the owner's executable) to learn (a) what resource type 6 is and (b) the exact
record layout — rather than ship a parser built on a guess. Until then WORLD-01
stays **partial**, and the resource is described by its *verified structure*, not
an assumed semantic. Dashboard WORLD-01 note corrected accordingly.

## Cycle 10 — 14 December 2026 — world placement is type 6 (correcting Cycle 9)

Crate `editor/gamefiles` (git-ignored; keys in process memory only). Own code
only. Reader-level; no game run, no windows.

Cycle 9 named type 74 the placement data because it matched drawable name-hashes
most strongly. A position scan corrected that: type 74 carries **no world
positions** (its hash + lodDist + local AABB + bounding sphere is an *archetype
definition*, `.ytyp`-equivalent — it matches drawable names because an archetype
is named after its asset). The resource that actually holds world positions is
**type 6**.

- VERIFIED IN READER — **world placement / map data is resource type 6** in
  `levels.rpf` (7408 resources). A new `world-coords` scan found, in one type-6
  resource, a spatially coherent cluster of world positions — e.g.
  (-6318.81, -877.00, 0.88), (-6386.18, -951.63, -2.86), (-6351.78, -914.04,
  -1.33) — all inside one map sector, in the map's coordinate space (WORLD-04
  measured the whole map at 12.5×17.7 km).
- IMPLEMENTED (partial decode) — entity **positions are packed vec4** (xyz + w)
  at a 16-byte stride. A `res-hex` raw dump of the entity array showed the
  position run followed by a unit-quaternion-like group (1,1,1,1 and small
  normalised triples = **rotation**) and a pointer+count structure (count 1387,
  virtual pointer 0x500000b0) — a proper resource layout with an indexed array.
  type-6 references archetypes by the archetype-**name** hash (a different
  namespace from the drawable resource names), which is why it scored ~0 on the
  drawable-name test while still being the placement data.
- Corrected type map for `levels.rpf`:
  - type 6 (7408) — **placement / map sectors (`.ymap`)**: world positions +
    rotation + archetype-name references.
  - type 74 (838) — **archetype definitions (`.ytyp`)**: name hash, lodDist,
    local AABB, bounding sphere; no positions.
  - type 73 (24748) — collision / bounds geometry; no references.
  - type 11 (1797) — candidate archetype group / extended defs (LOD ladder).
- VERIFIED IN READER (structure) — type 6 is a **spatial grid**, not a flat
  entity array. Root (+0x08) → a node structure at 0xfa60 → grid nodes; each
  node has a 0x20 header (flags + a sector constant 48.6631, repeated at the
  root), then an **SoA vec4 position array** (first entry at 0xf750 =
  (-6318.81, -876.99, 0.8794, 0.005)), then rotation quaternions, then a
  pointer+count (0x500000b0, count 1387) to a packed **u16 grid-index table** at
  0xb0 (values are entity indices; 0xffff = empty cell). A flat 16-byte-stride
  scan over the whole resource does *not* recover a clean position set (it
  yielded 17 noisy points with a 20 km bbox) — positions must be read per grid
  node, which confirms the structured layout.
- VERIFIED IN READER (structure) — the internal pointer graph (every 8-aligned
  u64 that lands back inside the virtual block) maps the resource: root(+0x08) →
  node struct 0xfa60; a node struct 0xfa80 → 0xf730 (the float-position block);
  and a pointer 0xf980 → 0x090f0 whose count is **1491**, with the array ending
  exactly at 0x0ee20 (0x090f0 + 1491×16). That array is a **quantised BVH**:
  16-byte nodes = six u16 (a normalised AABB, root = 0x8000/0x7fff = full unit
  cube) + a u32 child index, indices descending down the hierarchy — a
  streaming/culling acceleration structure, not the float transforms.
- CONCLUSION — type-6 positions are reached through the BVH/grid, not as a flat
  array. Heuristic bulk scans were tried and rejected on evidence: a 16-byte
  stride scan gave 17 noisy points (20 km bbox); a 4-byte stride + dominant-cell
  cluster gave phantom triples from mis-aligned windows. The real float
  positions are genuine (e.g. the verified (-6318.81, -876.99, 0.88) cluster)
  but must be read at BVH leaves respecting vec4 alignment.
- PENDING (WORLD-02-scale) — implement the structured walk: traverse the BVH /
  grid nodes, read each leaf's position SoA + rotation SoA + archetype-name
  reference, pair position[i] ↔ rotation[i] ↔ archetypeName[i], then resolve the
  archetype-name hash through a type-74 `.ytyp` to its drawable. That yields a
  reconstructable sector. The exact leaf record (count-field semantics) is best
  confirmed from the game's own fwMapData parser (owner-authorised binary read)
  rather than guessed, to avoid a fragile heuristic parser.
- Diagnostics added (git-ignored tool): `world-coords <exe> <archive> <type>
  [min-refs]`, `res-hex <exe> <archive> <type> <off> <len>`,
  `world-positions <exe> <archive> <type> [out.obj]` (flat scan — kept as a
  probe; not a clean extractor, see above). Library suite 28 passing; release
  build clean. Structural offsets only — no asset names, keys or bytes recorded.

Dashboard: WORLD-01 stays partial / verified-in-reader, now with the correct
resource type and world-space positions decoded.

## Cycle 9 — 14 December 2026 — locating world placement (map) data

Crate `editor/gamefiles` (git-ignored; keys in process memory only). Own code
only. Reader-level reconnaissance toward WORLD-01; no game run, no windows.

- VERIFIED IN READER — **world placement data is resource type 74** in
  `levels.rpf`. A type census over 60000 scanned resources found type 2
  (drawables, 15138), type 73 (24748 — the most numerous), type 74 (838) and
  others. A new `world-probe` command scored each type by how many of its u32
  words match drawable 64-bit name-hashes (archetype references) versus plain
  coordinate-like float runs:
  - type 73 (24748 resources) — wall-to-wall coordinate floats, **0** archetype
    references ⇒ collision / bounds geometry (phBound-equivalent), *not*
    placement.
  - type 74 (838 resources) — **96–148 archetype references per resource** plus
    thousands of transform floats ⇒ the map-sector / entity collection
    (fwMapData / `.ymap`-equivalent). This is WORLD-01's gateway.
  - type 11 (1797) — one sampled resource held 40 references with values 4 / 32 /
    256 (LOD-distance ladder) ⇒ candidate archetype definitions (`.ytyp`).
- VERIFIED IN READER — **archetypes are referenced by 64-bit name-hash** (the
  same `name_hash64` the archive TOC stores for drawables): each reference shows
  up as two adjacent 32-bit halves. A new `world-dump` command deduplicates the
  halves, measures the record stride and prints each record's fields.
- IMPLEMENTED (partial decode) — the type-74 entity record is ~**144 bytes**
  (dominant stride 144, with 160 and 24 also present). Decoded fields, aligned
  to the record start: u64 archetype hash at +0x00 (repeated at +0x18),
  **lodDist** at +0x30 (observed 50 / 100 / 152), a **local AABB** (bbMin at
  +0x38, bbMax at +0x44) and a **bounding sphere** (centre +0x54, radius +0x5c).
- PENDING — the explicit world-space **position** and **rotation** are not yet
  isolated: the +0x08 field is not a consistent coordinate (one record shows
  ~1.2e10 there), so position is stored elsewhere in the record or in a parallel
  array, or the sector carries a tile origin the instances are relative to.
  Next slice: cross-reference a type-11 archetype definition and find the
  instance/placement array that carries position + quaternion.
- Diagnostics added (git-ignored tool): `world-probe <exe> <archive> <type>`,
  `world-dump <exe> <archive> <type>`. Library suite still 28 passing; release
  build clean. No asset-name strings, keys or bytes recorded — structural
  offsets only.

Dashboard after this cycle: WORLD-01 moved from not-implemented to partial /
verified-in-reader (format located, references + bounds decoded; position
pending).

## Cycle 8 — 14 December 2026 — authentic cross-archive textured model

Crate `editor/gamefiles` (git-ignored; keys in process memory only). Own code
only.

- IMPLEMENTED — cross-archive textured export. The world's render drawables
  bind their material textures by **global name-hash resolved at load**, not by
  a resolvable pointer (textures are separate type-5 resources). Confirmed:
  core_restofworld 55/60 and story000 drawables reference `textures.rpf`
  (1972 distinct hashes; 218 matches in the first 60 core drawables, clustered
  in the shader parameter blocks). `textured-export` now pre-indexes the shared
  texture archive, resolves each drawable's referenced diffuse hash against it,
  decodes the texture and writes `model.obj` (positions + normals + UVs) +
  `model.mtl` (`map_Kd`) + the diffuse PNG — an authored pairing (the texture
  the drawable itself names), not a guess.
- FIXED (decode correctness) — `tex_pixels`: a texture's pixel span runs from
  its pixel pointer to the **next** texture's pixel pointer (or the block end
  for the last), because level 0 is stored last within each texture's own
  region. Bounding by `usize::MAX` overshot into the following texture and
  noised the lower part of multi-texture-dictionary decodes; bounding by the
  neighbour pointer is correct for both single- and multi-texture dictionaries.
- VISUALLY VERIFIED —
  - a real **story000 main-world drawable**: 21244 vertices / 21244 UVs /
    23035 faces, its referenced diffuse resolved cross-archive to a clean
    2048×1024 BC7 from `textures.rpf`, exported as OBJ+MTL+PNG;
  - a character **normal map** (2048×2048 BC1) and a **BC7 detail atlas** from
    `core_restofworld.rpf` decoded to crisp, anatomically coherent detail.
- UNIT TESTED — full library suite 28 passing. New diagnostics: `shader-dump`
  (shader-group structure), `tex-dump` (header fields + resource sizes).

Dashboard after this cycle: implementation 51.8%, verified 33.1%, 6 blockers.
MAT-01 and REND-01 done + visually verified; M-TEXMESH milestone reached.

## Cycle 7 — 14 December 2026 — BC6H (HDR) decode

Crate `editor/gamefiles` (git-ignored; keys in process memory only; numbers
only in the committed docs). Own code only; no third-party library was added.

- IMPLEMENTED — `bc6h.rs`: full BC6H decoder (all 14 modes) for DXGI 94/95/96.
  Reads the mode (2- or 5-bit), scatters the mode-specific header bits into
  endpoints via the per-mode `(field, bit)` descriptor table, sign-extends,
  inverse-transforms the delta endpoints, then per pixel unquantizes both
  endpoints, interpolates with the 3-/4-bit index weights, finish-unquantizes
  and converts the resulting half-float to `f32`. Output is linear HDR RGB,
  with a Reinhard + gamma tonemapped 8-bit preview for the RGBA pipeline.
  The `DESC` / `INFO` / `MODE_TO_INFO` tables are transcribed byte-exact from
  Microsoft's DirectXTex `BC6HBC7.cpp` (MIT) by parsing its arrays
  programmatically (1148 = 14×82 descriptor pairs validated), not from memory.
  The 2-subset partition shapes and fix-up anchors are shared with BC7.
  Wired into `texture.rs::decode_level0_rgba8` (arms 94/95 unsigned, 96 signed).
- UNIT TESTED — 6 tests (mode-11 solid max-half, reserved-mode opaque black,
  half-float known values, unquantize reference points, table shapes, RGBA8
  preview). Full library suite 26 passing.
- VISUALLY VERIFIED — a real 128×128 `BC6H_UF16` (DXGI 95) HDR environment map
  from the owner's own `textures.rpf` decoded to a smooth reddish gradient
  (horizontal smoothness 0.36, i.e. spatially coherent, not noise). Census:
  `textures.rpf` holds 739 BC6H textures (DXGI 95) among 2629 total.

All texture block formats the reader meets are now decoded: BC1, BC3, BC4,
BC5, BC6H, BC7, plus RGBA8/BGRA8. No unsupported block format remains.

### MAT-02 — world material textures located

Using the BC6H/BC7/BCn reader on the owner's own archives, the world
material/albedo textures were located. They are **not** in `textures.rpf`
(UI/branding/decal, 2629 textures) or `levels.rpf` (terrain DXGI-56 + control
DXGI-87); they live in the **streaming pack archives** `pack/*.rpf`.
`core_restofworld.rpf` holds 145 texture dictionaries, 217 textures, of which
99 are albedo-sized colour BCn — 146 BC1 (DXGI 71, up to 2048×2048), 31 BC3,
26 BC7 — all tile-mode 5. This supersedes the earlier "not located in
accessible archives" conclusion.

### MAT-05 — streaming-pack textures now decode (two fixes)

Decode of the pack textures was blocked by two reader bugs, both now fixed:

1. The exact mip-layout gate (`layout_matches`, which held on `textures.rpf`)
   failed 0/217 on pack textures because streaming textures pad each mip up to
   a 4 KiB tile boundary, so the stored element count exceeds the exact mip
   sum (e.g. 87552 stored vs 87383 computed for a 1024² BC1). Added
   `TextureHeader::decodable()` — the stored block need only be *at least* the
   mip chain; level 0 is stored last, so decoding from the end of the block is
   still correct.
2. `ResourceMap::slice_to_end(ptr, usize::MAX)` overflowed its end computation
   and wrongly reported zero available pixel bytes. Fixed with saturating
   arithmetic (`slice_to_end_handles_max_len` regression test).

- VISUALLY VERIFIED — with no override, the default `texture-png` path now
  decodes streaming-pack textures. A real **2048×2048 BC1** and a
  **1024×1024 BC7** character/material atlas from `core_restofworld.rpf`
  de-tiled and decoded to sharp, coherent detail (eyebrows, ears, wrinkles,
  lips; hair/beard tufts). Not noise, not UI — authentic world content.
- UNIT TESTED — `decodable_allows_alignment_padding`,
  `slice_to_end_handles_max_len`; full library suite 28 passing.

This closes MAT-02 (located + decoded) and MAT-05. World/character material
textures from the streaming packs are now first-class in the reader, using the
same BC1/BC3/BC6H/BC7 decoders.

Dashboard after this cycle: implementation 47.6%, verified 30%, 6 blockers
(TEX-04, MAT-02, MAT-05 all done + visually verified).

## Cycle 6 — 14 December 2026 — BC7 decode and the texture→mesh linkage

Crate `editor/gamefiles` (git-ignored; keys in process memory only; numbers
only in the committed docs). Own code only; no third-party library was added.
The game was not run and no window was opened.

### Implemented

| What | Label | Evidence |
|---|---|---|
| BC7 decode (DXGI 97/98/99) — all 8 modes, partition/anchor/weight tables, P-bits, index planes, rotation | UNIT TESTED + VERIFIED ON SCREEN | `bc7.rs` 5 unit tests (incl. a hand-built mode-6 block); real 4096×1024 BC7 from textures.rpf decoded to a crisp "Vice city, baby" graphic, and a 1024×2112 BC7 from levels.rpf, both viewed — no block artefacts |
| BC7 constant tables sourced byte-exactly, not from memory | VERIFIED | parsed programmatically from Microsoft DirectXTex `BC6HBC7.cpp` (MIT); `tables_have_expected_shape` test; the mode table matched the reference verbatim |
| Cross-archive texture-hash linkage investigation + tooling | VERIFIED (mechanism) | `drawable-probe`, `shader-hash-probe`, `textured-export` tools; `VODKA_DESCEND_MB` override |

### What the investigation established (mechanism, not yet a textured object)

- World drawables carry **no embedded texture dictionary** (0 of 400 in levels.rpf); they reference textures by **name-hash**.
- Cross-archive linkage is real: **36 of 60** levels.rpf drawables contain textures.rpf texture name-hashes inline (449 matches) — the hashes sit in the per-shader parameter blocks (scattered offsets, not a fixed slot).
- But textures.rpf holds only **UI / branding / decal** art (the "Vice city" graphic, gauges, character art). World drawables only match **4×4 placeholder** textures there; the real world **material** textures are not in textures.rpf.
- In levels.rpf, geometry packages and texture packages are **segregated** (a depth-first walk exhausts 20 000 drawables in geometry packages before reaching a texture dictionary), and the accessible texture dictionaries are tiny control textures plus a 512×512 DXGI-56 terrain-tile package.

### Blocker (precisely identified)

- **packs.rpf (4.5 GB) is entirely per-file AES-ciphered**: 0 texture dictionaries and 0 drawables are readable there. The self-contained textured assets (props, vehicles, peds with embedded textures) and, most likely, the bulk of world **material** textures live behind **per-file AES-256-CTR**, which the reader does not yet implement. Until that is built, authored material textures cannot be paired to world meshes. UI/branding/decal textures (textures.rpf) and terrain tiles decode and view correctly today.

### Next step (a decision)

Implement **per-file AES-256-CTR** decryption to unlock ciphered resources. That is the shortest path to a *verifiable, authored* textured 3D object (a self-contained prop or vehicle whose shader points directly at its own embedded, now-decryptable, textures). The alternative — indexing the multi-GB world material packages and reverse-engineering the shader texture-parameter layout — is heavier and yields world tiles rather than a clean single-material object.

Nothing in this cycle is verified in the game. The decoded images were viewed by the assistant; the owner can open the PNGs directly.

## Cycle 5 — 14 December 2026 — decoding original textures to images

Crate `editor/gamefiles` (git-ignored; keys in process memory only; numbers
only in the committed docs). Own code only; no third-party library was added.
The game was not run and no window was opened.

### Implemented

| What | Label | Evidence |
|---|---|---|
| Texture dictionary (`.ztd`, type 5) + texture header parse (dimensions, DXGI format, mip levels, tile mode, element size) and mip-layout verification | VERIFIED IN READER | `textures` tool on textures.rpf: 2,629 textures, all tile-mode-5, all with pixels; mip layout accounts for exactly the stored bytes in 2,364 (the rest are the documented array/volume cases) |
| Gfx10 4 KiB de-tiling (all five element-size tile patterns, 1–16 bytes) | UNIT TESTED + VERIFIED | `texture.rs` de-tile round-trip test; proven on real 8- and 16-byte-block textures below |
| Format decode to RGBA8: R8G8B8A8, B8G8R8A8, BC1, BC3, BC4, BC5 | UNIT TESTED + VERIFIED ON SCREEN | `texture.rs` BC1/BC4 unit tests; real textures decoded and viewed (below) |
| Minimal std-only PNG writer (stored-zlib, own CRC-32/Adler-32) | UNIT TESTED | `png.rs`: PNG round-trips through the crate's own inflate |
| `gamefiles-toc` tools: `textures`, `texture-png [dxgi]` | IMPLEMENTED | — |

Verified by decoding real textures from textures.rpf to PNG and viewing them:
a 1024×2048 BC1 character artwork (sharp, correct colours), a 2048×1024 BC3 UI
gauge (crisp marks), a 256×256 BC5 normal map (coherent R/G). Horizontal
smoothness (mean |Δ| of adjacent pixels) was 0.3–5.6 on these — the low values a
correctly de-tiled image gives; a mis-tiled one would be far noisier. The whole
chain archive → decrypt → decompress → dictionary → header → de-tile → format
decode → PNG works on authentic assets.

### Not yet implemented

- **BC7** (DXGI 98/99, the majority of textures — 1,378 of 2,629 in textures.rpf)
  and **BC6H** (HDR). BC7 needs its partition/anchor/weight lookup tables; these
  are a fixed format dataset and should be taken from a verified reference (the
  Khronos BC7 spec), not reconstructed, then the decoder written against them.
- Reading smaller mip levels (only level 0 is decoded now) and volume/array
  textures.
- Associating a drawable's shader group with its textures and mapping texture
  coordinates (declaration slots 28–31) onto the mesh, to show a *textured*
  mesh rather than mesh and textures separately.

Nothing in this cycle is verified in the game. The decoded images were viewed by
the assistant; the owner can open the PNGs directly.

## Cycle 4 — 14 December 2026 — from archive to a triangle mesh

Crate `editor/gamefiles` (git-ignored; keys stay in process memory, never
printed, logged, committed, packaged or sent; numbers only in the docs). Own
code only. The game was not run and no window was opened. This cycle carries the
reader from a decrypted table of contents all the way to a verified triangle
mesh of authentic world geometry.

### Implemented

| What | Label | Evidence |
|---|---|---|
| Strict TOC validation with the per-entry flags column decoded (D-array row width = flag-0 columns only; valid index `< distinct`) | VERIFIED IN READER | all 12 archives `inventory` valid, 0 directories |
| Recursion into nested archives | VERIFIED IN READER | `tree`: 0 bad magic over script/audio/levels/textures; levels.rpf enumerates 1,812 nested archives, 274,260 entries |
| Resource extraction: chunk-table decode (formats 2/3/4) + own DEFLATE/zlib (RFC 1951/1950) + size check | VERIFIED IN READER | `extract-scan` on levels.rpf: 400/400 unencrypted resources decompress to the exact declared size, 0 errors |
| Own inflate implementation | UNIT TESTED | `tests/inflate.rs` — zlib + raw-deflate vectors incl. a 2 KB dynamic-Huffman block |
| Resource memory map (virtual block at source base `0x5000_0000`, physical at `0x6000_0000`) and pointer resolution | UNIT TESTED | `resource.rs` tests |
| Drawable (`.zdr`, type 2) → model → geometry → vertex buffer + declaration → meshlet → **compact triangle mesh** (positions, normals, indices) | UNIT TESTED + VERIFIED IN READER | `drawable.rs::synthetic_drawable_round_trip`; `mesh` tool on levels.rpf below |
| `gamefiles-toc` tool: `extract-scan`, `tree`, `mesh` (writes Wavefront OBJ) | IMPLEMENTED | — |
| Editor consumes an extracted mesh: `view3d::MeshData::from_obj` (OBJ → the editor's own mesh type, which the 3D view already renders) | UNIT TESTED | `view3d/src/scene.rs` tests; the 71 MB real drawable OBJ loads and `validate()`s via the ignored `real_obj_loads` test (76,074 verts, 128,749 tris) |

Verified on real `levels.rpf` world geometry (`mesh` subcommand, 200 drawables):
**2,271,818 vertices and 3,435,194 triangles** extracted; every drawable's
decoded positions fall exactly inside the drawable's own stored bounding box
(e.g. a 64 m map tile at ±32); the per-meshlet reference/triangle counts sum to
the buffer totals in **7,770 / 7,770** geometries; all triangle indices are in
range and all positions finite (200 / 200). Positions are the packed 64-bit
format (DXGI 0x10) with per-tile scale/offset and axis permutation; normals the
octahedral format (DXGI 0x29). A sample mesh was written to a Wavefront OBJ for
inspection (derived geometry, written only outside the repo).

### Not yet implemented

- Textures (`.ztd`) and materials: decode the shader group's texture references
  and the texture-dictionary pixels, so the mesh can be shown textured.
- The three other model carriers: drawable dictionaries (`.zdd`, type 4),
  fragments (`.zft`, type 3), and `.zvert`; map placements (`.zmap`) to put
  entities at world coordinates.
- Per-file AES-256-CTR, for resources that are separately encrypted.
- Showing the loaded mesh on screen: the editor can already turn an extracted
  OBJ into its `MeshData` (unit tested), but adding it to the live scene and
  seeing it in the 3D view needs a window session, which the standing rule
  defers while the owner is at the computer. The data path is complete and
  verified; only the on-screen step is outstanding.

Nothing in this cycle is verified on screen in the editor or in the game; the
data pipeline (archive → mesh → the editor's mesh type) is verified by tests.

## Cycle 3 — 14 December 2026 — the archive reader

Crate `editor/gamefiles` (git-ignored, key material never committed). The owner
cleared reading key material from their own copy of the program. All work is
read-only on the owner's own files; keys stay in process memory and are never
printed, logged, committed, packaged or sent. Numbers only in the docs. Own code
only; no third-party tool was downloaded, built or run. The game was not run and
no window was opened.

### Implemented

| What | Label | Evidence |
|---|---|---|
| The game's own encoded block cipher (input tables + 13 round tables from the program, per-key round keys + final tables from the key blob), transcribed from the decrypt routine at VA 0x145642C50 | VERIFIED IN READER | `keyblob.rs::decrypt_block_encoded`; synthetic regression test; decrypts real TOCs below |
| Three-region AES-256-CBC TOC decryption with the static key + fixed IV and the section-B chunk-1 key/IV | VERIFIED IN READER | section A of appdata0 decodes to chunk ids {1,5,6,9} — the documented set |
| Columnar TOC as a dictionary: descriptors → row-major index arrays → align-8 value region; entry locations (24-byte form) | VERIFIED IN READER (file entries) | `toc.rs::summarize`; `synthetic_archive_decrypts_and_validates` rebuilt in the real layout |
| `gamefiles-toc` tool: `survey`, `decrypt-check`, `columns`, `inventory` (counts only) | IMPLEMENTED | runs on all 12 archives |

Byte-exact on the three simplest archives (stored total just under file size):
appdata0 (2 entries, 5,216 / 8,880), script (4,353,600 / 4,358,960), shaders
(411,656,864 / 411,695,600). All 12 archives decrypt and parse into plausible
inventories.

### Not yet implemented

- The per-entry flags column `0xB6F5BDB2C66DA2E9` (every archive, flag = 1) and
  the directory/type encoding; the 20- and 16-byte location variants for
  resources and nested archives. Until these are decoded the larger archives
  parse but do not pass the strict in-file bounds validator. See
  `docs/research/archive-reader.md` §Step 2.4. Likely needs the leonidaforge
  `entries.md` / `type-registry.md` notes (not yet fetched).
- Entry extraction (chunk tables, zlib/deflate, per-file AES-CTR), nested
  archives, inner formats (drawables, textures, map placements), and feeding
  real geometry into the 3D view. None started.

Nothing in this cycle is verified in the editor or in the game.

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

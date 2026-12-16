# MapMaster Studio: premises and vehicles editor for VodkaShop

MapMaster Studio is a small desktop program for making **premises** (places a player
can buy in the phone app "Real Estate") and **vehicles** for the VodkaShop mod,
outside the game. It reads and writes the mod's JSON files. You do not have to
type coordinates by hand or start the game for each small change.

It is meant to stay light on weak PCs. It is a single small program that
draws with OpenGL through egui. It redraws only when something changes, and
twice a second to follow the game.

## What it does

- Lists the premises of a mod folder, with search, a "for sale" dot, an
  unsaved marker (`*`) and the number of problems found in each one.
- Shows each place top-down on a plan in metres, north up. Props are drawn as
  rectangles at the size of their own models (approximate until those are
  loaded). You can click, drag, rotate (R), nudge
  (arrow keys), duplicate (Ctrl+D) and delete (Delete) them, and undo or redo
  every change (Ctrl+Z / Ctrl+Y).
- Edits every field of a place: name, id, kind, for sale, price, area,
  picture, description, position, heading and notes. It also edits the selected
  prop's model, label, offset, height above the ground and heading.
- Has a library of props: 18 models that were tried in the game, plus your
  own. Click a model to add it at the centre of the plan, or drag it onto the
  plan.
- Runs checks live and lists the problems. Click a problem to go to the prop
  or field it is about.
- Shows the player's live position from the running game (`live.json`) on
  the plan, and can copy it to the place or to a prop.
- Can show the place you edit in the running game (live preview, see
  below; not tried with the game yet).
- Has templates: Workshop yard, Pool lounge and Empty.
- Keeps a list of vehicles for the shop. These are saved for later: the mod
  does not deliver vehicles yet.

## Build and run

You need Rust (stable). Then:

```
cd editor
cargo build --release
target\release\VodkaEdit.exe
```

`cargo test` runs the unit tests for the file format, the checks, the
geometry, the library import, `live.json`, the live preview files and the
map scan (tiles, meshes, the overview and its file, picking the ground,
`scan.json`, `scan-state.json`). The map tests use made-up tiles under
`editor\target\test-tmp`, never the real tile folder.

On the first start, MapMaster Studio asks for the **mod folder**: the folder that
holds `premises\` and `vehicles\`, for example `...\mods\VodkaShop`.
MapMaster Studio remembers the folder in `%APPDATA%\VodkaEdit\settings.json`. Any
other folder works too, if you want to try things without the game. The two
subfolders are made on the first save.

Command line:

```
VodkaEdit.exe [folder]                    open the editor (optionally on a folder, for this run only)
VodkaEdit.exe --check [folder]            load everything, run the checks, print a summary, no window
VodkaEdit.exe --template <name> <folder>  write a template ("Workshop yard", "Pool lounge", "Empty")
                                          as a new file in <folder>\premises, no window
VodkaEdit.exe --fake-map <folder> [x y z] [--tiles N]
                                          write made-up map tiles into <folder>: 3 by 3 around a
                                          place's position, or with --tiles a whole map of N by N
                                          tiles (N up to 200), no window (see "Map scan")
VodkaEdit.exe --map-stats <folder> [--fresh]
                                          count the map tiles in <folder>, build or update the
                                          overview from them and print times and sizes, no window
```

`--check` exits with code 0 when there are no errors (warnings are allowed)
and 1 otherwise. You can use it in scripts. The program has no console of its
own: send the output of `--check` and `--template` to a file or a pipe
(`VodkaEdit.exe --check folder > check.txt`).

### Keys

| Key | Action |
| --- | --- |
| Ctrl+S | save the current file |
| Ctrl+Z, Ctrl+Y (or Ctrl+Shift+Z) | undo, redo |
| Left drag | move a prop or door (snaps to 0.1 m; hold Shift to turn snapping off) |
| Right or middle drag | pan |
| Mouse wheel | zoom to the cursor |
| Arrow keys | nudge the selection by 0.1 m (Shift: 1 m) |
| R / Shift+R | turn the selected prop by +15 / -15 degrees |
| Delete | delete the selection |
| Ctrl+D | duplicate the selection |
| F | 3D view with a prop selected: show that prop; otherwise fit the place into view |
| Alt + left drag (3D view) | orbit around the selected prop, or around the place when nothing is selected |
| Middle drag (3D view) | slide the camera sideways and up or down |
| Esc | clear the selection |

## Files

All files are UTF-8 JSON. MapMaster Studio writes them with two-space indents and
a fixed key order. It saves to a temporary file first and then renames it over
the old one. Keys that MapMaster Studio does not know are kept when it saves.
MapMaster Studio only deletes files inside `premises\` and `vehicles\`, and only when
you confirm. It never changes a file it could not read; such files are listed
under "Could not be read".

### Premises: `<mod folder>\premises\<file>.json`

```json
{
  "format": 1,
  "id": "prop.bayside_yard",
  "name": "Bayside Workshop Yard",
  "kind": "workshop",
  "for_sale": true,
  "price": 4500,
  "place": "Bayside",
  "picture": "bayside_yard.png",
  "description": "A paved yard fitted out as a workshop.",
  "position": [-461, 1223.5, 3.1],
  "heading": 0,
  "props": [
    { "model": "prop_am_workbench_metal_01a", "offset": [0.7, 6.5, -1.1], "heading": 0, "label": "Workbench" }
  ],
  "doors": [
    { "label": "Front door", "offset": [0, 0, 0], "locked": false }
  ],
  "notes": ""
}
```

| Key | Meaning |
| --- | --- |
| `id` | Unique among all premises files. Letters, digits, `.`, `_`, `-`. |
| `kind` | `house`, `apartment`, `garage`, `workshop`, `lounge`, `shop` or `other`. |
| `for_sale`, `price` | Listed in the app, and the price in dollars. The game pays from the pocket, which holds at most $20,000 and must hold **more** than the price, so the highest price that can be paid is $19,999. |
| `place` | The area shown in the app (shown as "Area" in the editor). |
| `picture` | A PNG or JPG beside the json. The game shows it at 512x512, so use a square picture. "Choose..." copies the file next to the json. |
| `position` | Where the place is in the world (see below). |
| `heading` | Degrees. Of the place: stored, not used. Of a prop: the mod turns the prop to it. |
| `props` | Game objects that appear when the place is owned. `offset` is measured from `position`; `heading` turns the prop about the vertical axis (degrees); `label` is for people. |
| `doors` | **Planned: not used by the mod yet.** Stored for later. |
| `notes` | Free text for you. **Not used by the mod.** |

New files are named after the id: `prop.bayside_yard` becomes
`bayside_yard.json`. Changing the id later does not rename the file.

### Vehicles: `<mod folder>\vehicles\<file>.json`

```json
{ "format": 1, "id": "car.example", "name": "", "model": "", "category": "", "for_sale": true, "price": 0, "picture": "", "description": "" }
```

These are **saved for later: the mod does not deliver vehicles yet.**

### Live position: `<mod folder>\live.json` (written by the mod, read only)

```json
{ "time": "2026-12-13T19:50:01", "in_world": true, "position": [-461.2, 1223.5, 3.1], "heading": 123.4 }
```

While the game runs with the mod, the mod rewrites this file about twice a
second, and at least every 2 seconds. MapMaster Studio reads it twice a second. If
the file is missing or was last written more than 5 seconds ago, MapMaster Studio
treats the game as not running.

### Prop library

- `editor\data\props.json` is the shipped library. It is built into the
  program and holds only the 18 models that were tried in the game. Each entry
  looks like this:
  `{ "model": "...", "label": "...", "category": "...", "size": [w, d], "tried": true }`.
  The sizes are **approximate** and are used only for drawing, and only until the
  game's own model is loaded.
- `%APPDATA%\VodkaEdit\props-user.json` is your own library, in the same
  format. "Add model..." adds one name by hand. "Import names..." takes a text,
  pasted in or from a file, with one model per line. A line can be
  `name | what it is | anything`. Lines that start with `#` or `//` are
  skipped. The category is guessed from words such as bed, sofa, couch, chair,
  table, fridge, cooker, sink, lamp, tool or tyre. Imported models are marked
  **not tried in the game** until you have seen them appear. Right-click one
  of your models to mark it as tried or not tried, or to remove it from your
  library.

Categories: workshop, furniture, seating, bed, kitchen, lighting, outdoor,
other.

## Coordinates

- World metres, with **x to the east** and **y to the north**.
- `position` z is the height of the middle of a standing character, which is
  the **ground + 1.0 m**.
- A prop's `offset` is measured from `position` along the world axes. It is
  not turned with the place.
- In a prop's offset, `dz = -1.0` means the prop stands on the ground, at the
  ground height of the position. The editor shows **height above ground** =
  dz + 1.0 and stores dz. Props do not fall by themselves, so a prop that is
  too high floats and a prop that is too low sinks.
- Headings are in degrees, counter-clockwise from north (0 = north, 90 =
  west), as the game counts them.

**Worked example.** The yard's position is `[-461.0, 1223.5, 3.1]`. The
ground there is at z = 3.1 - 1.0 = 2.1. The workbench has the offset
`[0.7, 6.5, -1.1]`:

- world x = -461.0 + 0.7 = **-460.3** (0.7 m east)
- world y = 1223.5 + 6.5 = **1230.0** (6.5 m north)
- world z = 3.1 - 1.1 = **2.0**, which is 0.1 m below the ground at the
  position. The editor shows this as height above ground = -1.1 + 1.0 =
  **-0.1 m**. This works where the ground falls away a little.

## How to get coordinates

1. Start the game with the mod and open the same mod folder in MapMaster Studio. The
   top bar shows "Game: player at x, y, z" and the plan shows a green
   triangle for the player.
2. Walk to the spot that should be the place's position (for example its
   entrance) and press **Set place to player's position**.
3. Walk to where a prop should stand, select the prop and press **Put at
   player's position**. The prop is put on the ground at your feet. The plan
   follows you live, so you can also look at the triangle and drag props
   around it.
4. Save (Ctrl+S). How and when the running mod reads changed premises files
   is up to the mod.

## Live preview

**Not tried with the game yet.** The editor side is built and unit-tested
against the contract in `docs/LIVE-PREVIEW.md`, but it has not been run
together with the mod.

How to use it:

1. Start the game with the mod (the top bar shows "Game: ...").
2. Open the mod folder in MapMaster Studio (the folder with `live.json`).
3. Select a place and turn on the **Live preview** switch in the top bar.

While the switch is on, MapMaster Studio writes the selected place, saved or not, to
`<mod folder>\preview.json` after every change (at most about 7 times a
second while you drag). The chip next to the switch says what the game did:
"Game not running", "Waiting for the game", "Player not in the world yet" or
"Showing 12 of 14, 1 loading, 1 failed". Props that failed are red on the
plan, props still loading have a "..." badge. Hover a prop, or select it, to
see the error. **Go there** moves the player in the game to the place's
position. A note from the mod, if any, is shown in the status bar.

Turning the switch off, selecting no place, opening another folder or closing
MapMaster Studio tells the game to remove the preview props. The switch is
remembered between runs.

What it does not do yet:

- A place's own heading does nothing: props are placed along the world axes and turned one by one.
- Nothing is saved by the preview: save in the editor as usual. What you see
  in the game goes away when the game closes.
- Doors and vehicles are not previewed.

## Map scan

**State (14 December 2026):** the mod measured the whole map in the running
game (9,762 tiles, 12.5 by 17.7 km) and the editor shows all of it. Both scan
buttons were pressed in the editor's window against the running game. The
contract is in `docs/MAP-SCAN.md`, what was seen in `docs/kb/nalezy.md`
(F-0041 to F-0043).

What it shows: the shape of the world in the 3D view, as far as it was
scanned, up to the whole map (about 12 by 18 km), drawn like a simple city
model. Every 2 m sample is a small flat-topped cell. Where a cell is more
than 1.2 m above or below its neighbour, a vertical wall joins them; where
the heights are close, the surface runs on smoothly. So buildings come out as
boxes with flat roofs, trees and poles as columns, and hills and streets stay
smooth. The editor guesses what each cell is and colours it: ground (grass,
drier on slopes, rock on steep ones, paved grey between buildings, sand just
above the sea), buildings (light concrete, beige or terracotta; one tint per
building), plants (green), and water. The ground is guessed as the lowest
surface within about 24 m; anything 2 m or more above it is a building or a
plant. The sea is a flat surface at z = 0 (measured on the scanned map, see
`docs/MAP-SCAN.md`): every sample below 0 is drawn as water, darker where it
is deeper, and the sea also fills the squares nobody scanned and reaches
12 km beyond the map. It shows only the shape: no textures, no real models,
nothing under a roof or an overhang. Holes of up to a few samples are filled
from their lowest neighbour; larger places where no ground was found stay
holes. Far away the land fades into the haze of the horizon.

How it works:

- The tiles are files in `%LOCALAPPDATA%\VodkaEdit\map\`, one per square of
  128 m. Every user scans their own; they never go into the repository or a
  package.
- **Near the camera, full detail.** The tiles within 350 m of the camera are
  loaded in the background (at most 64; the farthest go first). The height
  of the camera counts: from 350 m up, no tile is loaded in full. The radius
  is a setting: **Map > Full detail within** (100 to 1500 m, kept in
  `settings.json` as `map_detail_radius`). New or changed files are picked
  up every 2 seconds and whenever the camera has moved 16 m.
  Neighbouring tiles share their edge samples, so their edges meet without
  any data from the neighbour; a short curtain hangs down from every tile
  edge to hide gaps against the overview.
- **Everywhere else, the overview**: one cell every 16 m, worked out from
  the tiles' full detail: water where at least half the cell is water, a
  building where at least 35 % is built (at the buildings' height), else
  ground (a little higher under trees), with the average colour of that
  kind. It is drawn as a few large meshes (16 by 16 tiles each, up to about
  61,000 vertices): built cells stand apart with walls, the rest joins
  smoothly. Where a tile is shown in full detail
  the overview leaves that square out, so the two never overlap. The editor
  builds the overview on a worker thread and keeps it in `overview.vmo` in
  the tile folder (format below). On the next start it reads that file and
  reads again only the tiles that are new or whose file time or size
  changed; removed tiles are taken out. The folder is looked at again every
  20 seconds and soon after the scan reports new tiles.
- With map tiles shown, the flat grid is hidden. Without tiles, the view
  looks as before.

Moving around a big map (3D view):

- **Higher up you fly faster**: the speed set with the wheel is multiplied
  by the height above the ground / 15 m (1 near the ground, 20 at 300 m, at
  most 60). The wheel goes from 0.25 to 1000 m/s; Shift is four times
  faster. The speed shown at the bottom of the view is the one in use.
- **Go to place** flies back to the selected place and shows all of it (F
  with nothing selected). With a prop selected, F shows that prop.
- **Go to…** takes a position in the world, "x y" or "x y z" as the game
  and the files write it (`-461, 1223.5, 3.1`), and puts the camera 30 m
  south of it and 20 m up, looking at it. Without z the ground there is
  used when the map knows it.
- **Alt + left drag** turns the camera around the selected prop (around the
  place when nothing is selected); the **middle button** slides it. Neither
  works in the top view or while "Move place here" waits for a click.
- W A S D do nothing while Ctrl or Alt is held, so Ctrl+S saves without
  moving the camera.
- **Top view** (or T while the view has the keyboard) looks straight down
  from 700 m above the point in the middle of the view. Click the ground to
  go there (the camera stops 30 m south of the point, 20 m up, looking at
  it). Press T or the button again to get the old camera back.
- The view sees 20 km; the near clip plane moves out with the height so far
  surfaces do not flicker.

Editing on the map:

- The ground under the mouse is found on the tiles shown in full detail,
  elsewhere on the overview (where neither knows it: the flat ground under
  the place, within 500 m).
- **Dropping a library model** (or clicking it in the library: the middle
  of the view) puts it on the real ground there: its offset z is the
  ground's height minus the place's z, so -1.0 is still the ground at the
  place, and a prop on a roof 7 m higher gets 6.0.
- **Dragging a prop** that stands on the ground moves it along the ground
  (onto roofs too); Shift+drag changes only its height. A prop that does
  not stand on the ground the map knows (lifted to an upper floor, or on
  the floor of a building, which is under the roof the map shows) keeps
  its height when it is dragged.
- **Move place here**: press it, then click the ground in the 3D view. The
  place's position becomes that point, 1 m above the ground (the files'
  convention), rounded to 1 cm. It is one undo step. The props keep their
  offsets, so they move with the place; the camera stays where it was. Esc
  cancels.

Scanning (the **Map** menu, enabled while the game runs):

- **Scan this area** writes `<mod folder>\scan.json`: the place's position,
  a radius of 192 m and a 2 m grid. The text next to the menu comes from
  the mod's `scan-state.json`, for example "Scanning 5 of 16 tiles" or "No
  answer from the mod yet".
- **Scan the whole map...** first asks: the game moves the player over the
  whole map, stop by stop, the game cannot be played meanwhile, and it takes
  long. Then it writes `scan.json` with `"all": true` (`center` is where the
  player stands, else the place). The text then reads "Whole map: stop 3 of
  120, 450 tiles done" and at the end "Whole map done: 9012 tiles".
- **Stop** (or **Map > Stop the scan**) writes the same file with
  `"active": false`; for the whole map the mod puts the player back. Opening
  another folder or closing MapMaster Studio also stops it. A scan can be asked for
  again: the mod skips tiles it already has.

**`overview.vmo`** (the editor's own file, little-endian; deleting it is
safe, it is built again from the tiles):

| Offset | Type | Meaning |
|---|---|---|
| 0 | 4 bytes | `VMO2` (an older `VMO1` file is built again) |
| 4 | u32 | cells per tile side: 8 (one cell every 16 m) |
| 8 | i32, i32 | tile index (ix, iy) of the grid's south-west tile |
| 16 | u32, u32 | width and height of the grid in tiles |
| 24 | u32 | `m`: entries in the tile index |
| 28 | u32 | version of the way cells are worked out (now 6); a file with another one is built again |
| 32 | `m` * 20 bytes | per tile file: i32 ix, i32 iy, u64 stamp (file time in ns since 1970 XOR the file size turned left by 48 bits), u32 flags (1: read; 0: could not be read, tried again when the file changes) |
| then | 8 bytes * `(w*8) * (h*8)` | cells, row by row from the south: index `j * (w*8) + i` covers `x = ix0*128 + i*16` to 16 m further east, the same for y. Each: f32 height (world z; NaN: no ground or no tile), u32 look: bytes red, green, blue (0 to 255) and kind (0 none, 1 ground, 2 building, 3 plants, 4 water) |

For the scanned map (98 by 138 tiles) the file is about 6.8 MB. An editor
from before this format rewrites the file as `VMO1` and this one rewrites it
back, so running both builds one after the other reads all tiles each time.

**Trying it without the game.** Write made-up tiles into a folder of your
own, and point MapMaster Studio at that folder with the environment variable
`VODKAEDIT_MAP_DIR`. 3 by 3 tiles around a place (rolling ground, a few
blocks like buildings and one hole):

```
cd editor
cargo build --release
target\release\VodkaEdit.exe --fake-map %TEMP%\vodka-fake-map -461 1223.5 3.1
set VODKAEDIT_MAP_DIR=%TEMP%\vodka-fake-map
target\release\VodkaEdit.exe
```

A whole made-up map, 96 by 96 tiles (12.3 by 12.3 km, 9,216 files, about
180 MB) around the place: rolling land, mountains to the north-east, a flat
town with blocks like buildings to the south-east, the sea floor beyond a
coast to the south-west and a few small holes:

```
target\release\VodkaEdit.exe --fake-map %TEMP%\vodka-fake-world -461 1223.5 3.1 --tiles 96
target\release\VodkaEdit.exe --map-stats %TEMP%\vodka-fake-world
set VODKAEDIT_MAP_DIR=%TEMP%\vodka-fake-world
target\release\VodkaEdit.exe
```

`--map-stats` prints how many tiles there are, the box they cover, how long
building the overview took (`--fresh`: from nothing, without the saved
`overview.vmo`) and its size, and the size and build time of the detailed
tile meshes for a sample of tiles. Measured on the scanned map (9,787 tiles,
warm disk cache): all tiles read and the overview built in 1.1 s (0.12 s on
the next run from `overview.vmo`), 784 by 1104 cells, 63 meshes with 837,769
vertices and 1,029,201 triangles, about 47 MB for the overview in memory,
66 to 78 MB peak for the whole run. A detailed tile takes about 0.8 to 1 ms
to work out and mesh, with about 6,100 vertices and 9,200 triangles on
average (the old smooth mesh: 0.19 ms, 4,185 and 8,112).

(In PowerShell: `$env:VODKAEDIT_MAP_DIR = "$env:TEMP\vodka-fake-map"`.)
`x y z` is the position of the place you want to look at, copied from its
premises file; the made-up ground is flat 1 m below it. Without `x y z` the
tiles go around the example yard at `-461, 1223.5, 3.1`. Then select that
place and switch to **3D**. `--fake-map` refuses to write into the real tile
folder. `VODKAEDIT_MAP_DIR` changes the folder the editor reads and the
folder **Scan this area** asks the mod to write to, so unset it before a real
scan.

## Checks

The editor lists these problems as you work:

- A missing name or id, a badly formed id, or the same id in two files.
- A price over $19,999 (the pocket limit).
- No position (`[0, 0, 0]`).
- No picture, a picture file that is missing or unreadable, or a picture that
  is not square.
- Props closer than 0.3 m to each other.
- A prop more than 60 m from the position.
- A model that is not in the library, or not tried in the game.
- A `house` or `apartment` without at least one `bed` prop and one `kitchen`
  prop. A full home needs a bed and the basics of a kitchen. The shipped
  library has no bed or kitchen models yet, so add tried ones to your own
  library.

## Limits (version 0)

- **The game's own models need the archive reader.** With it and the installed
  game, the 3D view shows the world around the open place, the props and the
  vehicles as the game has them, but surfaces the game tints are white (see
  `docs/KNOWN_LIMITATIONS.md`). Without it: boxes and the map scan's shapes.
- **A place's heading is stored and not used.** A prop's heading is applied
  by the mod (tried in the game on 13 December 2026, in one run).
- **Doors are planned and not used by the mod yet.** Whether doors can be
  opened is still being researched.
- **Vehicles are saved for later.** You can choose them among the game's own and
  photograph them; the mod does not deliver vehicles yet.
- **Untried models** (imported or added by hand) may not appear in the game.
  Try them in the game, then right-click them in the library and choose "Mark
  as tried in the game".
- The prop sizes on the plan are guesses.
- You can select one prop or door at a time.

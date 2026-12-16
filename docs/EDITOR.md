# MapMaster Studio: the premises editor

MapMaster Studio is a small desktop program for laying out the properties that VodkaShop sells in the game's Real Estate app. You work outside the game: pick a place, give it a name, a kind and a price, drop props from a library onto a plan, and save. Each property is one file that the mod reads the next time the game starts. No DLL has to be rebuilt.

This page says what state the editor is in, how to build it, and how to use it together with the game. Keys, file formats, the checks and the coordinate rules are in [editor/README.md](../editor/README.md).

## State (14 December 2026)

| What | State |
|---|---|
| Reading and writing the files, undo, the checks, the prop library, `live.json`, the live preview files, the map tiles and overview, the 3D scene, packages, the capability table and the mod folder search | 108 unit tests pass; the 3D view's own crate has 45 more |
| Changed on 14 December after the window was last worked in, and **not yet seen on screen**: packages of schema 2 under "Property packages", the "Capabilities" window, "Go to…", Alt + left drag (orbit), middle drag (pan), F on a selected prop, a dragged prop keeping its height when it does not stand on the ground | tested as far as tests reach: the camera, key and drag rules in unit tests, packages through `tools\test-property.ps1` |
| The window | **worked in on 14 December 2026**, driven by a script with the real mouse and keys and photographed at each step: the 3D view with the whole map, "Top view" with W/S, "Go to place", selecting a prop by a click, moving it with the arrow keys and turning it with R, dragging a prop along the ground, adding a prop from the library, "Template...", "Move place here" with a click on the map, "Save", the "Map" menu and its two scan buttons. A person has still not designed a place in it from start to end |
| A property made in the editor, bought in the game | **tried in the game** (13 December): two files written with `--template` were listed in Real Estate, one was bought, furnished, and furnished again after a restart |
| Live preview | **tried from the editor's window with the game running** (14 December): the switch put 7 props up in the game, a move and a turn in the editor arrived in the game, "Go there" moved the player, switching it off took the props down. Seen once |
| The player's live position | the editor showed "Game: player at ..." while the game ran and "Game: not running" after it closed (14 December) |
| The game's map in the 3D view | **the whole map is there as a shape** (14 December): the mod measured 9,762 tiles of 128 m in the running game and the editor shows them: ground, buildings as blocks, the sea. Around the open place the game's own models and textures stand in its stead (15 December; seen off screen only) |

Treat the first session with the window as a test: if something does not work, the files are plain JSON and can be fixed by hand.

To install a release instead of building, see [INSTALL.md](INSTALL.md).

## Build

You need Rust (stable). The editor is not part of `tools\build.ps1`.

```
cd editor
cargo build --release
cargo test
```

The program is `editor\target\release\VodkaEdit.exe`, one file of about 12 MB. It draws with OpenGL and redraws only when something changes, so it stays light on a weak PC. It does not read anything of the game and does not need the game to be installed.

The editor is built from third-party Rust libraries (eframe/egui, serde, serde_json, rfd, image, dirs and what they depend on, 279 packages in `Cargo.lock`, all MIT or Apache-2.0 at the top level). A release lists them with their licences in `THIRD-PARTY.txt`. Under the project's rules they need a review before a built editor is handed to anyone else.

## Use it with the game

1. **Install the mod** (with the setup of a release, see [INSTALL.md](INSTALL.md), or `tools\install.ps1` from the source). The mod's folder is `mods\VodkaShop` beside `vodka.exe`; the install makes an empty `premises` folder in it.
2. **Start MapMaster Studio** and pick that folder as the mod folder. It is remembered in `%APPDATA%\VodkaEdit\settings.json`.
3. **New place**: from a template (Workshop yard, Pool lounge, Empty) or by duplicating one. Set the name, the kind (house, apartment, garage, workshop, lounge, shop, other), whether it is for sale, the price (at most $19,999: the game's pocket holds $20,000 and must hold more than the price), the area, and a square picture of your own.
4. **Where it is.** Start the game with the mod and walk to the spot. While the game runs, the mod writes the player's position to `live.json` twice a second and the editor shows it: "Set place to player's position" takes it over. Without the game, type the three numbers.
5. **Props.** Click a model in the library to add it, drag it on the plan, press R to turn it. The plan is in metres, north up. "Put at player's position" places the selected prop where the player stands in the game.
6. **Heights.** Props do not fall in the game: a prop stays at the height it is given. The editor shows "height above ground", where 0 means on the ground at the place's position. On a slope, props further away need a little more or less; this has to be looked at in the game.
7. **Check.** The list of problems is updated as you work. Errors (no position, a bad id, a price too high) should be fixed before saving; warnings are advice.
8. **Save** (Ctrl+S). The file goes to `mods\VodkaShop\premises\<name>.json`.
9. **Restart the game.** The mod reads the premises files only when the game starts. In `mods\VodkaShop\VodkaShop.log` look for `premises: N file(s) in ...: K loaded, M skipped`; a skipped file has a line of its own that says why. About three minutes after the game started, the property is at the end of the list in the Real Estate app. "Set Destination" takes you there, "Buy" takes the price from the pocket and puts up the props.

A property that is not for sale is not listed, unless the player already owns it.

## Keyboard, screen readers, and a picture for a report

The Studio tells screen readers the names of its buttons, switches and lists. Tab moves between them, the space bar presses. The 3D view and the plan can only be used with a mouse, and some fields have no name yet.

**F12** saves a picture of the Studio's window in `%APPDATA%\VodkaEdit\pictures`, to go with a report of a problem. It shows the Studio only, never the rest of the screen. Look at it before you send it: the path of your mod folder is in it.

## Without the window

```
VodkaEdit.exe --check <mod folder> > check.txt
VodkaEdit.exe --template "Workshop yard" <mod folder> > out.txt
```

`--check` loads everything the window would load, runs the checks, prints a summary and ends with code 0 when there are no errors. `--template` writes one of the templates as a new premises file. Both print only into a file or a pipe, because the program has no console of its own.

`--ui-check [picture folder]` uses the real interface on a made-up house without showing a window: it presses the buttons, looks at the result and ends with code 0 when everything did what it should. `--inspect-door` measures one door of a scene file (or of the made-up house, with `synthetic`); `--find-doors` measures every door-shaped object of one and lists its interiors, rooms and ways in.

In the window the same is under **"Doors and rooms"** above the 3D view: the interiors the game has around the place, and every door that is an object of its own, nearest first, with its size and what is behind it. Choosing a door puts the camera in front of it and shows the measurements, from where "Add to this property" makes it a door of the place. Choosing an interior puts the camera inside: blue lines are its rooms, green ones its ways in, yellow ones the openings between rooms.

**"Packages"** in the top bar is for the player's side: what is in the mod's folder, what the mod will do with it, and installing, switching off and on, updating, rolling back and removing. See [INSTALL.md](INSTALL.md#packages). The same without a window is `VodkaEdit.exe --packages`.

Packages and capabilities, also without a window:

```
VodkaEdit.exe --export <project folder> <id[,id...]> <file.mmgta> <creator>
VodkaEdit.exe --import <project folder> <file.mmgta>
VodkaEdit.exe --package info <file.mmgta>
VodkaEdit.exe --package install <mod folder> <file.mmgta>
VodkaEdit.exe --package list <mod folder>
VodkaEdit.exe --package disable|enable|remove <mod folder> <package id>
VodkaEdit.exe --capabilities [mod folder]
VodkaEdit.exe --import-model <project folder> <file.glb> [name] [--vehicle] [--scale N] [--turn deg]
VodkaEdit.exe --import-world <project folder> <file.glb> [name] [--at x,y,z] [--scale N] [--turn deg]
VodkaEdit.exe --fly-world <project folder> <world> [picture folder]
```

`--fly-world` flies over a world of one's own off screen and says how long the pictures took and how much memory.

`--export` writes the properties with their pictures and door plans as one package; `--package info` says what a package holds and whether the mod of this version would take it, and why not. `--import` unpacks a package into a project so that it can be edited: all of its properties or none. In the window the same is under "Property packages" on the left; "Capabilities" in the top bar shows what the mod can do. The format is described in [MODDING.md](MODDING.md).

Only models marked as tried can be exported. A door plan is exported and the mod ignores it for now; the export says so.

### Making a package and its next version

**Export...** under "Property packages" opens the window:

1. Tick the properties that belong in it. One package holds up to 16.
2. **Version**: numbers with dots. The mod takes only a higher one, so the window offers the next by itself and refuses one that went out already. The **ID** stays the same in every version.
3. **Needs these packages** and **Does not go with**: the arrow lists the packages of this project and those in the mod's folder. The mod refuses a package whose need is missing or too old, and says why.
4. **Write the file...**, then **Look at it in "Packages"** to put it into the mod's folder.

**Only these, as a change to ...** writes just the ticked properties for those who have the last version. It is put in through "Packages", which makes a whole package of both; the mod itself does not read a change. It cannot take a property away: that needs a whole version.

What went out is kept in `packages_made.json` in the project's folder. Without that file the window starts again at 1.0.0. `--export` on the command line always writes 1.0.0 and does not look at it.

## Several objects at once

| To do this | Do that |
|---|---|
| Choose several | Ctrl+click; Ctrl+A for all; in the plan, drag a frame starting on empty ground |
| Move or turn them | Drag an arrow, the square or the ring. Steps of 10 cm and 15°; Shift: 1 cm and 1° |
| Line them up | "Same x", "Same y", "Same height", "Same heading": like the first one chosen |
| Make a row or a curve | "Repeat": how many copies, and the step and turn from one to the next |
| Carry them elsewhere | Ctrl+C or Ctrl+X, open another property, Ctrl+V |

"Contents", at the bottom left, lists everything in the property. The box shows or hides an object, "Fix" keeps it from being clicked or moved, a double click goes there. Both last until the editor is closed.

Unsaved work is kept aside every 20 seconds. If the editor ends without saving, it offers the work when the folder is opened again. It is written to the property's file only when you save.

## Doors and what is behind them

This needs the world's own geometry, which loads around the open place by itself (see "The map"); the height map has no walls to measure.

1. Press "Inspect door" above the 3D view and click a door or a wall. Esc puts the tool away.
2. The result says what was clicked (a door of its own, a door that is part of the building, an open doorway, a window, a plain wall), its size, and what is behind it: a furnished or an empty room, only a shell, something in the way, or no data.
3. "Add to this property" stores the door and its measurements. Under "Doors" on the right you choose what you would like to do with it.

"No data" means the geometry there was not read. It does not mean that nothing is there. The plans are only stored for now: the mod has no proven way to open a door of the game.

"View" changes how the world is drawn: see-through, with wires, without walls, floors or ceilings, one storey only, or with the ground one can walk on in green. "Collision" there shows what is solid in the game, on top of what one sees or alone, for people, vehicles or bullets; the colours are explained in the menu. "also of objects" adds furniture, trees and the property's own props. It changes nothing in the property.

Things added, dropped or clicked into place stand on the game's own floors, shelves and roofs. With "One storey only" the roof is looked through, so a room can be furnished from above. They stand on the property's own props too: a lamp dropped on a table is on the table. "Put down" (or the End key) lets the selected prop down on whatever is under it, for example after a table was moved away. Its properties also say whether it is solid or one walks through it.

Props are drawn as the game's own models, at their true sizes, once the reader has got them from the installed game (a few seconds the first time). Until then, and for a model it does not find, you see a box of an approximate size; the library says which it is.

## Entrances that move the player

An entrance takes whoever stands in its circle to a spot inside, and back the same way. It is a move: no door opens, and nobody has seen it in the game yet.

1. On the right, open "Entrances" and press "Add an entrance".
2. Click where one stands to go in.
3. Fly to the room (W A S D, right mouse button) and click the floor where the player arrives. The player will look the way you look.

The circles, arrows and the line between them are in the 3D view. In the list: "Place" and a click puts a spot elsewhere, "Look" shows what the player sees from it, "Here" takes the player's place from the running game. "For" says who may go in; the way out is open to everyone. "The way out is elsewhere" gives it a circle of its own.

The editor refuses what the mod would refuse: both circles in one place, a way out more than 200 m from where the player arrives, more than 8 entrances. Undo takes back each step.

## Rooms

The library's category **rooms** has whole rooms of the game in one piece: floor, walls and ceiling, 6 m² and up, in pictures. They are solid and can be furnished like any other place. Finding them takes about half a minute the first time.

1. Look at the ground where the room should be and click its picture. "With a way in" leaves out those closed all round.
2. Its properties say how it stands. **Stands**: whether something of the world is in it, be it a wall or a bush. **Way in**: how wide the doorway is, how high over the ground, and whether something is before it.
3. **Find a clear spot** moves and turns it to the nearest place, up to 45 m away, where nothing is in it and one can walk in.
4. **Look inside** puts you in the doorway. Things added from there stand on the room's floor.

5. **Join to…** moves and turns it so that its doorway leads into another room of the property, or is behind a door you added with "Inspect door". Most rooms have one doorway; for more than two in a row take one with several. **Joined to** names the other side, and "Way in" warns when no doorway is left to come in by.

Behind a door of a building the properties also say whether the room sticks out of the building and whether the wall has an opening there. Many doors of the game are stuck on a closed wall. The mod cannot open a door or a wall yet.

A room stands 3 cm over the ground: with less, road markings show through its floor. It has no door and no light of its own, and none was tried in the running game. Such a model is marked "not tried in the game", so it does not go into a package until you have seen it appear, added it to your library with "Add model…" (its `0x` number as the name) and marked it as tried.

### A door that opens

Any object 0.3 to 10 m wide can be a door of your own: choose it and tick **Opens like a door**. The mod then turns it about its hinge when the player comes near, and back when they leave.

- **Hinge**: at the one end of the model or the other. The thick line in the view is the hinge, the arc is the way of the free edge, the outline is the open door, and the broken ring says from how far it opens.
- **Away from the player** opens it to either side, so that it never turns against who comes. Without it you choose the side.
- Offset and heading are those of the closed door.
- It has no lock, and while "Live preview" is on it is shown closed.

It is a door of your own room, not of the game's buildings: those stay as they are. The turning was tested without the game only; whether the moving door pushes or stops the player is not known.

### A room of your own size

"Build a room..." above the library puts walls, floor, ceiling and doorways together from models you choose, or straight stairs. Look at the ground where the room should start, open the window, choose the pieces and the numbers; the 3D view draws every piece before anything is added. "Build it" adds them as ordinary props, all chosen, so that they can be moved and turned together. One Undo takes the whole room away.

- On the **Plan** the room is drawn from above while the window is open. Drag a doorway along its wall or over to another one, or the whole room by its middle; the numbers follow.
- **Two rooms beside each other**: under "Walls there" leave out the wall of the second one where the first has its own, and move the room against it. Its floor then reaches under the shared wall, and a doorway of the first leads through.
- **Door** hangs a model in every doorway, hinged on the left of who comes in, or on the right; where two fit, a pair. The window says what stays open beside or over it. See "A door that opens" below.
- **Own shape** takes walls of any length and direction; it starts from the shape that was there. On the Plan drag a corner anywhere or a wall in or out, and double click one to give it a bay. The buttons do the same with numbers: "Out" and "In" move the wall whose number is set, "Bay" and "Niche" move its middle third. A step shorter than 20 cm goes away when the wall is let go. Doorways and windows stay where they are; one that would have no wall left stops the change, and the window says which.
- **Slanted and round walls**: "New corner" puts one into the middle of the wall whose number is set; drag it out. Near a line with the corners beside it a corner goes into that line, and one that is let go of between them is gone. "Cut the corner" takes off the corner where that wall ends, so many metres as "by" says; "Round the corner" makes an arc of short walls there, each about as long as a wall piece. The wall whose corner you dragged last is set already. A corner is 45° to 270° wide, seen from the room. Floor and ceiling pieces stay square and reach out under a slanted wall; the window says how far. Smaller ones reach less.
- **Windows**: "Add a window" makes an opening that begins "over the floor". The wall goes on under and over it. A wall piece as high as the room is put lower, so that its top is the window's lower edge; the rest of it is in the ground or in the wall below. "Window" chooses what stands in it, as many as fit.
- **Storeys** puts the same room on top of itself, up to ten times. The floor of one is the ceiling of the one below; "Ceiling" is for the top one. "Stairs between the storeys" needs a piece for the steps and leaves the floor open above them where one would knock one's head. Drag the stairs on the Plan; near a wall they go to it. With "Landing" the second half comes back beside the first, on the right of who goes up: shorter and twice as wide, and one gets off where one got on. A doorway is on one storey, a window on all of them, unless you change "storey".
- **Make plain pieces** (while neither walls nor floor are chosen) puts a wall, a floor, a step, a door and a window into the project's `models` folder and chooses them. The program makes them itself. The game does not have them, and "Checks" says so: they are for planning and for pictures here. Models you brought in can be pieces as well, with the same limit.
- For the game, choose models of the game. The library that comes with the editor has no walls, floors or doors of it. Add the names of models you know with "Add model...". If the editor does not find the model, you give the size of a piece yourself; it is kept in your library.
- The mod cannot scale objects. When a wall is not a whole number of pieces long, they overlap; a piece that is too long sticks out of the room, never into it. The window says so.
- "up" lifts the whole room: for a second storey of another shape, give the height of the first.
- **Closed corners**, on at first, takes the walls round the corners outside. Without it a notch as deep as the wall is thick stays there, which nobody sees from within, and a few objects are saved.
- A property holds at most 256 objects.
- Wall 1 is the front, then they are counted to the right and round. With a corner left out there are six. The Plan shows the numbers.

## Colours for white surfaces

Many walls, pieces of furniture and lamps are white because the game mixes their colour from data the editor cannot read. **View > Colour a surface...**, then click one, in the world or on a prop, and choose its colour. It goes to that part wherever the model stands, or to everything with the same texture. "As it was" takes it back; Esc ends it.

Your colours are kept for all projects on this computer, in `surface-colours.json` beside the editor's settings. They are for looking and for pictures taken here: the game shows its own, and no package carries them.

## A picture for the listing

Without a picture the phone app shows an empty tile. Look at the place in the 3D view and press **Take** beside "Picture": what is in the white frame (shown while you point at the button) becomes the picture, 512 x 512, without labels and outlines. "Choose..." takes a file of your own instead.

**Studio...** opens the photo studio for pictures of any size, up to 4096 x 4096:

- **Size and lens.** The white frame in the view is the picture. A small lens angle looks flat and far away, a large one close and wide.
- **Light.** Day, Morning, Evening, Overcast and Night set the sun, the shade and the sky; each can be changed. "One colour behind it" replaces the sky. The view shows all of it at once and gets its own light back when the window is closed.
- **Cut open as in the view** leaves out what "View" hides, such as a wall or the ceiling.
- **Take picture** saves one picture. **All round** saves a series: "around it" goes around the chosen prop, else the place; "on the spot" turns the camera where it is, and is chosen by itself under a ceiling. **Stop** keeps what is done.
- **Folder...** says where they go; at first it is `MapMaster` in your Pictures.
- **Use for the listing** takes the 512 x 512 picture of the property in this light.

- **Lamps** lets the lamps of the property shine: the models of "lighting" in the library and those with a name like it. You set how bright, how far and in what colour. The nearest 16 shine.

- **Shadows**, on at first: walls, ceilings, furniture and props stop the sun and the lamps, and corners are a little darker. A lamp's own shade lets its light through. What "View" hides, glass and decals cast none. The view shows shadows coarser than the picture. A graphics driver older than OpenGL 3 has none; the box is grey then and says so.

The studio is as you left it when the editor is opened again.

It is the light of the editor, not of the game: light does not come back from walls, and whether a lamp shines in the game is not known.

A taken picture shows the game's own models. It is for your own game, and an exported package leaves it out and says so; choose another picture for a package you share.

## A home needs a bed and a kitchen

For the kinds `house` and `apartment` the editor warns until the place has at least one prop of the category "bed" and one of the category "kitchen".

The shipped library has neither. It holds only the 18 models that somebody has seen appear in the game (workshop tools, a sofa, a coffee table, a lamp, a parasol and the like). Other model names can be added to your own library ("Add model…", or "Import names…" with one name per line). They are marked "not tried in the game" until you have seen them appear; then right-click the model and mark it as tried. Your library is kept in `%APPDATA%\VodkaEdit\props-user.json` and is not part of the repository.

A model name that the game does not know puts up nothing; the mod's log says which prop failed.

## Vehicles

The **Vehicles** tab has the vehicle of the open file in the middle, as the game's own model and in its true size, its fields on the right and all vehicles of the installed game in pictures at the bottom (seen off screen only so far).

- Click a picture to look at that vehicle: right mouse turns the view, W A S D moves, Alt and the left button go around it. **Use this vehicle** puts it into the file, or into a new one.
- The list can be narrowed to a kind. A whole model name that you know finds its vehicle; the game's files hold no names, so a chosen vehicle is written as `0x` and 16 digits.
- **Take picture** photographs the vehicle from the side you see, 512 x 512, and puts the picture into the file. It is made of the game's model: keep it for yourself, do not share it.
- **Paint** in the form gives the body a colour, and **Finish** how it throws light back: gloss, metallic, pearl, satin, matte or chrome. **Trim** colours grilles, handles and frames.
- **Wheels** and **Add a part** take models you brought in (see below). Wheels go where the vehicle has its own, in the size you set; a part goes where its file has it, or where you move it.
- **Your own**: a look with a name is a tuning. It says which vehicles it fits and what it costs, lies in `tuning\` of the project, and can be put on another vehicle. The mod uses none of this yet.
- The game's wheels are plain discs, trim and cabin have plain greys: [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) says why.

The first time takes a few seconds; the list and the pictures then come from the editor's cache. Without the game the tab works as before, with the fields only.

## Models, vehicles and worlds of your own

The Studio opens the open format glTF 2.0 (`.glb`, `.gltf`), which Blender and most other programs write and most sites with free models offer.

- **Import a model...** in the library: the window shows its size, its maker and the licence the file names, and lets you set the name, the scale and the front. The model is then in the library under "yours".
- **Import a vehicle...** among the vehicles: you say which of its materials are paint, trim and wheels; the rest stays as it is. It can then be painted and gets wheels and parts like any other.
- **Map > Which world > Import a world...** takes a whole town or island. It is cut into parts, and the 3D view loads what is near the camera as you fly. The line above the view says how many parts are there in full. "Full detail within" sets how far that reaches; the rest is simplified.
- A world is chosen under **Map > Which world**, where the game's world is too. "Look over it" puts the camera above its edge.

They are kept in `models\` and `worlds\` of the project, with their licences. They are for designing and for pictures: **the game does not have them**, and a package leaves them out. Before you share pictures or files, look at the licence of each.

## What the mod does not use yet

The editor stores these, and the mod ignores them for now:

- **The heading of a place.** Props are placed along the world axes; each prop has its own heading, which the mod applies.
- **Doors.** The editor keeps a list of doors with "locked" or not. No command of the game that opens or locks a door of the world is known by name.
- **Vehicles.** The vehicles screen saves files to `mods\VodkaShop\vehicles\`. The mod cannot hand over a vehicle yet, and has no place in the game's phone to sell one.
- **Looks and tunings** of vehicles.
- **Notes** and the **kind**. They are for people.

## The map

An empty grid is not enough to design a place, so the decision of 13 December 2026 (D-022 in [kb/rozhodnutia.md](kb/rozhodnutia.md)) went several ways at once. This is where each stands.

**The whole map as a shape, in the editor (works).** The mod measures the height of the ground and of the roofs in the running game, every 2 m, and writes it as tiles of 128 m to `%LOCALAPPDATA%\VodkaEdit\map` on the author's PC. The editor shows all of it in 3D: detailed near the camera, coarse far away, with the sea. On 14 December 2026 the whole map was measured in one run of 125 minutes: 9,762 tiles, 12.5 by 17.7 km. It is the shape only: ground, buildings and trees as blocks. There are no textures, no real models and no interiors. How it works and what the files look like: [MAP-SCAN.md](MAP-SCAN.md).

- "Map" > "Scan the whole map..." asks the game for it (the game cannot be played meanwhile; start the game again before you play). A second request skips what is already there, so on a full map it ends at once.
- "Map" > "Scan this area" measures 192 m around the place again.
- "Top view" looks straight down; W/S change the height; a click on the ground flies there.
- "Move place here", then a click on the ground: the place goes there, 1 m above the ground of the map.
- The tiles never go into the repository, a package or the mod's folder. A player does not need them: the mod builds a place into the game's own map from the place's file.

**The game as the 3D view (works).** With the game running and "Live preview" on, the editor sends the place being edited to the mod, which puts it up in the world at once: you walk around it in the game and move things in the editor. The two files that carry it are described in [LIVE-PREVIEW.md](LIVE-PREVIEW.md). A place saved in the editor is listed in Real Estate only after the game is started again: the mod reads the place files at its start.

**The game's own models and textures (works off screen).** When a place is open in the 3D view, the editor reads the buildings, roads, terrain and objects around it from the installed game and draws them where they are in the game. The line above the view says what is loaded, or why nothing is.

- The first time takes about a minute: the reader makes an index of the world. After that a new place takes a few seconds, and one seen before less.
- "Map" > "Load the world at the camera" loads the part where the camera is. "World within" sets how far, for the next part that is loaded.
- "Map" > "Load the world around the open place" switches it off; the height scan then stands in for the world.
- It needs the reader (`gamefiles-world`), a program of its own that is not in this repository. The editor looks for it in `editor/gamefiles/target/release`, beside itself, and where `VODKA_READER` points.
- What is missing and why: [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md). How the world is stored: [world-format.md](world-format.md).

The conditions for reading the game stay as decided:

- the game's folder is only read, never written;
- keys are taken at run time from the game's program on the owner's PC and are kept nowhere;
- nothing that comes out of the archives goes into the repository, a package or to other people;
- the reader is our own code written from public descriptions of the format; no third-party tool is run.

Placing any model that is already in the game, by name, works today. New car or object models put into the game do not: they would need rebuilt archives and a patch that switches off the game's check of them.

What the running game could still add (named by public sources, not tried here): a point chosen on the game's map sent to the editor, the real size of a prop, whether a point is inside a building. The research is in [research/editor-map-vehicles-doors.md](research/editor-map-vehicles-doors.md).

## Where the files are

| File | Who writes it | What |
|---|---|---|
| `mods\VodkaShop\premises\*.json` | the editor, or you by hand | one property each; read by the mod at every start |
| `mods\VodkaShop\vehicles\*.json` | the editor | vehicles, kept for later |
| `mods\VodkaShop\live.json` | the mod | the player's position while the game runs; removed when the game ends. `"live_position": false` in `shop.json` switches it off |
| `%APPDATA%\VodkaEdit\settings.json` | the editor | the mod folder it opened last, the Live preview switch, the detail radius of the map |
| `%LOCALAPPDATA%\VodkaEdit\map\*.vmt`, `overview.vmo` | the mod (tiles), the editor (overview) | the measured shape of the map; only on the author's PC |
| `mods\VodkaShop\preview.json`, `scan.json` | the editor | what the editor asks of the running game: the live preview and a map scan |
| `mods\VodkaShop\preview-state.json`, `scan-state.json` | the mod | its answers |
| `%APPDATA%\VodkaEdit\props-user.json` | the editor | your own prop library |
| `editor\data\props.json` | the repository | the shipped library, built into the program |

The file format is described in [MODDING.md](MODDING.md) (what the mod reads) and in [editor/README.md](../editor/README.md) (what the editor writes).

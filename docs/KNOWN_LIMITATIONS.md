# Known limitations

What the product does not do, or does in a way a user should know about. The per-capability list is [CAPABILITY_MATRIX.md](CAPABILITY_MATRIX.md); this page is the part a person should read.

## The world in the editor

- The game's own buildings, roads, terrain and objects are shown around the open place: 60 m by default, 250 m at most. Beyond that the 3D view shows the height field measured through the running game: roofs, not walls.
- It needs the archive reader, which is not part of this repository, and a build of the game that was validated. Without them the height field is all there is, and the editor says why.
- Surfaces whose colour comes from a tint palette are white: many walls, pieces of furniture, lamps. The palettes were not found ([world-format.md](world-format.md), "What is not known").
- The ground has its textures but not its relief, nor the tint the game gives its grass. Something grey that should not be is a surface whose texture is in no readable file.
- There are no normal maps, no grass, no light from lamps, and water is a plain colour. Windows often show black behind the glass.
- The collision of objects (furniture, doors, trees) is read too, but the heights measured in the running game say nothing about it: they were taken with a command that sees only the map. It was compared with what one sees instead. Round pieces are shown with eight sides.
- Placing goes by the game's collision where the world is loaded, elsewhere by the height field. On water, things go to the bottom.
- A dense region takes about 1.8 GB of memory at 60 m, and 4.9 GB at 100 m in the middle of the city.
- Props of a place are drawn as the game's own models when the game and the reader are there; a model that is not in `levels.rpf`, and every prop without the reader, is a box of an approximate size. Things stand on a prop only where its model has collision, and the game may still let them fall or push them: that was not tried.

## Doors, interiors, vehicles

- A door in the editor is a plan: a label, a place, a lock wish. It travels in a package. The mod does nothing with it and writes that into its report.
- "Doors and rooms" lists doors that are objects of their own. A door that is part of a wall's mesh is found only by clicking it with "Inspect door". Some listed objects are gates, cupboards or boards of the same shape.
- The interiors of the game are shown as the game describes them, without the furniture it switches on only at times. Garages, halls and shops that are part of a building are not in the list of interiors; their doors are in the list of doors.
- Rooms for new interiors are whole models of the game (59, of which 44 have a way in). The game has hardly any single walls, floors or ceilings to build with, so their sizes are what they are. None was put up in the running game: whether they load anywhere, how they are lit and whether it rains in them is unknown.
- A room behind a door of a building is a plan. Of 37 door-like objects looked at, none has both an opening in the wall and free space behind it inside the building.
- "Nothing of the world is in it" is said of what is loaded around the place. Cars, people and what the game adds only at times are not looked at.
- Nothing is known yet about opening the game's doors, about using its interiors while it runs, or about spawning and changing vehicles. "Unknown" means untried, not impossible.
- A vehicle in the editor is a draft and is never delivered.
- The vehicles screen shows all 328 vehicles of the game as their own models, with these gaps: the paint is one plain colour that you choose (how the game mixes its own is not known), trim and cabin have plain greys, the wheels are the plain discs of the coarse model (the detailed ones were not found), and no vehicle has a name (the files hold only hashes of names; one you know is recognised when you type it). Parts for tuning are read by nobody yet.
- The kinds in that list ("Coupes", "Boats") were given by hand after looking at the pictures. The game's own classes are not known.

## Commerce

- At most 16 properties of the mod are listed, and the app must have at least one listing of the game's own.
- The header "N Properties Available" keeps the game's number.
- A bought listing shows an empty price line, not "Owned".
- Nothing tells the player that a purchase went through or why it did not. The reason is in the mod's log.
- A price of $20,000 or more cannot be paid.
- "Set Destination" and "View on Map" move the player to the property.
- Ownership is kept by the mod under the save slot's name, outside the game's save. Loading an older save keeps the property and does not return the money.
- The new purchase order (written down first, money second) has run in tests only.

## Packages

- A package is read when the game starts. Adding, switching off or removing one takes effect at the next start.
- Objects already placed in a run stay until the game is restarted.
- The SHA-256 in a manifest shows damage and casual edits. It does not prove who made a package.
- A package states the builds of the game it was checked with. On another build the mod refuses it; a package that states none is taken with a note.
- One package holds at most 16 properties of at most 256 objects each; a file is at most 32 MiB.
- Only models marked "tried" in the creator's library can be exported, because a model the game does not have costs it a script task until restart.
- The editor's buttons for export and import were changed this cycle and have not been clicked by a person since.

- "Packages" in the Studio says what the mod of this version would do with each package, by the mod's own rules and its built-in capability table. What a run of the game really took is in the mod's report, shown beside it.

## Installing

- The programs are not signed, so Windows may warn about them. The SHA-256 of a release shows damage, not who made it.
- The game's build is told by the size of its program. The mod checks it again by its own id when it starts.
- The setup was tested in made-up folders, with a registry in a file. Nobody has installed a release on a real computer yet, and its window was only clicked off screen.
- The program that reads the game's archives is in no release. Without it the world in the editor is the height field and props are boxes.

## Editor

- One selection. No gizmos, copy/paste of several objects, or autosave.
- Orbit (Alt + left drag), pan (middle drag), "Go to…" and F on a selection were added on 14 December and have not been used by a person yet.
- Edits are written to the opened folder. If that is the installed mod's folder, they are live at the next start of the game.
- A dragged object follows the height field only when it stands on it. The height field is the roof, so a new object dropped onto a building lands on its roof; to put it inside, lower it (Shift + drag or the height field), after which drags keep that height.

## Safety of test runs

- There is no separate game profile yet. A run of the game uses the owner's save.
- The mod is built for one build of the game and stops on another. It does not check the layer's version.
- The DLL exports a developer console. A build for players must not.

## Not verified this cycle

No editor window was opened and the game was not run. Everything new carries at most INTEGRATION TESTED.

# Known limitations

What the product does not do, or does in a way a user should know about. The per-capability list is [CAPABILITY_MATRIX.md](CAPABILITY_MATRIX.md); this page is the part a person should read.

## The world in the editor

- The game's own buildings, roads, terrain and objects are shown around the open place: 60 m by default, 250 m at most. Beyond that the 3D view shows the height field measured through the running game: roofs, not walls.
- It needs the archive reader, which is not part of this repository, and a build of the game that was validated. Without them the height field is all there is, and the editor says why.
- Surfaces whose colour comes from a tint palette are white: many walls, pieces of furniture, lamps. One can give them a colour by hand ("View", "Colour a surface..."), which is a guess and not the game's. The small pictures in the library do not show it. The palettes were not found ([world-format.md](world-format.md), "What is not known").
- The ground has its textures but not its relief, nor the tint the game gives its grass. Something grey that should not be is a surface whose texture is in no readable file.
- The game's own surfaces have no normal maps and no roughness, though the 3D view can draw both: which slots of its materials hold them is not read. There is no grass and no light from lamps, and water is a plain colour. Windows often show black behind the glass.
- Only a world of one's own follows the camera. The game's is loaded one region at a time, by hand.
- The collision of objects (furniture, doors, trees) is read too, but the heights measured in the running game say nothing about it: they were taken with a command that sees only the map. It was compared with what one sees instead. Round pieces are shown with eight sides.
- Placing goes by the game's collision where the world is loaded, elsewhere by the height field. On water, things go to the bottom.
- A dense region takes about 1.8 GB of memory at 60 m, and 4.9 GB at 100 m in the middle of the city.
- Props of a place are drawn as the game's own models when the game and the reader are there; a model that is not in `levels.rpf`, and every prop without the reader, is a box of an approximate size. Things stand on a prop only where its model has collision, and the game may still let them fall or push them: that was not tried.

## Models, vehicles and worlds of one's own

- They are seen in the Studio only. The running game does not get them, and no package carries them: no way to bring one's own geometry into it is known.
- Read are `.glb` and `.gltf` of version 2.0, also packed with meshopt. Files packed with Draco, and textures in KTX2 (Basis Universal) or AVIF, are refused with the reason.
- Nothing moves: skeletons, animations and morph targets are left out. Every map of a surface has to use the same set of texture coordinates, else the map is left out and the window says so. Glass does not bend what is behind it.
- The licence shown is what the file names. A file that names none may still have one.
- A world is cut into parts of 64 m, and an object belongs to one part whole. Far away, parts are simplified and have no textures; something larger than a part stays in sight only as long as its part does.
- A world takes about as much space on the disk as its textures and triangles do unpacked: a town of 33 million triangles 1.3 GB.

## Doors, interiors, vehicles

- A door in the editor is a plan: a label, a place, a lock wish. It travels in a package. The mod does nothing with it and writes that into its report.
- "Doors and rooms" lists doors that are objects of their own. A door that is part of a wall's mesh is found only by clicking it with "Inspect door". Some listed objects are gates, cupboards or boards of the same shape.
- The interiors of the game are shown as the game describes them, without the furniture it switches on only at times. Garages, halls and shops that are part of a building are not in the list of interiors; their doors are in the list of doors.
- Rooms for new interiors are whole models of the game (59, of which 44 have a way in). The game has hardly any single walls, floors or ceilings to build with, so their sizes are what they are. None was put up in the running game: whether they load anywhere, how they are lit and whether it rains in them is unknown.
- A room of your own size is put together from models you choose. The library brings none for walls or floors, pieces are never scaled or cut, so a floor reaches out under slanted walls, a round wall is a row of straight pieces, and whether such a floor carries the player was not tried in the game.
- A door of one's own is an object that the mod turns about its hinge. It was tested with stand-ins for the game's commands, never in the game: whether it stops or pushes the player on its way, and whether it moves smoothly, is unknown. It has no lock and no sound. The library brings no door model. The live preview shows it closed.
- A doorway is moved on the plan only while the room is being planned. Once it is built, it is objects: take it back with Undo and build it again.
- A room behind a door of a building is a plan. Of 37 door-like objects looked at, none has both an opening in the wall and free space behind it inside the building.
- "Nothing of the world is in it" is said of what is loaded around the place. Cars, people and what the game adds only at times are not looked at.
- Nothing is known yet about opening the game's doors, about using its interiors while it runs, or about spawning and changing vehicles. "Unknown" means untried, not impossible.
- A transition moves the player from an entrance to a spot elsewhere and back. It is not an interior one walks into, and the door it stands for does not open.
- It was not tried in the game. Two things can go wrong there: the floor of a room made of objects may not carry the player (who is then put back and the entrance is closed for that run), and whether the player sits in a vehicle cannot be asked, so one that stops in an entrance is taken for a person.
- Entrances are drawn on the plan too, but made and moved in the 3D view only. Whether the floor where the player arrives is solid in the game is not known to it; it says when no object of the property is near.
- The photo studio's light is the editor's, not the game's: one sun and the 16 nearest lamps of the property. They cast shadows, but light does not come back from walls, so a room with little sun is as bright as "Shade" says; nothing further than 300 m has a shadow of the sun. Which lamps shine in the game is not known. A series "around it" does not look out for walls. Vehicles are photographed in their own screen, 512 x 512, without it.
- A vehicle in the editor is a draft and is never delivered.
- The vehicles screen shows all 328 vehicles of the game as their own models, with these gaps: the paint is one plain colour that you choose (how the game mixes its own is not known), trim and cabin have plain greys, the wheels are the plain discs of the coarse model (the detailed ones were not found), and no vehicle has a name (the files hold only hashes of names; one you know is recognised when you type it). Its own parts for tuning were not found. Wheels and parts come from models you bring in; without one, the place stays as the vehicle has it.
- A look (finish, trim, wheels, parts) and a tuning file are for the Studio. The mod can change no vehicle yet.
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

- With `package_live_reload` on, a package that is added, changed, switched off or removed takes effect within a few seconds, and never while a purchase is under way. Off: at the next start. Files in `premises\` are read at the start either way.
- A property that stays but gets a new picture shows it at the next start.
- With `prop_streaming` on, the objects of a property that is gone are taken away. Off: they stay until the game is restarted. An object the game will not delete after three tries stays too, and the log says so.
- The copy kept for a roll-back is the last one that worked. Older ones are not kept, and it goes when the player removes the package.
- What a package needs or excludes is written into its manifest by hand: the editor has no field for it.
- None of this was seen in the game yet ([IN_GAME_TEST_PLAN.md](IN_GAME_TEST_PLAN.md)).
- The SHA-256 in a manifest shows damage and casual edits. It does not prove who made a package.
- A package states the builds of the game it was checked with. On another build the mod refuses it; a package that states none is taken with a note.
- One package holds at most 16 properties of at most 256 objects each; a file is at most 32 MiB.
- Only models marked "tried" in the creator's library can be exported, because a model the game does not have costs it a script task until restart.
- The export window was used by a program only, in its real window; no person has used it. The Studio knows only versions that were written on this project (`packages_made.json`), not what was shared from elsewhere under the same ID.

- "Packages" in the Studio says what the mod of this version would do with each package, by the mod's own rules and its built-in capability table. What a run of the game really took is in the mod's report, shown beside it.

## Installing

- The programs are not signed, so Windows may warn about them. The SHA-256 of a release shows damage, not who made it.
- The game's build is told by the size of its program. The mod checks it again by its own id when it starts.
- The setup was tested in made-up folders, with a registry in a file. Nobody has installed a release on a real computer yet, and its real window was only used by a program.
- The 3D view and the plan cannot be used without a mouse, and some fields do not tell a screen reader their names.
- The program that reads the game's archives is in no release. Without it the world in the editor is the height field and props are boxes.

## Editor

- Objects cannot be scaled, because the mod cannot do it. Doors are chosen one at a time.
- Hidden and fixed objects are so only until the editor is closed.
- Selection of several objects, the handles, the clipboard and the recovery of unsaved work were tried with simulated input only; no person has used them yet.
- Orbit (Alt + left drag), pan (middle drag), "Go to…" and F on a selection were added on 14 December and have not been used by a person yet.
- Edits are written to the opened folder. If that is the installed mod's folder, they are live at the next start of the game.
- A dragged object follows the height field only when it stands on it. The height field is the roof, so a new object dropped onto a building lands on its roof; to put it inside, lower it (Shift + drag or the height field), after which drags keep that height.

## Safety of test runs

- There is no separate game profile yet. The layer names `LARP_DATA_DIR` for one; it was never tried. `tools\session-prepare.ps1` prepares it, locks the primary save and refuses when it cannot prove that the save is out of reach. It was tested on made-up folders only.
- The mod is built for one build of the game and stops on another. It does not check the layer's version.
- The DLL built by `tools\build.ps1` and `tools\package.ps1` exports a developer console that can buy things. The one in a release (`tools\release.ps1`) does not.

## Not verified

No editor window was opened and the game was not run. Everything new carries at most INTEGRATION TESTED.

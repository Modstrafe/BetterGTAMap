# Known limitations

What the product does not do, or does in a way a user should know about. The per-capability list is [CAPABILITY_MATRIX.md](CAPABILITY_MATRIX.md); this page is the part a person should read.

## The world in the editor is not the game's world

- The 3D view shows a height field measured through the running game: the top surface of whatever is there. Roofs, not walls. Nothing under a roof. It is labelled approximate in the editor.
- Objects are drawn as boxes of an approximate size, not as their models.
- There is no way to look behind a door or wall, because there is no data behind it. The cut plane only removes what is drawn.
- Real geometry, textures, collision and placements need the game's archives. Reading them is blocked (see [ENGINEERING_AUDIT.md](ENGINEERING_AUDIT.md), "Blockers").

## Doors, interiors, vehicles

- A door in the editor is a plan: a label, a place, a lock wish. It travels in a package. The mod does nothing with it and writes that into its report.
- Nothing is known yet about opening the game's doors, about its interiors, or about spawning and changing vehicles. "Unknown" means untried, not impossible.
- A vehicle in the editor is a draft and is never delivered.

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

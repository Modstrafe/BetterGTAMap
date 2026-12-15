Slovak version (slovensky): [README.sk.md](README.sk.md)

# MapMaster GTA

**MapMaster GTA** is a standalone world, interior, door, vehicle, photography and
commerce editor for GTA VI, built on the VODKA runtime as its integration
adapter. Product parts: **MapMaster Studio** (editor), **MapMaster Runtime**,
**MapMaster SDK**; creator packages use the `.mmgta` format (extending the
existing `.vodka` schema, which stays supported).

Status is tracked in a machine-readable registry and an auto-generated
dashboard — never hand-set percentages:

- Registry: [docs/requirements.json](docs/requirements.json) · metrics, milestones, compatibility in the same folder
- Dashboard: [dashboard/index.html](dashboard/index.html) — run `node dashboard/generate.js` to regenerate

<!-- STATUS:AUTO (generated from docs/requirements.json — do not edit by hand) -->
**Progress (2026-12-14):** implementation **64.1%**, verified completion **40.9%**, across 45 requirements, 5 open blockers. 204 automated tests passing.

![Progress by module](dashboard/progress.svg)

Highest-priority open work: REND-02 (partial) · WORLD-02 (partial) · ARCH-03 (not implemented) · MAT-03 (partial) · MAT-04 (not started) · REND-03 (partial).
<!-- /STATUS:AUTO -->

Nothing above is claimed "verified in game" unless the registry says so. Protected
game archives, keys and personal data are never committed, released, logged or
backed up to unauthorized locations.

<!-- CONTRIB:AUTO (generated from docs/requirements.json + docs/issue-map.json — do not edit by hand) -->
## Help Build MapMaster GTA

**27** open tasks · **17** contributor-ready without GTA VI. Jump in:

- 🟢 [Good first issues](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22good%20first%20issue%22) · [Contributor-ready](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22contributor-ready%22)
- 🙌 [Help wanted](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22help%20wanted%22) · [Available tasks](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22status%3Aavailable%22)
- 🧪 [Research tasks](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22research%22) · [No game required](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22environment%3Ano-game-required%22)
- ⛔ [Active blockers](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22status%3Ablocked%22)
- 📋 [Project board](https://github.com/users/SamoM225/projects/1) — backlog, milestones, blockers, active development
- 📖 [Contributor guide](docs/CONTRIBUTOR_GUIDE.md) · [Development setup](docs/GETTING_STARTED.md) · [Roadmap](ROADMAP.md) · [All issues](https://github.com/SamoM225/map_masterGTA/issues)

### Contributor tasks

| Task | Module | Difficulty | Priority | Game required | Status | Issue |
|------|--------|-----------|----------|---------------|--------|-------|
| REND-02 — GPU rendering in MapMaster Studio viewport | rendering | advanced | critical | no | in progress | [#6](https://github.com/SamoM225/map_masterGTA/issues/6) |
| WORLD-02 — Authentic world region reconstruction | world | expert | critical | yes | in progress | [#8](https://github.com/SamoM225/map_masterGTA/issues/8) |
| ARCH-03 — Per-file AES resource decryption | archive | expert | high | yes | blocked | [#1](https://github.com/SamoM225/map_masterGTA/issues/1) |
| COMM-01 — Native Real Estate integration (listings, purchase, ownership) | commerce | intermediate | high | no | in progress | [#20](https://github.com/SamoM225/map_masterGTA/issues/20) |
| COMM-02 — Purchase persistence / ownership after restart | commerce | intermediate | high | no | blocked | [#21](https://github.com/SamoM225/map_masterGTA/issues/21) |
| DOOR-01 — Door discovery + capability classification | doors | advanced | high | no | available | [#13](https://github.com/SamoM225/map_masterGTA/issues/13) |
| DOOR-02 — Functional door unlocking (real player accessibility) | doors | advanced | high | no | available | [#14](https://github.com/SamoM225/map_masterGTA/issues/14) |
| INSP-01 — Free camera, X-ray/wireframe/clipping/isolation/cross-section | inspector | intermediate | high | no | in progress | [#10](https://github.com/SamoM225/map_masterGTA/issues/10) |
| INSP-02 — Hidden interior discovery + space classification | inspector | intermediate | high | no | in progress | [#11](https://github.com/SamoM225/map_masterGTA/issues/11) |
| INT-01 — Existing interior unlock without geometry change | interiors | advanced | high | no | available | [#15](https://github.com/SamoM225/map_masterGTA/issues/15) |
| MAT-03 — Shader->material association, multiple materials per model | material | advanced | high | yes | blocked | [#4](https://github.com/SamoM225/map_masterGTA/issues/4) |
| MAT-04 — Normal maps, transparency, material properties | material | advanced | high | yes | available | [#5](https://github.com/SamoM225/map_masterGTA/issues/5) |
| PKG-01 — .mmgta package format (manifest, 3-layer, export/import/validate) | packages | intermediate | high | no | blocked | [#23](https://github.com/SamoM225/map_masterGTA/issues/23) |
| PROD-02 — Independence from game install path + build (auto-discovery, adapters) | product | beginner | high | no | in progress | [#25](https://github.com/SamoM225/map_masterGTA/issues/25) |
| REND-03 — Offscreen/headless render for automated verification | rendering | advanced | high | no | in progress | [#7](https://github.com/SamoM225/map_masterGTA/issues/7) |
| WORLD-03 — World streaming, spatial partitioning, LOD, instancing, culling | world | expert | high | yes | in progress | [#9](https://github.com/SamoM225/map_masterGTA/issues/9) |
| GEOM-03 — Other model carriers (.zdd/.zft/.zvert) | geometry | advanced | medium | yes | available | [#2](https://github.com/SamoM225/map_masterGTA/issues/2) |
| INFRA-02 — GitHub repo map_masterGTA + CI/CD + releases | infra | intermediate | medium | no | blocked | [#27](https://github.com/SamoM225/map_masterGTA/issues/27) |
| INSP-03 — Collision visualization | inspector | intermediate | medium | no | in progress | [#12](https://github.com/SamoM225/map_masterGTA/issues/12) |
| INT-02 — Custom interior construction (rooms/floors/props/collision) | interiors | advanced | medium | no | in progress | [#16](https://github.com/SamoM225/map_masterGTA/issues/16) |
| PHOTO-01 — Integrated photography studio (offscreen + game renderer) | photography | intermediate | medium | no | in progress | [#19](https://github.com/SamoM225/map_masterGTA/issues/19) |
| PROD-01 — MapMaster GTA product identity (naming, independent product layer) | product | beginner | medium | no | in progress | [#24](https://github.com/SamoM225/map_masterGTA/issues/24) |
| PROD-03 — Multi-build compatibility profiles + capability manifests | product | beginner | medium | no | in progress | [#26](https://github.com/SamoM225/map_masterGTA/issues/26) |
| VEH-01 — Authentic vehicle rendering + browser | vehicles | intermediate | medium | no | available | [#17](https://github.com/SamoM225/map_masterGTA/issues/17) |
| VEH-02 — Supported vehicle customization (verified in game) | vehicles | intermediate | medium | no | available | [#18](https://github.com/SamoM225/map_masterGTA/issues/18) |
| COMM-03 — Native tuning marketplace via in-game smartphone | commerce | intermediate | low | no | available | [#22](https://github.com/SamoM225/map_masterGTA/issues/22) |
| TEX-05 — Smaller mip levels + volume/array textures | texture | advanced | low | yes | available | [#3](https://github.com/SamoM225/map_masterGTA/issues/3) |

_Derived from the requirements registry; issues created by `tools/github-sync.mjs`._
<!-- /CONTRIB:AUTO -->

---

# VODKA Mods

Mods for the single-player game run through VODKA (or larp). Each mod is one DLL that the layer loads from its `mods` folder. Neither VODKA nor the game's files are modified.

The first mod is **VodkaShop**. It sells properties inside the game's own phone: its listings appear in the game's phone app "Real Estate", after the game's own listings, and are bought with the game's own "Buy" option and the player's cash. After the purchase the property is fitted out with props (tools, furniture) at its place in the world, and it stays the player's after a restart. The mod has no phone, window or key of its own in the game.

## Status

Read this first: **only properties work.** Vehicles, the jeweller and the other example shops in `catalog.json` are not shown in the game and cannot be bought yet.

State on 13 December 2026, VODKA 0.6.3, game build `b99f876b74d4a77f`:

| What | Status |
|---|---|
| The DLL loads; the mod shows nothing of its own on screen (no window, prompt or key) | verified in the game |
| The mod's listings in Real Estate, with their own pictures, names, prices and places | verified in the game |
| Buy: paid from the pocket cash, ownership record written, props put up | verified in the game |
| The props of owned properties put up again after a game restart | verified in the game |
| "Set Destination" takes the player to the property ("View on Map" runs the same code) | verified in the game |
| Buy refused when the pocket does not hold more than the price | tested without the game only |
| Premises files (`premises\*.json`) and `live.json` | tested without the game only |
| Save folders copied aside when the game starts, before the mod can change anything | tested without the game only |
| Which save is loaded | **not detected** - the slot is a name in `shop.json` |
| Vehicles, jewellery, other shops | not yet |
| The premises editor VodkaEdit | see [docs/EDITOR.md](docs/EDITOR.md) |

Known gaps:

- The app's header ("7 Properties Available") does not count the mod's listings.
- The second line under a listing's name shows the game's own text ("1 Parking Spot"), not the mod's.
- An owned listing shows an empty price line instead of "Owned".
- Developers only: when the mod is swapped for a new build while the game runs, the props placed by the older load stay until the game is restarted.

What comes next, in order, is in [docs/kb/dalsie-kroky.md](docs/kb/dalsie-kroky.md) (Slovak; an English index of the knowledge base is [docs/kb/README.en.md](docs/kb/README.en.md)).

## Features

- The mod's properties are listed in the game's Real Estate app, after the game's own listings: each with its own picture, name, price and place. Up to 16 listings.
- Selecting one opens the game's own sheet: "Buy ($4,500)", "Set Destination", "View on Map".
- "Set Destination" and "View on Map" take the player straight to the property, owned or not, so a property can be looked at before it is bought.
- Buying is paid from the pocket cash. Ownership goes to the mod's own file, one per save slot, never to the game's save.
- An owned property gets its props (tools, furniture) at its place; the mod puts them up again at every game start.
- A new property is an entry in `catalog.json` or a file of its own in `premises\`: no new DLL. The premises editor VodkaEdit (`editor\`) writes such files.
- One DLL per mod, C++20, no third-party libraries, the runtime linked in.
- An SDK (`sdk/`) and a template mod (`mods/hello/`) for further mods.

## Requirements

To play:

- your own copy of the game, run through VODKA (verified with 0.6.3) or larp;
- game build 1.0.2.1 (`b99f876b74d4a77f`). The mod knows only this build; with any other build it leaves the Real Estate app and the world alone and says so in its log.

To build:

- Windows and PowerShell;
- CMake (3.20 or newer) and Ninja on `PATH`;
- one compiler: Visual Studio or its Build Tools with the C++ workload (recommended), or MinGW-w64;
- Rust, only for the premises editor (see [docs/EDITOR.md](docs/EDITOR.md)).

## Install

There are no published packages: publishing and the licence are not decided yet (see the ground rules below), so build the mods yourself.

Work on a working copy of the VODKA folder, not on the original installation. Do not accept the launcher's updates: a mod is tied to one build of the game.

Every time the game starts, before the mod does anything else, it copies the save folders (`%APPDATA%\app.skuza.vodka\data` for VODKA, `%LOCALAPPDATA%\larp\data` for larp) to `mods\VodkaShop\backups\<time>\` and keeps the last 5 copies. The log line `save backup: 1 save folder(s) copied to ...` says that it happened. This copy has been tested without the game only, so before your first purchase look for that line, or copy the folders aside yourself.

1. Close the game and the launcher.
2. Copy `build\HelloVodka.dll` into `mods\` beside `vodka.exe` (create the folder if it is not there). Start the game and look at `mods\HelloVodka\HelloVodka.log`: it should hold the lines `loaded`, `title found` and `pattern scan`.
3. Only then add VodkaShop: `build\VodkaShop.dll` into `mods\`, and the contents of `mods\shop\data\` into `mods\VodkaShop\`.
4. In the game: load a save and wait about three minutes after the game started. Take out the phone (arrow up), open Real Estate and scroll down to the mod's listings at the end. The log is `mods\VodkaShop\VodkaShop.log`.

`tools\install.ps1` copies both mods and VodkaShop's data in one go, with the game closed; it takes `mods\` to be in the folder above the repository unless `-Mods` says otherwise. It replaces `shop.json`, `catalog.json`, `theme.json`, the pictures and the build files with the repository's, and leaves what the mod wrote (saves, backups, logs) and the `premises\` folder alone. The environment variable `LARP_NO_MODS=1` switches all mods off. To remove VodkaShop, delete `mods\VodkaShop.dll` and the folder `mods\VodkaShop`.

## Buying a property

1. Start the game and load a save. The mod waits until the game has finished loading and then attaches; that takes about 2.5 to 3 minutes from the start of the game. Until then Real Estate shows only the game's own listings. The line `estate: ready` in `mods\VodkaShop\VodkaShop.log` says the mod is ready. If Real Estate was open at that moment, close it and open it again.
2. Take out the phone (arrow up) and open Real Estate (its screen is titled Vice City Real Estate). Scroll down past the game's own listings: the mod's listings come last.
3. Select a listing (Space). The game's sheet opens: "Buy ($4,500)", "Set Destination", "View on Map".
4. "Set Destination" or "View on Map" takes you straight to the property. This works before and after buying; use it to look at a place first.
5. "Buy" takes the price from the cash in your pocket (on the HUD the amount shown under the bank balance), not from the bank. The pocket must hold **more** than the price: at least $1 stays in it. The game keeps at most $20,000 in the pocket, so a property cannot cost more than $19,999. When the pocket does not hold enough, the purchase is refused and the log says why.
6. After the purchase the listing has no price and no "Buy" option any more, the ownership is written to `mods\VodkaShop\saves\<slot>.json`, and the property's props are put up at its place.

The game's save does not keep the props: the mod puts them up again at every game start, for every property that is owned. The money is different: the mod takes it through the game's own function, so the game's autosave then saves the lower amount. The mod itself never writes the game's save files.

Two premises ship with the mod, in Bayside by the first safehouse:

| Listing | Price | Props |
|---|---|---|
| Bayside Workshop Yard | $4,500 | shelves with tyres, workbench, tool chests, compressor, work light, jack, engine hoist, barrel, cones |
| Bayside Pool Lounge | $8,500 | sofa, coffee table, floor lamp, speaker, cooler, parasol, lounger |

## Controls

The mod has no keys of its own. Everything is done with the game's own phone keys:

| Key | What it does |
|---|---|
| Arrow up | take out the phone |
| Arrows | move |
| Space | select |
| Ctrl | back |

## Settings: `shop.json`

The settings are in `mods\VodkaShop\shop.json`; the mod reads it at every game start. What a player may care about:

- `"slot"`: the name of the ownership record, `saves\<slot>.json`. The mod cannot tell which save is loaded, so a different name keeps the purchases of another save apart.
- `"buy_without_money"`: what happens when the money cannot be read at all. `true` (shipped) records the purchase without charging and says so in the log; `false` refuses it.
- `"live_position"`: writes `live.json` in the mod's folder with the player's position, for the premises editor. `false` switches it off.
- `"save_backup"`: the save folders are copied to `mods\VodkaShop\backups\` every time the game starts, before anything is changed (the last 5 copies are kept). `"enabled": false` switches the copy off.

The settings `"keys"`, `"pad"` and `"game_phone"` of older versions do nothing in the game any more. `"language"` and `theme.json` are used only by the developers' test program.

## Adding properties

A property is either an entry with `"type": "property"` in `catalog.json` (the comments at its top say what each field does), or a file of its own in `mods\VodkaShop\premises\<id>.json`, which needs no change to `catalog.json` or the DLL. Such a file can be written by hand or with the premises editor **VodkaEdit**, a small desktop program in the repository folder `editor\`, built with Rust. How to build and use it: [docs/EDITOR.md](docs/EDITOR.md).

A premises file, by hand:

```jsonc
{
  "format": 1,
  "id": "prop.my_garage",           // letters, digits, '.', '_' and '-'; not used anywhere else
  "name": "My Garage",
  "price": 6000,                    // at most 19999, see "Buying a property"
  "place": "Bayside",               // the second line of the listing
  "picture": "my-garage.png",       // a PNG beside this file, shown 512 x 512
  "position": [-461.0, 1223.5, 3.1], // copied from live.json while standing there
  "props": [
    { "model": "prop_am_workbench_metal_01a", "offset": [0.7, 6.5, -1.1] }
  ]
}
```

`"position"` is where "Set Destination" puts the player, and the props are placed from it. The easiest way to get it: stand at the place in the game and copy `"position"` from `mods\VodkaShop\live.json`. The offsets are in metres along the world's axes. A prop stays at the height it is given, so its `z` offset is about -1 (the position is where a standing player's middle is). The mod reads the files at every game start; a file it cannot use is skipped and the log says why. At most 16 listings are shown in all. Use only your own pictures: no files of the game and nothing cut from them.

## What is in the repository

```
sdk/                 the library every mod shares (C++20, no third-party libraries)
  include/vmod/      log, JSON, finding the game, byte patterns, calls, hooks, procs, natives,
                     the world (position, props, money), pictures, input, the test program's phone
mods/hello/          HelloVodka - the smallest mod, the template for a new one
mods/probe/          VodkaProbe - the team's tool for mapping the game (not part of any package);
                     it can also record: a key in the game saves the memory, the analysis runs without the game
mods/lab/            TileLab, WorldLab - developers' experiments in the game (never in a package)
mods/shop/           VodkaShop
  src/               catalog, premises files, ownership record, purchase, the Real Estate app,
                     props and teleport, live.json, the DLL
  data/              what the player gets: shop.json, catalog.json, theme.json, images/, builds/<build>.json
editor/              VodkaEdit - the premises editor (Rust); see docs/EDITOR.md
tests/               tests without the game: unit tests, a fake game, a fake launcher
tools/               build.ps1, test.ps1, package.ps1, install.ps1 (a build into mods\ beside vodka.exe),
                     reload.ps1 (a new build of a mod while the game runs, for developers),
                     peek.ps1 (the game's bytes from its file), probe.ps1 (commands to the probe in the running game),
                     snap.ps1 (the same commands over a recording, without the game),
                     game.ps1 (starts, drives and closes the game with nobody at the keyboard)
docs/                MODDING.md, DEVELOPMENT.md, EDITOR.md; img/ holds pictures drawn by the tests
docs/kb/             the knowledge base (Slovak): findings, function map, file formats, decisions,
                     dead ends, procedures, next steps; README.en.md is its English index
```

## Build and test

```powershell
tools\build.ps1                    # MSVC, output in build\
tools\build.ps1 -Compiler mingw    # MinGW, output in build-mingw\
tools\test.ps1                     # every test that needs no game
tools\test.ps1 -BuildDir build-mingw
```

The build meant for sharing is the MSVC one: `VodkaShop.dll` carries its runtime and needs only libraries that are part of Windows.

`tools\test.ps1` runs the unit tests and then a fake launcher (`vmod_host`). It loads the mods from a folder the way VODKA does, maps a fake game (`tests/fake_title`) under the name the real one has, and plays a whole scenario:

1. a first session: reading the money, buying, an item that is too expensive, a model that does not load;
2. a second session over the same folder: what was bought is still owned;
3. the data that ships, for a build in which nothing is found yet: nothing is sold, the game is left untouched;
4. the probe, and a mod that is stopped, unloaded and loaded again while the "game" runs.

It also checks that the save was copied aside first and that the original did not change. Some checks show small windows for a few seconds; they are left out while the game runs. A passing run ends with `All tests passed.`

The tests check the mod, not the game. Whether the mod fits the real game only the game can show.

`tools\package.ps1` runs the tests and then writes `dist\VodkaShop-<version>.zip`, `dist\HelloVodka-<version>.zip` and `dist\SHA256SUMS.txt`. It refuses a package that holds anything but the DLL, text, JSON and pictures, and a DLL that needs a library outside Windows.

## How it works

The layer loads every `.dll` that lies directly in its `mods` folder before the game starts; it offers mods no API. The game itself is an ordinary module in the layer's process, named `larp-image-<build>.dll`, where `<build>` is 16 hex digits that identify the build of the game. A mod only starts a thread of its own in `DllMain` and waits for that module.

For build `b99f876b74d4a77f` VodkaShop then checks the bytes of the game's code it is about to use and hooks the Real Estate app: when the game fills the app's list, the mod adds its own listings, with its own pictures and texts, and it answers "Buy", "Set Destination" and "View on Map" on them. The addresses for this are in the DLL, so a new build of the game needs a new DLL. A second hook runs the game's script commands for the mod, while a game script runs: the player's position, the teleport, and putting up props. Money is taken through the game's own function for taking an item from the inventory; nothing is written into the game's memory directly. Ownership is kept in the mod's own `saves\<slot>.json`, never in the game's save.

The older path stays in the code: `builds\<build>.json` describes addresses and "procs" (short lists of steps such as "load the model, wait, create the car") for vehicles and other goods; for the current build it has none. The mod's own phone-like window exists only for the developers' test program; players never see it.

## Ground rules: safety and legal

- Single-player only. No online features, no getting around protections.
- VODKA is not modified. A mod is a DLL in the `mods` folder.
- No game files in the repository or in a package: not the files, not parts of them, not memory dumps or recordings, not pictures cut from the game.
- Own assets only: own code, own pictures, own notes.
- No third-party tool, mod or DLL is run or added without a security review.
- The original copy of the game is read-only. Saves are copied aside before anything touches the game (the mod does it at every start: see [Install](#install)). The mod changes game state (it takes pocket money and places objects in the world), but it does not write the game's save files.
- **The licence is undecided.** There is no `LICENSE` file, on purpose: the licence and publishing the mod are the project lead's decision (knowledge base, D-011). Until then no package is to be published outside the team.

## Where to go next

- [CONTRIBUTING.md](CONTRIBUTING.md) - set up, build, test, package, the conventions and the evidence rules.
- [docs/EDITOR.md](docs/EDITOR.md) - the premises editor VodkaEdit.
- [docs/MODDING.md](docs/MODDING.md) - shops and items in `catalog.json`, pictures, the build file, a new mod. Its parts on the mod's own phone, its keys and `theme.json` describe the developers' test program, not the game.
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) - mapping the game: the probe, memory recordings, running the game unattended.
- [docs/kb/README.en.md](docs/kb/README.en.md) - an English index of the knowledge base (the Slovak files are the source of truth).
- [README.sk.md](README.sk.md) - the same in Slovak.

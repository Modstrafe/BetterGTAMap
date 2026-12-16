# MapMaster GTA

**MapMaster GTA** is a world, interior, door, vehicle and property editor for GTA VI, made of a desktop editor (Studio), a mod that brings the places into the game (Runtime) and a library for further mods (SDK).

[![CI](https://github.com/SamoM225/map_masterGTA/actions/workflows/ci.yml/badge.svg)](https://github.com/SamoM225/map_masterGTA/actions/workflows/ci.yml) · [Slovensky](README.sk.md)

<!-- STATUS:AUTO (generated from docs/requirements.json — do not edit by hand) -->
| Implemented | Verified | Requirements | Open blockers | Automated tests |
|:---:|:---:|:---:|:---:|:---:|
| **85%** | **60.7%** | 51 | 8 | 489 (Rust) |

State of 2026-12-16. "Verified" counts only what was shown to work, and weighs a unit test less than the editor or the game. Both numbers are [computed from the registry](docs/requirements.json), never typed in.

![Progress over time: implementation 85%, verified completion 60.7%](dashboard/history.svg)

![Progress by module](dashboard/progress.svg)

### Milestone

**Next:** A discovered door unlocked with real player accessibility. Most important open work: ARCH-03 (not implemented) · MAT-04 (partial) · REND-03 (partial) · WORLD-03 (partial) · DOOR-02 (not started) · INT-01 (not started).

### Breakthroughs

- **2026-12-16** A whole town follows the camera: 4 x 4 km and 33 million triangles of one's own in three levels of detail, flown over at 10 ms a picture
- **2026-12-16** Models, vehicles and worlds in the open glTF format open in the Studio with all their materials, and a vehicle gets real wheels and parts
- **2026-12-16** Several objects at once: handles in the 3D view, clipboard, rows and curves, and unsaved work that survives a crash
- **2026-12-16** Whole rooms of the game can be put into the world, checked for a clear spot, entered and furnished
- **2026-12-15** The ground has all its textures: grass, soil, sand and paving, mixed as the game's own models say
- **2026-12-15** All 328 vehicles of the game are in the editor as whole models, to look at, choose and photograph
- **2026-12-15** The game's own collision is read and shown, and matches the heights measured in the running game at up to 99 % of the points
- **2026-12-15** The game's own interiors stand in the world with their furniture, rooms and ways in; the doors around a place are found and measured
- **2026-12-15** A real city block loads around the open place with its own textures, and its heights match those measured in the running game
- **2026-12-15** A door clicked in the 3D view is measured, and so is what is behind it , on real buildings too
- **2026-12-15** The whole editor interface can be used and checked without a window
- **2026-12-15** World placements read by the game's own schemas: 113,506 maps, 23 million batched objects
- **2026-12-14** BC7 and BC6H textures of the game decoded
- **2026-12-14** The whole map measured in the running game: 9,762 tiles of ground and building height

### Blockers

- **ARCH-03** Per-file AES resource decryption: Not pursued since 16 Dec 2026, by decision: the copy of the game used here was published without the publisher's consent, so its ciphered files stay closed
- **GEOM-03** Other model carriers (.zdd/.zft/.zvert): AUTHORIZATION: these files have no cipher of their own, so this is a parser nobody wrote
- **MAT-04** Normal maps, transparency, material properties: Tint palettes: walls, furniture and lamps stored in white are coloured by a palette texture
- **DOOR-02** Functional door unlocking (real player accessibility): AUTHORIZATION, then an unknown: which command unlocks a door is not known, and it can be found out only in a run of a lawfully obtained copy of the game
- **INT-01** Existing interior unlock without geometry change: AUTHORIZATION, then an unknown: how the game switches an interior on is not known, and it can be found out only in a run of a lawfully obtained copy
- **VEH-02** Supported vehicle customization (verified in game): AUTHORIZATION: the commands that change a vehicle are known from public lists only
- **COMM-03** Native tuning marketplace via in-game smartphone: AUTHORIZATION, then an unknown: the game's phone has no app for vehicles, and a tile of one's own was shown once without doing anything (F-0028)
- **PKG-01** .mmgta package format (manifest, 3-layer, export/import/validate): In-game verification pending
<!-- /STATUS:AUTO -->

<!-- CONTRIB:AUTO (generated from docs/requirements.json + docs/issue-map.json — do not edit by hand) -->
## Help Build MapMaster GTA

**15** open tasks · **6** contributor-ready without GTA VI. Jump in:

- 🟢 [Good first issues](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22good%20first%20issue%22) · [Contributor-ready](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22contributor-ready%22)
- 🙌 [Help wanted](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22help%20wanted%22) · [Available tasks](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22status%3Aavailable%22)
- 🧪 [Research tasks](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22research%22) · [No game required](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22environment%3Ano-game-required%22)
- ⛔ [Active blockers](https://github.com/SamoM225/map_masterGTA/issues?q=is%3Aissue%20is%3Aopen%20label%3A%22status%3Ablocked%22)
- 📋 [Project board](https://github.com/users/SamoM225/projects/1) — backlog, milestones, blockers, active development
- 📖 [Contributor guide](docs/CONTRIBUTOR_GUIDE.md) · [Development setup](docs/GETTING_STARTED.md) · [Roadmap](ROADMAP.md) · [All issues](https://github.com/SamoM225/map_masterGTA/issues)

### Contributor tasks

| Task | Module | Difficulty | Priority | Game required | Status | Issue |
|------|--------|-----------|----------|---------------|--------|-------|
| ARCH-03 — Per-file AES resource decryption | archive | expert | high | yes | blocked | [#1](https://github.com/SamoM225/map_masterGTA/issues/1) |
| COMM-01 — Native Real Estate integration (listings, purchase, ownership) | commerce | intermediate | high | no | in progress | [#20](https://github.com/SamoM225/map_masterGTA/issues/20) |
| DOOR-02 — Functional door unlocking (real player accessibility) | doors | advanced | high | no | blocked | [#14](https://github.com/SamoM225/map_masterGTA/issues/14) |
| INT-01 — Existing interior unlock without geometry change | interiors | advanced | high | no | blocked | [#15](https://github.com/SamoM225/map_masterGTA/issues/15) |
| MAT-04 — Normal maps, transparency, material properties | material | advanced | high | yes | blocked | [#5](https://github.com/SamoM225/map_masterGTA/issues/5) |
| REND-03 — Offscreen/headless render for automated verification | rendering | advanced | high | no | in progress | [#7](https://github.com/SamoM225/map_masterGTA/issues/7) |
| WORLD-03 — World streaming, spatial partitioning, LOD, instancing, culling | world | expert | high | yes | in progress | [#9](https://github.com/SamoM225/map_masterGTA/issues/9) |
| GEOM-03 — Other model carriers (.zdd/.zft/.zvert) | geometry | advanced | medium | yes | blocked | [#2](https://github.com/SamoM225/map_masterGTA/issues/2) |
| INFRA-02 — GitHub repo map_masterGTA + CI/CD + releases | infra | intermediate | medium | no | in progress | [#27](https://github.com/SamoM225/map_masterGTA/issues/27) |
| INT-02 — Custom interior construction (rooms/floors/props/collision) | interiors | advanced | medium | no | in progress | [#16](https://github.com/SamoM225/map_masterGTA/issues/16) |
| PHOTO-01 — Integrated photography studio (offscreen + game renderer) | photography | intermediate | medium | no | in progress | [#19](https://github.com/SamoM225/map_masterGTA/issues/19) |
| VEH-01 — Authentic vehicle rendering + browser | vehicles | intermediate | medium | no | in progress | [#17](https://github.com/SamoM225/map_masterGTA/issues/17) |
| VEH-02 — Supported vehicle customization (verified in game) | vehicles | intermediate | medium | no | blocked | [#18](https://github.com/SamoM225/map_masterGTA/issues/18) |
| COMM-03 — Native tuning marketplace via in-game smartphone | commerce | intermediate | low | no | blocked | [#22](https://github.com/SamoM225/map_masterGTA/issues/22) |
| TEX-05 — Smaller mip levels + volume/array textures | texture | advanced | low | yes | in progress | [#3](https://github.com/SamoM225/map_masterGTA/issues/3) |

_Derived from the requirements registry; issues created by `tools/github-sync.mjs`._
<!-- /CONTRIB:AUTO -->

## Compatibility

<!-- COMPAT:AUTO (generated — do not edit by hand) -->
| Game build | MapMaster | Works | How it was checked | Limits |
|---|---|---|---|---|
| GTA VI Xbox Series master (game_scarlett_master.exe, 2026-11-20 files) | 0.2.0 | ARCH-01, ARCH-02, GEOM-01, GEOM-02, TEX-01, TEX-02, TEX-03, TEX-04 | verified in reader / visually verified, 2026-12-14 | per-file ciphered resources and world material textures not yet resolved |

On any other build the mod leaves the game alone, and the editor reads nothing from its archives.
<!-- /COMPAT:AUTO -->

What the mod and the editor can do, one by one and with the evidence: [capability matrix](docs/CAPABILITY_MATRIX.md).

## Releases

None is published: the licence is not decided yet. `tools\release.ps1` builds one from a commit: a zip with the Studio, the mod and `MapMasterSetup.exe`, which installs, updates, repairs and removes them. Each CI run keeps the same zip for 14 days. [How to install it](docs/INSTALL.md).

## Install

You need your own copy of the game, run through VODKA or larp, and Windows with CMake, Ninja, Visual Studio's C++ tools and Rust.

```powershell
cd editor; cargo build --release; cd ..   # MapMaster Studio: editor\target\release\VodkaEdit.exe
tools\build.ps1                           # the mods, into build\
tools\install.ps1                         # copies them beside the game, with the game closed
```

Read [Install](docs/RUNTIME.md#install) first: it says which lines in the log show that your saves were copied aside.

Some parts still carry their first name: the editor's program is `VodkaEdit`, the mod is `VodkaShop`, and packages called `.vodka` work the same as `.mmgta`.

## Documentation

| For | Read |
|---|---|
| Playing with the mod | [Runtime: what works in the game, install, settings](docs/RUNTIME.md) |
| Making a place | [The editor](docs/EDITOR.md) · [Files and packages](docs/MODDING.md) |
| Working on the code | [Getting started](docs/GETTING_STARTED.md) · [Building](docs/BUILDING.md) · [Testing](docs/TESTING.md) · [Architecture](docs/ARCHITECTURE.md) · [Modules](docs/MODULES.md) · [Contributing](CONTRIBUTING.md) |
| What is and is not done | [Engineering progress](docs/PROGRESS.md) · [Known limitations](docs/KNOWN_LIMITATIONS.md) · [What of others is used, and what is blocked](docs/THIRD_PARTY.md) · [Roadmap](ROADMAP.md) |
| How the game's world is stored | [World format](docs/world-format.md) · [Knowledge base](docs/kb/README.en.md) |

Game archives, keys and personal data are never committed, published, logged or backed up.

# MapMaster GTA

**MapMaster GTA** is a world, interior, door, vehicle and property editor for GTA VI, made of a desktop editor (Studio), a mod that brings the places into the game (Runtime) and a library for further mods (SDK).

[![CI](https://github.com/SamoM225/map_masterGTA/actions/workflows/ci.yml/badge.svg)](https://github.com/SamoM225/map_masterGTA/actions/workflows/ci.yml) · [Slovensky](README.sk.md)

<!-- STATUS:AUTO (generated from docs/requirements.json — do not edit by hand) -->
| Implemented | Verified | Requirements | Open blockers | Automated tests |
|:---:|:---:|:---:|:---:|:---:|
| **70.6%** | **45.5%** | 45 | 3 | 286 (Rust) |

State of 2026-12-15. "Verified" counts only what was shown to work, and weighs a unit test less than the editor or the game. Both numbers are [computed from the registry](docs/requirements.json), never typed in.

![Progress over time: implementation 70.6%, verified completion 45.5%](dashboard/history.svg)

![Progress by module](dashboard/progress.svg)

### Milestone

**Next:** Authentic world region reconstructed at real coordinates · A discovered door unlocked with real player accessibility. Most important open work: REND-02 (partial) · WORLD-02 (partial) · ARCH-03 (not implemented) · MAT-03 (partial) · MAT-04 (not started) · REND-03 (partial).

### Breakthroughs

- **2026-12-15** A door clicked in the 3D view is measured, and so is what is behind it (synthetic buildings so far)
- **2026-12-15** The whole editor interface can be used and checked without a window
- **2026-12-15** Authentic world objects drawn at their real positions by the production renderer, off screen
- **2026-12-15** Link from a placed entity to its archetype identified
- **2026-12-14** BC7 and BC6H textures of the game decoded
- **2026-12-14** The whole map measured in the running game: 9,762 tiles of ground and building height

### Blockers

- **ARCH-03** Per-file AES resource decryption: Per-file cipher descriptor is 64 bytes, alg=17; naive CBC+key_id fails (0/11)
- **MAT-03** Shader->material association, multiple materials per model: Binding is by GLOBAL texture name-hash resolved at load, cross-archive
- **PKG-01** .mmgta package format (manifest, 3-layer, export/import/validate): In-game verification pending
<!-- /STATUS:AUTO -->

<!-- CONTRIB:AUTO (generated from docs/requirements.json + docs/issue-map.json — do not edit by hand) -->
## Help Build MapMaster GTA

**24** open tasks · **17** contributor-ready without GTA VI. Jump in:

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
| DOOR-01 — Door discovery + capability classification | doors | advanced | high | no | in progress | [#13](https://github.com/SamoM225/map_masterGTA/issues/13) |
| DOOR-02 — Functional door unlocking (real player accessibility) | doors | advanced | high | no | available | [#14](https://github.com/SamoM225/map_masterGTA/issues/14) |
| INSP-02 — Hidden interior discovery + space classification | inspector | intermediate | high | no | in progress | [#11](https://github.com/SamoM225/map_masterGTA/issues/11) |
| INT-01 — Existing interior unlock without geometry change | interiors | advanced | high | no | available | [#15](https://github.com/SamoM225/map_masterGTA/issues/15) |
| MAT-03 — Shader->material association, multiple materials per model | material | advanced | high | yes | blocked | [#4](https://github.com/SamoM225/map_masterGTA/issues/4) |
| MAT-04 — Normal maps, transparency, material properties | material | advanced | high | yes | available | [#5](https://github.com/SamoM225/map_masterGTA/issues/5) |
| PROD-02 — Independence from game install path + build (auto-discovery, adapters) | product | beginner | high | no | in progress | [#25](https://github.com/SamoM225/map_masterGTA/issues/25) |
| REND-03 — Offscreen/headless render for automated verification | rendering | advanced | high | no | in progress | [#7](https://github.com/SamoM225/map_masterGTA/issues/7) |
| WORLD-03 — World streaming, spatial partitioning, LOD, instancing, culling | world | expert | high | yes | in progress | [#9](https://github.com/SamoM225/map_masterGTA/issues/9) |
| GEOM-03 — Other model carriers (.zdd/.zft/.zvert) | geometry | advanced | medium | yes | available | [#2](https://github.com/SamoM225/map_masterGTA/issues/2) |
| INFRA-02 — GitHub repo map_masterGTA + CI/CD + releases | infra | intermediate | medium | no | in progress | [#27](https://github.com/SamoM225/map_masterGTA/issues/27) |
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

## Compatibility

<!-- COMPAT:AUTO (generated — do not edit by hand) -->
| Game build | MapMaster | Works | How it was checked | Limits |
|---|---|---|---|---|
| GTA VI Xbox Series master (game_scarlett_master.exe, 2026-11-20 files) | 0.1.0-dev | ARCH-01, ARCH-02, GEOM-01, GEOM-02, TEX-01, TEX-02, TEX-03, TEX-04 | verified in reader / visually verified, 2026-12-14 | per-file ciphered resources and world material textures not yet resolved |

On any other build the mod leaves the game alone, and the editor reads nothing from its archives.
<!-- /COMPAT:AUTO -->

What the mod and the editor can do, one by one and with the evidence: [capability matrix](docs/CAPABILITY_MATRIX.md).

## Releases

None yet. Publishing and the licence are not decided, so for now it has to be built from the source.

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
| What is and is not done | [Engineering progress](docs/PROGRESS.md) · [Known limitations](docs/KNOWN_LIMITATIONS.md) · [Roadmap](ROADMAP.md) |
| How the game's world is stored | [World format](docs/world-format.md) · [Knowledge base](docs/kb/README.en.md) |

Game archives, keys and personal data are never committed, published, logged or backed up.

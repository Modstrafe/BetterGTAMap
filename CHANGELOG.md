# Changelog

All notable changes. Versions are MapMaster GTA product versions (independent of GTA VI builds).

## [Unreleased]
### Added
- "Build a room": windows, rooms of any shape drawn on the plan, with slanted and round walls, and up to ten storeys with stairs, with or without a landing, and the opening over them (INT-02).
- "Make plain pieces": a wall, a floor, a step, a door and a window made by the program, so that a room can be built with an empty library. They are seen in the Studio only.
- Models, vehicles and worlds in the open glTF 2.0 format, with their materials and the licence their file names; also files packed with meshopt (EDIT-02).
- A world of one's own is loaded around the camera as it moves, in three levels of detail (WORLD-03).
- Looks of vehicles: finish, trim, wheels and parts that are real models; tuning files (VEH-02).
- The 3D view draws normal maps, roughness, metal, occlusion, glow and lacquer (MAT-04).
- [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md): what of others is used and may be used, and why each open requirement is open. CI checks it against the crates and the registry.
### Fixed
- Built rooms had a notch at every outer corner; without "Closed corners" it is still there.
- Models brought into a project could not be chosen in "Build a room".
### Changed
- "Build a room" scrolls, so that "Build it" stays on a small screen.
- The size a user gives for a piece that cannot be measured is kept with its height; built walls were drawn 0.8 m high.

## [0.2.0] - 2026-12-16 (Runtime 0.3.0) - not published
What is new for who uses it is in [docs/RELEASE_NOTES.md](docs/RELEASE_NOTES.md), cycle by cycle in [docs/PROGRESS.md](docs/PROGRESS.md).
### Added
- Doors of one's own (`"swing"` of a prop, capability `door.leaf`, switch `door_leaves`), in the mod, the packages and the Studio.
- "Build a room": doors, walls left out, doorways and the room dragged on the plan.
- Photo studio with sizes, lens, light, lamps and series; colours for white surfaces; the export window with versions, needs and changes.
- The Studio and the setup can be read by a screen reader; F12 saves a picture of the Studio's window.
- `tools/window-check.ps1`: a release used in its real windows, on a desktop nobody sees.
### Changed
- The plan's grid is faint, as it was meant; it was drawn in plain white.
- A package made with this Studio needs the Runtime 0.3.0.

## [0.1.0] - 2026-12-16 (Runtime 0.2.0) - not published
### Added
- **World entity parse (WORLD-02):** reliable AABB-gated, stride-locked CMapData (type-73) parse — position at record+0, gated on the engine's entities-extents AABB (+0x110). 94,475 entity records across 3,882 resources; four-angle validation incl. 100.0% inside the independently-derived type-6 world extent. Documented as a validated representative set, not a complete census.
- **Offscreen visual verification (REND-03):** `editor::worldmap` renders a world region to a top-down PNG on the CPU (no GL window), via `VodkaEdit --world-region <csv> [x y r] [out.png]`. The 94k-entity world renders to coherent clusters/streets/voids — not noise.
- **Contributor infrastructure:** AGENTS.md, CODEOWNERS, CODE_OF_CONDUCT.md; `.github/` PR + issue templates and CI (build/test on Windows, advisory fmt, dashboard check); docs GETTING_STARTED/CONTRIBUTOR_GUIDE/TESTING/BUILDING/MODULES; `docs/capabilities.json`; README "Help Build" section + contributor task table. `tools/github-sync.mjs` creates labels, M01–M12 milestones, and one issue per unfinished requirement (idempotent).
- BC7 texture decode (DXGI 97/98/99), all 8 modes; tables sourced byte-exact from DirectXTex (MIT). Visually verified on authentic assets.
- Texture→mesh linkage investigation + tooling (`drawable-probe`, `shader-hash-probe`, `textured-export`, `cipher-probe`).
- Machine-readable requirements registry and auto-generated development dashboard (`dashboard/generate.js`).
- MapMaster GTA product identity; SECURITY.md, ROADMAP.md, backup script.

### Known blockers
- `MAT-02` world material-texture resolution: building/prop albedo dictionaries not located in accessible archives.
- `ARCH-03` per-file AES resource decryption (alg 17, 64-byte descriptor) not implemented.
- `INFRA-02` GitHub `map_masterGTA` repo is live (private) with CI, labels, milestones and issues; remaining: releases and the Project board (board needs the `gh` `project` scope — owner action).

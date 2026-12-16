# Changelog

All notable changes. Versions are MapMaster GTA product versions (independent of GTA VI builds).

## [Unreleased]
### Added
- **VodkaBrakes**, a mod of its own that makes vehicles stop sooner (`mods/brakes/`). Never tried in the game. See docs/BRAKES.md.
- **Brake kits (VEH-02), not in the game yet:** street, race, drag and carbon ceramic brakes with their own data, stopping model and procedural models; a brake choice and view in the Vehicles screen; `VodkaEdit --brakes <folder>`; a brake meter in the mod (`"brake_meter"`, off). See docs/BRAKES.md.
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

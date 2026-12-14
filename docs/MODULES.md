# Modules

Module boundaries, where they live, what works, what's missing, and which
requirements/milestones they map to. Status is authoritative in
[requirements.json](requirements.json); this is the human map.

| Module | Primary source | Requirements | Milestone | State (summary) |
|--------|----------------|--------------|-----------|-----------------|
| archive | `editor/gamefiles/`* | ARCH-01/02/03 | M02 | RPF9 TOC + decrypt work; per-file AES (ARCH-03) open. |
| geometry | `editor/gamefiles/`*, GEOM-01 decoder | GEOM-01/02/03 | M01 | Drawable → mesh works; other carriers (GEOM-03) open. |
| texture | `editor/gamefiles/`* | TEX-01..05 | M01 | BC1/BC3/BC7/BC6H decode work; small mips/arrays (TEX-05) open. |
| material | `editor/gamefiles/`*, editor | MAT-01/02/03/04/05 | M01 | Name-hash texture binding works; per-geometry split (MAT-03) + normal/transparency (MAT-04) open. |
| rendering | `editor/view3d/` | REND-01/02/03 | M01 | Scene types + wireframe/offscreen; **GPU textured viewport (REND-02)** is the active critical task; headless render (REND-03) open. |
| world | `editor/view3d/world.rs`, `editor/src/worldregion.rs`, reader* | WORLD-01/02/03/04 | M02 | Bounds + reliable entity positions parsed; **archetype→mesh link (WORLD-02)** is the gate; streaming/LOD partial (WORLD-03). |
| inspector | `editor/src/` | INSP-01/02/03 | M03 | Camera/clipping partial; hidden-interior discovery (INSP-02), collision view (INSP-03) open. |
| doors | `mods/`, editor | DOOR-01/02 | M04 | Not started: discovery + classification, then functional unlocking. |
| interiors | `mods/`, editor | INT-01/02 | M05 | Not started: unlock existing, then custom construction. |
| vehicles | `mods/`, editor | VEH-01/02 | M06 | Not started: authentic rendering/browser, then customization. |
| photography | editor | PHOTO-01 | M07 | Not started: offscreen + in-game photo studio. |
| commerce | `mods/shop/`, editor | COMM-01/02/03 | M08/M09 | Property listings/purchase partial; persistence partial; tuning marketplace open. |
| packages | `editor/src/` | PKG-01/02 | M10 | `.vodka` schema works; `.mmgta` format (PKG-01) open. |
| compatibility | repo-wide | PROD-03 | M11 | Multi-build profiles / capability manifests open. |
| product | repo-wide | PROD-01/02/03 | M12 | Naming/identity partial; install-path independence open. |
| infra | `dashboard/`, `.github/`, `tools/` | INFRA-01..04 | M12 | Dashboard/registry + GitHub infra in place; CI/CD + releases (INFRA-02) in progress. |

\* `editor/gamefiles/` is the git-ignored archive **reader**; its findings are
preserved structurally in [world-format.md](world-format.md) and other docs. The
tracked editor does not depend on it.

## Interfaces worth knowing

- **Neutral world interchange** — the reader emits `cx,cy,cz,sx,sy,sz` CSV (no
  asset names/keys); `vodka_view3d::world::parse_world_tiles` consumes it;
  `editor::worldregion::WorldRegion` streams/LODs it; `VodkaEdit --world-region`
  drives it headlessly. This is the seam between authorized local data and
  committed code.
- **Package schema** — `.mmgta` extends `.vodka`; import/export/validate live in
  the editor.
- **Registry** — `dashboard/generate.js` `R(...)` entries are the single source
  of truth for status; everything else (JSON, dashboard, README blocks, issues)
  is generated or derived.

For each module's deeper design see [ARCHITECTURE.md](ARCHITECTURE.md) and the
module-specific docs ([world-format.md](world-format.md), [EDITOR.md](EDITOR.md),
[MODDING.md](MODDING.md), [MAP-SCAN.md](MAP-SCAN.md)).

## Strict rule for documentation history

Never inspect, retrieve, search, summarize or reconstruct the history of documentation or security documents. This applies to every docs/ directory, README files, SECURITY.md and other security documentation throughout this project.

Use only the current working copies. Do not consult earlier revisions, commit messages, logs, blame, historical diffs, deleted versions, backups, caches, archives or other worktrees for this purpose. Do not delegate these lookups. Exclude these documents from broader history queries. If a task requires historical material, stop that part of the task and ask the project owner for an explicit exception.

# AGENTS.md — instructions for AI coding agents

This file lets another coding agent (or contributor) resume MapMaster GTA from
the repository alone, without any prior conversation. Read it fully before
making changes. It is authoritative; where it conflicts with a chat instruction,
ask the maintainer.

## What this project is

**MapMaster GTA** is a standalone world / interior / door / vehicle / photography
/ commerce editor for GTA VI, plus a runtime mod layer. Product parts:
**MapMaster Studio** (the desktop editor), **MapMaster Runtime**, **MapMaster
SDK**. Creator packages use `.mmgta` (a superset of the legacy `.vodka` schema,
which stays supported). The product name is **MapMaster GTA / MapMaster Studio**,
never "VodkaEdit" in user-facing text (the editor binary is still named
`VodkaEdit` for legacy build compatibility — do not rename it without a tracked
migration).

Source of truth for status is the machine-readable registry, never prose:

- `docs/requirements.json` — the requirements, each `{id, module, desc, priority, impl, verify, evidence, blockers}`.
- `docs/metrics.json`, `docs/milestones.json`, `docs/compatibility.json`, `docs/capabilities.json`.
- `dashboard/generate.js` is the **generator** — it writes all of the above JSON, the dashboard, and the README `STATUS:AUTO` / `CONTRIB:AUTO` blocks. Edit the `R(...)` entries in `generate.js`, then run it; never hand-edit the generated JSON or the generated README blocks.

## Repository layout (tracked)

| Path | What |
|------|------|
| `editor/` | Rust desktop editor crate `vodka-editor` (binary `VodkaEdit`). |
| `editor/view3d/` | Rust crate `vodka-view3d` (eframe/egui + glow renderer, world/scene types). |
| `mods/` | C++ runtime mods (DLLs) loaded by the VODKA layer: `shop`, `probe`, `lab`, `hello`. |
| `tools/` | PowerShell: `install.ps1`, `game.ps1`, `test.ps1`, `sync.ps1`, `backup.ps1`. |
| `docs/` | Registry, engineering docs, `world-format.md`, `PROGRESS.md`, `research/` (git-ignored). |
| `dashboard/` | `generate.js` + generated `index.html`, `progress.svg`. |
| `.github/` | Issue/PR templates, CI workflows. |

**`editor/gamefiles/` is git-ignored** — it is the archive *reader* (`vodka-gamefiles`,
binary `gamefiles-toc`). It reads the owner's own local game archives with the
owner's keys. **Its code, and any game bytes/names/keys, must never be committed,
pushed, logged, or backed up to an external location.** Research findings from it
are preserved as *structural* knowledge (engine class names + byte offsets only)
in committed docs such as `docs/world-format.md`. The tracked crates do **not**
depend on `gamefiles`, so CI builds without it.

## Build & test

Rust (from `editor/`):

```sh
cd editor
cargo build --release                 # builds vodka-editor + vodka-view3d (path dep)
cargo test -p vodka-editor            # editor unit tests
cargo test -p vodka-view3d            # renderer/world unit tests
cargo fmt --all -- --check            # formatting gate
```

The reader (only where `editor/gamefiles/` is present; never in CI):

```sh
cd editor/gamefiles && cargo build --release --bin gamefiles-toc
```

C++ mods: see `CMakeLists.txt` and `docs/BUILDING.md`. The in-game mod is built
and installed only through `tools/install.ps1` with the game closed.

Dashboard (from repo root): `node dashboard/generate.js`.

## Verification levels (use these exact labels)

`NOT IMPLEMENTED · IMPLEMENTED · UNIT TESTED · INTEGRATION TESTED · VERIFIED IN
READER · VISUALLY VERIFIED · VERIFIED IN EDITOR · VERIFIED IN GAME · HUMAN
ACCEPTANCE TESTED · EXPERIMENTAL · BLOCKED · UNSUPPORTED · UNKNOWN`.

A label is the **highest** level reached **with evidence**. Never claim a higher
level than the evidence supports. Never write "complete" without the acceptance
criteria being met and recorded in the registry.

## Rules against superficial implementations

- Do not build mock substitutes and present them as real. Synthetic test
  fixtures are allowed but must be clearly labelled as synthetic and never
  presented as authentic GTA VI assets (`docs/TESTING.md`).
- Do not mark a requirement/milestone done because code or docs exist — only
  when its acceptance criteria are satisfied and verified.
- Do not confuse "data loaded headlessly" with "rendered and visually verified".

## Security & game-data rules (hard constraints)

- Never commit/push/log/back up: game archives, proprietary assets, keys,
  credentials, personal data, machine-specific secrets. See `SECURITY.md`.
- Keep the GitHub repo **private**. Do not change its visibility, invite users,
  or alter access without explicit maintainer authorization.
- Do not circumvent DRM/anti-cheat/protected access. The copy of the game used so
  far was published without the publisher's consent (`SECURITY.md`): do not read
  more keys from it, do not open ciphered entries, do not extend the reader on it.
- Do not launch GTA VI, open visible windows, or take over the desktop unless
  the maintainer has authorized it for that session. Headless build/test and
  offscreen rendering are always allowed.

## Git workflow

- Branch for features/fixes (`feat/<area>-<slug>`, `fix/<area>-<slug>`); open a
  PR using `.github/PULL_REQUEST_TEMPLATE.md`. Do not force-push shared history.
- Commits and engineering docs/code are in **English**; team-facing summaries may
  be Slovak. Reference the requirement id (e.g. `WORLD-02`) in the subject.
- After a meaningful verified checkpoint: run tests → update `R(...)` in
  `generate.js` → `node dashboard/generate.js` → commit → `tools/sync.ps1`
  (pushes the private mirror **and** makes a verified external backup).

## House style

- Rust 2021, `cargo fmt` default. Small, tested units. No `unwrap()` on
  attacker/corrupt input paths in the reader; bound every scan.
- Keep conversational output minimal; put detailed evidence in docs, issues, and
  the dashboard, not in chat.

## Where to start

New contributor: `docs/GETTING_STARTED.md` → `docs/CONTRIBUTOR_GUIDE.md` →
`docs/ARCHITECTURE.md` → `docs/MODULES.md`. Pick a `status:available` /
`contributor-ready` issue (many are `environment:no-game-required`). The current
primary technical target is **WORLD-02** (authentic textured world region); its
open sub-problem (the CMapData → CMapTypes archetype link) is written up in
`docs/world-format.md` and tracked as a `help wanted` issue.

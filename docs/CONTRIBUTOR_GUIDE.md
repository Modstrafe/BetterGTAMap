# Contributor guide

How to take a task from "available" to "merged and verified" in MapMaster GTA.

## 1. Pick a task

Every meaningful unfinished requirement has a GitHub issue, derived from
[requirements.json](requirements.json). Start from the
[Help Build section](../README.md) or filter issues by label:

- `good first issue`, `contributor-ready` — approachable, fully specified.
- `environment:no-game-required` — do not need GTA VI; use synthetic fixtures.
- `help wanted`, `research` — harder / investigative (e.g. the world archetype link).
- `status:available` — not blocked, ready to start. `status:blocked` has an open dependency.

Comment on the issue before starting so work is not duplicated. The maintainer
may move it to `status:in-progress`.

## 2. Understand the shape

- [ARCHITECTURE.md](ARCHITECTURE.md) — module boundaries and interfaces.
- [MODULES.md](MODULES.md) — per-module purpose, directory, capabilities, gaps.
- [AGENTS.md](../AGENTS.md) — build/test/verify rules (applies to humans too).
- Module-specific docs: [world-format.md](world-format.md),
  [EDITOR.md](EDITOR.md), [MODDING.md](MODDING.md), etc.

## 3. Branch and build

```sh
git checkout -b feat/<area>-<short-slug>     # or fix/<area>-<slug>
cd editor && cargo build --release
```

Do not commit to `master` directly; do not force-push shared history.

## 4. Implement with evidence

- Keep changes small and tied to one requirement id.
- Add tests. The project tracks a **verification level** per requirement — your
  PR should raise or hold it, with evidence. See [TESTING.md](TESTING.md).
- If you change a requirement's status, update its `R('<ID>', …)` entry in
  `dashboard/generate.js` and run `node dashboard/generate.js`.
- Never add game archives, assets, keys, credentials, or personal data. See
  [../SECURITY.md](../SECURITY.md).

## 5. Open a pull request

```sh
cd editor && cargo test -p vodka-editor && cargo test -p vodka-view3d
git push -u origin HEAD
```

Open a PR using the template. Fill every section: related issue, requirement id,
changed modules, test results, **verification evidence**, compatibility impact,
known limitations. CI (build + test on Windows, generator check) must pass.

## 6. Review and verification

- A maintainer reviews. Address comments with follow-up commits.
- An issue is **not** closed because code was written — it closes when its
  **acceptance criteria are satisfied and verified** at the required level.
- `verification:*` labels record the highest level reached with evidence.

## Honesty rules

- Do not claim a higher verification level than your evidence supports.
- Do not present mock/synthetic data as authentic GTA VI assets.
- "Loaded headlessly" is not "rendered and visually verified".

## Good first contributions

- Documentation fixes and module guides (`documentation`).
- Tests and synthetic fixtures (`testing`).
- Editor UI/UX and dashboard work (`area:ui`, `environment:no-game-required`).

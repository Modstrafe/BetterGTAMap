<!-- MapMaster GTA pull request. Fill every section; delete none. -->

## Related issue
<!-- e.g. Closes #123. A PR should map to one requirement/issue where possible. -->
Closes #

## Requirement
<!-- Stable id from docs/requirements.json, e.g. WORLD-03. -->
Requirement:

## What this implements
<!-- One paragraph: the concrete change and why. -->

## Changed modules
<!-- editor / view3d / mods/<name> / tools / docs / dashboard / .github -->

## Test results
<!-- Paste the commands you ran and their results. -->
```
cd editor && cargo test -p vodka-editor && cargo test -p vodka-view3d
cargo fmt --all -- --check
```

## Verification evidence
<!-- Highest level reached WITH evidence. Pick one and justify:
NOT IMPLEMENTED / IMPLEMENTED / UNIT TESTED / INTEGRATION TESTED /
VERIFIED IN READER / VISUALLY VERIFIED / VERIFIED IN EDITOR / VERIFIED IN GAME. -->
Level:
Evidence:

## Compatibility impact
<!-- Package schema (.mmgta/.vodka), game build, save format. "None" is a valid answer. -->

## Known limitations / remaining work

## Checklist
- [ ] References a requirement id and issue.
- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo test -p vodka-editor` and `-p vodka-view3d` pass.
- [ ] No game archives, assets, keys, credentials, or personal data added.
- [ ] If status changed: updated `R(...)` in `dashboard/generate.js` and ran `node dashboard/generate.js`.
- [ ] No visible-window / game-launch behaviour added without explicit authorization.

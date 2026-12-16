# Security and game integrity

MapMaster GTA reads only local game files and does not modify the game's archives,
its executable, or the operator's primary save. It does not touch anti-cheat or
licence checks.

## Where the copy of the game comes from (16 Dec 2026)
The copy all reading of archives was developed on carries a release note: a group
published the build and its executable without the publisher's consent. Earlier
texts of this project call it "the owner's own copy"; that was assumed and never
checked. Until a lawfully obtained copy is there:
- no further key material is read from that executable, and entries with a cipher
  of their own stay closed (ARCH-03). This is a decision, not a technical result;
- no new work reads its archives;
- no release contains the archive reader.

Work that needs none of it goes on: the editor, packages, the mod's own logic, the
installer, all tested on synthetic data.

## Never committed, released, logged, or backed up to unauthorized locations
- Protected game archives or decoded game asset bytes.
- Sensitive key material (resides in process memory only).
- Credentials, tokens, or personal data.

## Git-ignored authorized source
`editor/gamefiles/` (the archive reader) is the operator's own code but is
git-ignored by team policy because it encodes game-format structural knowledge.
It is preserved by the independent backup (`tools/backup.ps1`), not by the repo.
Un-ignoring it is an authorization decision for the project owner.

## Gameplay testing
Only in an authorized isolated environment with a disposable save profile, and
only when the operator is not using the computer.

Report security concerns to the project owner.

# Security and game integrity

MapMaster GTA reads only the operator's own local game files, with the game's own
keys, as the owner explicitly authorized. It does not circumvent DRM, anti-cheat,
or protected access controls, and does not modify original game archives, the game
executable, or the operator's primary save.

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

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

Looked for again on 16 Dec 2026, on the development computer: Steam and the Epic
launcher hold no copy, there is no Rockstar launcher and no store package. The one
folder with the game is the copy named above. Its release note was rewritten that
day and now claims a licence for the group's own code only, with third-party
material under its owner's terms; that is no consent of the publisher. The editor
finds the folder and reads what it read before, so what keeps the checks in the
game from being run is the licence and nothing technical.

What the publisher has said about it in public, read on 16 Dec 2026:
- its notice of 15 Dec 2026 in GitHub's own archive
  (github/dmca, `2026/12/2026-12-15-take-two.md`) states under penalty of perjury
  that since about 20 Nov 2026 third parties have unlawfully obtained and
  distributed builds of the game, and names circumvention (17 U.S.C. 1201) beside
  copyright. `larpcity/larp`, from which the layer this mod runs on was forked,
  is closed since then, with more than 1,600 forks;
- an earlier one (`2026/12/2026-12-01-take-two-6.md`) closed another such project
  with about 2,700 repositories. GitHub noted that what was said there about
  circumvention was not enough, and that the copyright claim was.

So what is missing for the game's own data is an authorization, not a technique:
a lawfully obtained copy whose data may be read, or the publisher's permission in
writing. A tool with an open licence does not change that: its licence is about the
tool. What each source may be used for is in [docs/THIRD_PARTY.md](docs/THIRD_PARTY.md).
For this repository it means: it stays private, nothing of the game is in it, and
the owner should know that a project for such a layer can be closed the same way.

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

# In-game test plan

One supervised session that checks what the runtime can so far only show without the game: objects made near the player, transitions, packages that change while the game runs, updates and roll-back. **Nothing in it has been run.** The maintainer is at the PC, has agreed to this session, and starts the game; no script here does.

## Preconditions

All of them hold before anything else is done. One that does not hold ends the session before it begins.

1. **A lawfully obtained copy of the game.** The session runs only on a copy that was published with the publisher's consent and that the maintainer obtained lawfully. The copy at hand when this plan was written does not meet this: the README in its folder shows a build published without that consent. Looked for again on 16 December 2026 in every launcher and store on the computer: there is no other copy. The maintainer has allowed starting and closing the game for these checks, for a copy that meets this point. Until there is one, nothing below is carried out. The addresses the mod knows belong to one build; on another build it leaves the game alone and says so in its log, and this plan then ends at check 1.
2. The maintainer has agreed to this session, on this day, and stays at the PC.
3. The game and the launcher are closed.
4. The saves are backed up and the backup was verified.
5. It is proven that the session cannot write the primary save. Not proven means not started.

## What is known about isolation, and what is not

- The layer's documentation names two environment variables, `LARP_DATA_DIR` and `LARP_CACHE_DIR`, that move its data and cache folders, and a command, `vodka.exe config`, that shows the folders in use. None of the three was ever tried in this project.
- The launcher may set its own folder for the game it starts. So what `config` says in one window is no proof for a game started in another way.
- Therefore the proof has two halves, and `tools\session-prepare.ps1 check` wants both:
  1. **The layer names the disposable folders and no other**, in the output of `config` run in the window the game will be started from. The person at the PC runs it; the script reads the file.
  2. **The primary save cannot be written at all.** The right to write, rename and delete is taken from the Windows user in those folders, and the script then tries every file and every folder. This half holds even if the first is wrong about the launcher: the worst that can happen is a game that cannot save.
- What the lock does not stop: a program that runs as another user or that changes the rights itself. The comparison with the backup afterwards would show it.
- The mod's own "save backup" reads the primary folders (`save_backup` in `shop.json`) and writes into the mod's folder. Reading stays possible.

## Prepare

In PowerShell, in the repository. Every folder is an example; the backup and the session want a drive with room, outside the game and outside the saves. `$primary` holds **every** folder with the player's own progress; the script refuses when `%APPDATA%\app.skuza.vodka`, `%LOCALAPPDATA%\larp` or `D:\Larp` exists and is not covered. Where such a folder holds a whole game, name the folder with the saves inside it.

```powershell
$primary = "$env:APPDATA\app.skuza.vodka", 'D:\Larp\<the folder with the saves>'
$mod     = 'D:\game\mods\VodkaShop'
$backup  = 'D:\session\backup-1'
$session = 'D:\session\run-1'

# 1. The build under test, its tests, the test packages
powershell -NoProfile -File tools\build.ps1 -Compiler msvc -BuildDir build-ci
.\build-ci\vmod_unit.exe
powershell -NoProfile -File tools\test-session-prepare.ps1
powershell -NoProfile -File tools\test-property.ps1      # leaves build-contract\run-<guid>\session-packages

# 2. Backup, with a SHA-256 of every file, read back
.\tools\session-prepare.ps1 backup -Primary $primary -Also $mod -Backup $backup

# 3. The disposable profile. Empty first. If the layer cannot start with an empty one,
#    stage a new folder with the copy of the data folder: -DataFrom <that folder>
.\tools\session-prepare.ps1 stage -Backup $backup -Session $session

# 4. The lines it prints, in the window the game will be started from:
$env:LARP_DATA_DIR  = "$session\data"
$env:LARP_CACHE_DIR = "$session\cache"
.\vodka.exe config > "$session\config.txt"               # in the game's folder

# 5. Lock and prove
.\tools\session-prepare.ps1 lock  -Backup $backup
.\tools\session-prepare.ps1 check -Backup $backup -Session $session -ConfigOutput "$session\config.txt" -LawfulCopy
```

`check` ends with `PROVEN` or with `NOT PROVEN` and each reason. `-LawfulCopy` is the maintainer's word for precondition 1. If `config` also prints the game's own folder, say so with `-Allow <folder>`; a folder that holds a save cannot be allowed. Nothing else talks it round.

Then install the build into the copy's `mods` folder (`tools\install.ps1 -BuildDir build-ci -Mods <mods folder>`) and set `"slot": "session"` in its `shop.json`, so that the player's own ownership record is not used.

## Abort

Close the game, do "Recovery", write down what happened. No second try on the same day for the same step.

- `check` does not say `PROVEN`, or was not run after the last change of anything.
- The game shows the player's own progress where a fresh or copied profile was expected, or says it cannot save.
- After the first quit (check 2), `compare` reports a change in a primary folder, or no file was written in the session's folder.
- A crash, a freeze of more than a minute, or the player falling, stuck or dead after a transition.
- Money goes down without a property, or twice.
- Anything not expected here that touches the save, the money or the player's position.

## Order of checks

One at a time, in this order. Each has what is done, what is expected, and what to keep. "Log" is `mods\VodkaShop\VodkaShop.log`.

| # | Do | Expected | Keep |
|---|---|---|---|
| 1 | In the disposable profile's `shop.json` set `prop_streaming` to `"on": true` (it is shipped off). No packages in the folder. Start the game in the prepared window, load, wait for `estate: ready` in the log | The profile is the disposable one. `capabilities.json` gives `world.prop_streaming`, `interior.transition`, `package.live_reload` and `package.update` as usable; if one is off, its reason decides which checks below fall away | log, `capabilities.json`, a picture of the first screen |
| 2 | Save in the game, quit, run `compare -Backup $backup -Session $session` | Primary folders unchanged; the session's folder has files written since the check | the output |
| 3 | Start again. With Real Estate closed, copy `yard-1.0.0.mmgta` into `packages` | Within about 5 s the log says `packages: the folder changed: 1 property(ies) new`; "Session 1.0.0" is in Real Estate the next time it is opened | log, `packages-state.json`, picture |
| 4 | "Set Destination", walk to the entrance: 2 m from where one arrives, towards the pool (the +y of the map). Stand there 5 s | Nothing: the property is not owned | log |
| 5 | Note the pocket money, buy ($100) | Paid once; shelf, barrel and cone appear | money before and after, `saves\session.json` |
| 6 | Step 3 m away, then stand still in the entrance | After about a second the player is on the pool terrace 13.5 m further on, once; the log says `the player arrived by the transition in through "To the terrace"` | log, picture, seconds it took |
| 7 | Stay 10 s. Step 3 m away, back to where one arrived, stand | No move while one has not stepped away; then back to the entrance | log |
| 8 | Run through the entrance without stopping; then drive through it | Not moved | log |
| 9 | Stop in it with a vehicle for 3 s | Not known. Write down what happens to the player and the vehicle. If it is bad, transitions are switched off until a vehicle can be told | log, picture |
| 10 | Go more than 160 m away, wait 30 s, come back; three times | The objects are there each time, each once, and appear before they are near | log, count of objects, a picture each time, whether they were seen to appear |
| 11 | Copy `yard-1.1.0.mmgta` in, beside the first | `older_version` for the first file; the work light appears; still owned, nothing paid | `packages-state.json`, money |
| 12 | Copy `yard-clash`, `yard-needs` and `yard-damaged` in, one by one | Refused as `conflict` (with `session.yard`), `dependency` (with `session.missing`), `damaged`; the yard stays as it is | `packages-state.json` after each |
| 13 | Take `yard-1.0.0.mmgta` out. Copy `yard-damaged.mmgta` over `yard-1.1.0.mmgta`. Then take that file out too | With the damaged file in place the last good copy is used (`"previous": true`, with a note) and the yard stays. With the file gone the objects go and so does the listing | `packages-state.json` after each step, log |
| 14 | Put the good `yard-1.1.0.mmgta` back. Go onto the terrace by the entrance. Take the file away while there | Owned again, not charged. When it is taken away, the player is put back at the entrance | log, money |
| 15 | Put it back, go onto the terrace, save, quit, start, load | The player is put back outside, once | log |
| 16 | Build a package with the editor: a door that opens (`door.leaf`) from a model of the library, alone on the pool terrace. Buy it, walk up to it from both sides, through it, and away; stand where it turns; run at it | It turns open before the player is there, away from them, and closes behind them. Write down whether it pushes, stops or lets the player through, and whether it moves smoothly | log, a film if possible |
| 17 | Each switch of `shop.json` to `false`, one start for each | What it turns off is off, the reason is in `capabilities.json`, the rest works | `capabilities.json` |

Not in this session, on purpose: a room made of the game's models. Whether its floor carries the player is unknown, and no model for it was seen in the game. The transition above goes between two places the player is known to have stood at, so a failure is the mod's and not the floor's. A room comes in a session of its own, after this one passed.

## Evidence

Into one folder outside the repository: the backup's list checksum, `config.txt`, `proven.json`, the output of `check` and of each `compare`, the mod's log of every start, `capabilities.json`, `packages-state.json` and `saves\session.json` after the checks that name them, the pictures, and for each check the time and one of *as expected*, *differs* (with what was seen) or *not done*. Record the game build, the layer's version, the mod's version and the commit.

A status in `sdk/data/capabilities.json` changes only by what was seen: `verified` needs it twice, once after a restart of the game. Findings go to `docs/kb/nalezy.md`. No file of the game and no save is committed.

## Recovery

In this order, also after an abort:

```powershell
# The game and the launcher are closed.
.\tools\session-prepare.ps1 compare -Backup $backup -Session $session   # before the lock goes
.\tools\session-prepare.ps1 unlock  -Backup $backup
.\tools\session-prepare.ps1 restore -Backup $backup                     # says what it would do
.\tools\session-prepare.ps1 restore -Backup $backup -Yes                # the primary save (if it differs) and the mod's folder
.\tools\session-prepare.ps1 compare -Backup $backup                     # must end with "unchanged" for each
Remove-Item Env:LARP_DATA_DIR, Env:LARP_CACHE_DIR
```

`restore` first keeps what it replaces beside the backup. With `-Only <folder>` it puts back one of them. `unlock` is needed even when the session never started: without it the player's own game cannot save. The session's folder can be deleted once the evidence is out of it; the backup stays until the maintainer has played on the primary save again.

## What the runtime cannot tell

- Whether the player sits in a vehicle. No call for it is known to the project, and none is looked for. A transition therefore asks the player to stand still in the entrance, and a vehicle parked there is not told from a person (check 9).
- Whether the ground at the other end is loaded. It waits for its own objects there, not for the game's. For places far away this can matter; the terrace here is near.
- Which save is loaded. Hence the slot of its own.

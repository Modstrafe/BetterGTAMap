# Map scan: the shape of the game's world, measured through the running game

The editor's 3D view needs the world around a place. Reading the game's
archives is not available (see D-022 and step 1 in `kb/dalsie-kroky.md`), so
the shape of the world is measured instead: the mod asks the running game for
the height of the ground on a grid and writes the answers as tiles. Roofs count
as ground when a point is probed from above, so buildings come out as blocks.

What this gives: the relief of the land and the outline and height of
buildings, in 3D, for any part of the map the player has been moved over. What
it does not give: textures, the real models, anything under a roof or an
overhang, interiors.

State (14 December 2026): the format is fixed here. The ground-height command
has been found, bound in the SDK (`vmod::world::ground_below`,
`ground_height`) and measured in the game (run 17, `kb/nalezy.md` F-0040). The
mod's scanner is written (`mods/shop/src/scan.h`, `scan.cpp`; switch
`"map_scan"` in `shop.json`, on by default) and was tried in the game in runs
18 and 19 (F-0041): an area of radius 300 m (25 tiles, 0.68 s a tile, the
player put back to the centimetre and unfrozen), looked at in the editor, then
the whole map. The editor reads the tiles as they come.

The whole map was measured in one run on 14 December 2026 (F-0042): 10,258
stops in 125 minutes (0.73 s a stop), 9,762 tiles with ground, 496 empty, no
event; the box is x -9856 to 2688, y -7808 to 9856. A second request for the
whole map finds nothing to visit and ends at once. After that long scan the
player did not react to keys until the game was started again (F-0043, seen
once, cause unknown): **start the game again after a whole-map scan before
playing.**

## Where the tiles live

`%LOCALAPPDATA%\VodkaEdit\map\` on the owner's PC. Never in the repository, a
package or the mod's folder: the tiles are measured from the owner's own game
and stay with them. Every user scans their own.

## Tile file

One file per square of 128 m: `t_<ix>_<iy>.vmt`, where `ix = floor(x / 128)`
and `iy = floor(y / 128)` in world metres (they can be negative).

| Offset | Type | Meaning |
|---|---|---|
| 0 | 4 bytes | `VMT1` |
| 4 | u32 | `n`: samples along one side (65 for a 2 m grid, 129 for 1 m) |
| 8 | f32 | `step` in metres; `(n - 1) * step` is 128 |
| 12 | f32 | reserved, 0 |
| 16 | f64 | world x of sample (0, 0): `ix * 128` |
| 24 | f64 | world y of sample (0, 0): `iy * 128` |
| 32 | `n * n` f32 | heights (world z), row by row: index `j * n + i` is at `x0 + i * step`, `y0 + j * step`. NaN: no ground was found there |

Little-endian. A file is written to a temporary name and renamed, so a reader
never meets half a tile. A finer scan of the same square replaces the file.

## Asking for a scan (editor to mod): `scan.json` in the mod's folder

```json
{ "format": 1, "seq": 3, "active": true,
  "cache": "C:\\Users\\me\\AppData\\Local\\VodkaEdit\\map",
  "center": [-461.0, 1223.5], "radius": 192, "step": 2.0 }
```

The mod scans every tile that touches the circle, nearest first, and only
while the player is in the world. `"active": false` or no file stops it.
`radius` is at most 1024 and `step` one of 1, 2 or 4.

What the mod reads besides (additions of 14 December 2026):

- `"seeds": [[x, y], ...]`, optional: more places to start from, besides
  `center` (at most 4 000; others are left out). For the whole map, the places
  where a coarse survey found land (F-0040), so islands are found too.
- `"per_frame"`, optional: samples asked per frame, 64 to 4 096 (1 024 if
  not given; F-0040: about 9 ms of a frame).
- `cache` must be a full path and must not lie inside the mod's folder; the
  mod makes it when it is missing.
- An active `scan.json` that the mod finds when it starts (a new game) is
  carried out; tiles already there are skipped, so this resumes a scan. A
  scan whose `seq` was already carried out in this game is not started again.

How the mod goes about it, for the area and the whole map alike:

- **The player is moved.** The game keeps the shape of the world loaded only
  about 150 m around the player (F-0040), so for every tile the player is
  frozen and put over the tile's centre, 60 m above the ground known next
  door (the mean of the neighbours' median heights; never below 60 m over
  the sea). When the ground below does not answer within 6 s, 150 m higher
  and 150 m lower are tried too (not over open water next to low ground),
  and then the tile counts as empty. When the centre answers, the mod waits
  up to 1 s for three of the four corners, then asks every sample from z 1 500
  (roofs, not floors), 1 024 a frame. Samples without an answer are asked
  again at once 5 cm beside the grid point (a point exactly on a boundary of
  the game's collision cells, seen at x −512, misses both), and when more
  than 2 % are still missing, once more 0.8 s later.
- **The order is a flood.** It starts at the tile of `center` and the tiles
  of the seeds and goes on to the eight neighbours of every tile that had at
  least one answer (seabed counts). A tile without ground is visited, but its
  neighbours are not: the player is never held more than one tile past the
  last ground, so not over open sea for long (the game kills a frozen player
  there). In an area only tiles that touch the circle come in, nearest the
  centre first; on the whole map the next tile is the queued one nearest the
  last. No tile outside the map's box (x −10 500 to 2 600, y −7 800 to 10 300,
  F-0040) is ever visited.
- **What is known is skipped.** A tile file with the same or a finer `step`
  counts as ground and is not visited again (its neighbours come in at once);
  a coarser one is measured again and replaced. Tiles that were visited and
  had no ground are kept in `scan-empty.txt` in the tile folder (a line
  `ix iy` each, `#` starts a comment) and skipped by later scans; delete the
  file to have them visited again. The editor ignores this file.
- **The player is watched.** A player killed (health 0) or found more than
  15 m from where they were put is an event: counted, written to the log and
  the state's `note`; the mod waits until the player is alive and still,
  freezes them again and tries the tile once more (a second event there makes
  it empty). After three events the scan stops.
- **The player is put back** when the scan is done, is stopped
  (`"active": false`, no file, another `seq`), or the mod stops or is
  unloaded: frozen, moved to where they stood, and once the ground there
  answers (at most 30 s, 5 s when the mod is leaving) set down at the same
  heading, 0.4 m above the ground, and unfrozen. The mod then watches that the
  player comes down. If they still hang after 1.5 s it unfreezes them again,
  three times at most, and then says in `note` that the game must be started
  again (F-0043). A scan never freezes or moves the player unless a
  `scan.json` asked for one.
- **The tile folder is listed, not opened**, when a scan begins: the step of a
  tile is told from the size of its file. Opening ten thousand tiles took 13 s
  to over a minute, and the mod stood still meanwhile (F-0042). The ground
  level of the tiles beside a stop is read from their files at that stop.
- **Never start over open sea**: the game kills a frozen player there after
  about 9 s. `center` and `seeds` belong on land.

### The whole map

`"all": true` in `scan.json` asks for the whole map; `radius` is then ignored and `center` only says where to start. The game keeps the shape of the world loaded only around the player, so the mod moves the player over the map stop by stop, scans what is loaded there, and puts the player back where they stood when it is done or stopped. While that runs the game cannot be played. The state file then also carries `"stops_total"`, `"stops_done"` and `"player_moved": true`.

A scan can be stopped and asked for again: tiles already written with the same or a finer `step` are skipped.

### The overview

For the whole map the editor does not draw every tile at full detail. It keeps full tiles near the camera and one coarse mesh of everything, which it builds itself from the tiles (`overview.vmo` in the same folder; the editor's own file, rebuilt when tiles change).

How it is shown: the editor guesses from the heights alone what each sample is. The bare ground is the lowest surface within about 24 m; samples 2 m or more above it are buildings (flat or smooth tops, walls round them, or very tall) or plants (rough, small). Samples below sea level are water. Near the camera every 2 m sample is a flat-topped cell with vertical walls where neighbours differ by more than 1.2 m, so buildings are boxes and hills stay smooth. The overview has one cell every 16 m (water, building or ground, with the average colour of the tile's samples of that kind), and the sea is a flat surface at z = 0 that also fills the squares without tiles.

Sea level: the editor draws the sea at z = 0. Measured on the scanned map (41 million samples): water reached from the open sea (squares without tiles and the map's edge) grows smoothly with the level up to +0.8 m, and the first large pieces of flat land go under at +0.9 m and +1.6 m, with town ground at about +2 m. So the waterline is below +0.8 m, and 0 fits. Below 0 there are also about 2.4 million samples inland, mostly beds deeper than 3 m (rivers, canals, harbours cut off by bridges in the scan), so every sample below 0 counts as water, not only those joined to the open sea. The deepest sample is the sea floor at -299 m. NaN (0.56 % of the samples) lies mostly beside town ground, so it means a hole, not sea.

## The answer (mod to editor): `scan-state.json`

```json
{ "format": 1, "seq": 3, "active": true, "in_world": true,
  "tiles_total": 16, "tiles_done": 5, "last_tile": [-4, 9], "note": "" }
```

Written when it changed, at most twice a second. The editor loads a tile when
`tiles_done` grows.

What the mod writes besides (additions of 14 December 2026; the editor ignores
fields it does not know):

```json
{ "format": 1, "time": "2026-12-14T01:16:39Z", "seq": 3, "active": true, "in_world": true,
  "all": true, "step": 2, "tiles_total": 377, "tiles_done": 99, "last_tile": [-75, 6],
  "stops_total": 352, "stops_done": 74, "player_moved": true,
  "tiles_written": 70, "tiles_empty": 4, "tiles_skipped": 25, "queued": 277,
  "events": 0, "seconds_per_stop": 0.79, "eta_s": 8792, "note": "" }
```

- `active`: a scan is running now (false once it is done or stopped; the
  request's own `active` is in `scan.json`).
- `tiles_done`: tiles decided: written, found empty, or skipped as known.
  `tiles_total`: in an area, every tile that touches the circle (in the map's
  box); on the whole map, the tiles known so far (decided, queued and the one
  being visited). When an area scan is done `tiles_done` equals
  `tiles_total`, and `note` says how many tiles of the circle were not reached
  (no ground next to them).
- `stops_total`, `stops_done`: whole map only (`"all": true`). A stop is one
  visit of the player to a tile; `stops_total` is the stops done plus those
  queued, so it grows while the flood finds land, and equals `stops_done`
  at the end.
- `player_moved`: the player is frozen or away from where they stood (area
  scans move the player too).
- `tiles_written`, `tiles_empty`, `tiles_skipped`, `queued`: this scan's
  files, tiles visited without ground, tiles known before, tiles waiting.
- `events`: the player killed or moved by the game during this scan.
- `seconds_per_stop`: the mean time of a visit so far; `eta_s`: a rough time
  left, the queue plus (whole map) three quarters of the box's untouched
  tiles at that pace; −1 while unknown.
- `note`: why the file is not used, why nothing runs (no world, the mod's
  world side not up), the events, why a scan stopped, `done`.

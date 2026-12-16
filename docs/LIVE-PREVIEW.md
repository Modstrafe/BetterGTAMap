# Live preview: the editor's place, shown in the running game

What you lay out in MapMaster Studio appears in the running game at once, so the game
itself is the 3D view of the place. The link is two small files in the mod's
folder (`<game>\mods\VodkaShop\`), next to `live.json`. Nothing else is shared:
no network, no memory of another program.

| File | Written by | Read by | Meaning |
|---|---|---|---|
| `preview.json` | the editor | the mod | the place being edited, as it is in the editor now (saved or not) |
| `preview-state.json` | the mod | the editor | what the mod did with it |
| `live.json` | the mod | the editor | where the player stands (already there) |

Both sides write a file whole, to a temporary name in the same folder, and
rename it over the old one. A reader that meets a file it cannot parse keeps
what it had and tries again at the next change.

State (13 December 2026): both sides are written and tested apart. The mod's
side ran in the game on 13 December with files written the way the editor
writes them (put up, move, remove, turn, an owned place, "go", the end of a
preview). The editor's own switch has not been used with the game yet.

## `preview.json` (editor to mod)

```json
{
  "format": 1,
  "seq": 17,
  "active": true,
  "id": "workshop-yard",
  "position": [1234.5, -678.9, 21.3],
  "go": 0,
  "props": [
    { "key": "7", "model": "prop_am_table_dining_01a", "offset": [1.5, 0.0, -1.0], "heading": 90.0 }
  ]
}
```

| Field | Type | Meaning |
|---|---|---|
| `format` | number | 1. Any other value: the file is ignored. |
| `seq` | number | Grows by one with every write of one editor session. The mod repeats it in its state file, so the editor knows which version the state belongs to. A value lower than the last one means a new editor session; the mod accepts it. |
| `active` | bool | `false`: remove every preview prop. The same as no file. |
| `id` | text | The id of the place being edited. May be an id the mod does not know (a new place). |
| `position` | 3 numbers | The place's position in the world, as in the premises file. |
| `go` | number | A counter. When it differs from the last value the mod saw **and** is not 0, the mod moves the player to `position` once (the same move as "Set Destination" of an owned place). The first file the mod reads after it starts never moves the player. |
| `props` | list | The props of the place. |
| `props[].key` | text | Any text, unique in the file, stable for one prop while the editor runs. Not stored in the premises file. |
| `props[].model` | text | The game's model name, as in the premises file. |
| `props[].offset` | 3 numbers | Metres from `position`, world axes, exactly as in the premises file (the mod adds it to `position`, nothing else). |
| `props[].heading` | number | Degrees, about the vertical axis; the mod turns the prop to it (SET_ENTITY_HEADING) and again whenever it changes. |

Limits, so a broken file cannot flood the world: at most 200 props (the rest
are left out and counted in the state's `note`), model names of at most 64
characters from `a-z 0-9 _` (others fail with an error text), every offset
within 500 m.

### What the mod does with a new version

For every `key`:

- new key, or a key whose `model` changed: the old prop (if any) is removed and
  a new one asked for;
- same key and model, position moved by more than 1 mm: the prop is moved
  (SET_ENTITY_COORDS), not rebuilt;
- key no longer in the file: the prop is removed.

A change of `id` removes everything and starts again. While a preview is
active for an **owned** place whose saved props stand in the world, the mod
takes those down, and puts them up again when the preview ends, so nothing
stands twice.

The preview never changes a premises file, the catalog, the ownership record or
a save. What is saved in the editor reaches the Real Estate app at the next
game start, as before.

## `preview-state.json` (mod to editor)

```json
{
  "format": 1,
  "time": "2026-12-13T21:05:11Z",
  "seq": 17,
  "active": true,
  "id": "workshop-yard",
  "in_world": true,
  "shown": 1, "loading": 0, "failed": 0,
  "props": [ { "key": "7", "state": "shown" } ],
  "note": ""
}
```

| Field | Meaning |
|---|---|
| `seq` | The `seq` of the preview file this state answers. |
| `in_world` | `false` while the player is not in the world (menu, loading) or the mod's world side is not up: props are asked for once it is. |
| `props[].state` | `loading` (asked for, not there yet), `shown`, `failed` (with `error`: a short text, for example an unknown model). |
| `note` | One short line for the editor's status bar; empty when there is nothing to say. |

Written when it changed, at most twice a second, and removed when the mod
stops. The editor treats the mod as alive by `live.json` (fresh within 5 s), as
before; a state file without a fresh `live.json` is stale.

## Switches

`shop.json`: `"live_preview": true` (default). With `false` the mod never reads
`preview.json`.

## What it does not do yet

- Tilt props or scale them (turning about the vertical axis works).
- Doors and vehicles.
- Keep the preview after the game is closed: the game does not save the props,
  and the mod builds only what is in the saved premises files at the next
  start.

# Modding guide

How to sell properties in the game's own phone app "Real Estate", describe them in premises files, add shops and goods to VodkaShop's catalog, describe a build of the game, and start a mod of your own. None of the first four needs a compiler: they are text files.

## Where the mod shows up

In the game VodkaShop shows nothing of its own: no window, no phone, no prompt line, no key. It adds its properties to the end of the list in the game's own phone app "Real Estate" and sells them with the game's own "Buy" sheet. That is the only place a player sees it.

The mod also has a phone of its own, drawn by the SDK (`sdk/include/vmod/phone.h`). VodkaShop creates it only when the program that loaded the DLL exports `vmod_test_host`. The test host (`tests/host/host.cpp`, run by `tools\test.ps1`) does; the game does not, and no setting turns it on (`mods/shop/src/dllmain.cpp`). So everything below that is about the look of that phone, its keys and its menus matters in the test host only. Each such place says so.

What works in the game today (VodkaShop 0.6.3 on game build 1.0.2.1, `b99f876b74d4a77f`, 13 December 2026):

- properties (`"type": "property"`) are listed in Real Estate, bought with the money in the player's pocket, and recorded as owned;
- an owned property gets its props (furniture, tools and other objects of the game) put up at every start of the game;
- "Set Destination" and "View on Map" on a listing move the player to the property.

Vehicles and other goods are not shown or sold in the game yet (see "Known gaps" below).

## The files

In the repository they are in `mods\shop\data\`; installed, they lie in `mods\VodkaShop\` beside `VodkaShop.dll`. The mod reads them at every start of the game, so a change needs a restart of the game (or a hot reload, [DEVELOPMENT.md](DEVELOPMENT.md)) and nothing else.

| File | Who writes it | What it holds |
|---|---|---|
| `shop.json` | the player | settings: save slot name, paying without known money, the live position, how the game's module is recognised, the save backup; and the test host's keys |
| `catalog.json` | the player, a package's author | the shops (`apps`) and their goods, among them the properties |
| `premises\*.json` | the premises editor, or you | one property per file, added after `catalog.json` |
| `theme.json` | the player, a package's author | test host only: how the mod's own phone looks |
| `images\*.png`, `*.jpg` | a package's author | pictures of properties, shops and goods; your own only |
| `builds\<build>.json` | the team | what the mod knows about one build of the game for its procs |
| `saves\<slot>.json` | the mod | what the player owns in that save slot |
| `backups\<time>\` | the mod | copies of the save folders; the last 5 are kept |
| `live.json` | the mod | where the player is, for the premises editor (when `live_position` is on) |
| `VodkaShop.log`, `VodkaShop.previous.log` | the mod | the log of this start and of the one before |

All of them are JSON in UTF-8. The mod's reader accepts `//` and `/* */` comments and a comma after the last element. The comments inside the shipped files are the reference for every key; this guide follows them.

A mistake in `catalog.json` does not stop the mod: the entry (or the bad part of it) is skipped and the log says why in a line that starts with `catalog:` (for example `vehicle "car.x" needs "model" or "model_hash"`). Look at `mods\VodkaShop\VodkaShop.log` after every change.

## Sell a property in the game's Real Estate app

A property is an item of `catalog.json` with `"type": "property"`, inside any shop of `"apps"` (the shop itself matters only in the test host), or a premises file (next section). This is the first one of the shipped file, shortened:

```jsonc
{ "id": "prop.bayside_yard", "name": "Bayside Workshop Yard", "type": "property", "price": 4500,
  "place": "Bayside", "picture": "images/premises-yard.png",
  "position": [-461.0, 1223.5, 3.1], "heading": 0,
  "props": [
    { "model": "prop_am_workbench_metal_01a", "offset": [0.7, 6.5, -1.1] },
    { "model": "prop_am_compressor_01a",      "offset": [-1.5, 4.8, -1.0] }
  ],
  "description": "A paved yard by the safehouse, fitted out as a workshop." }
```

| Key | Meaning |
|---|---|
| `id` | unique in the whole catalog, premises files included. It is what the ownership record stores: change it and the player no longer owns the property |
| `name` | the first line of the listing |
| `price` | a whole number, 0 or more; an item without a valid price is skipped. 0: free |
| `place` | meant for the listing's second line, e.g. `"Bayside"` (today that line shows the game's own text: see "Known gaps") |
| `picture` | the listing's picture, a file in the mod's folder (`"images/premises-yard.png"`). `image` is used when there is no `picture` |
| `position` | `[x, y, z]` in the game's world. Left out, or `[0, 0, 0]`: the property has no place yet, so it gets no props and "Set Destination" does nothing |
| `heading` | degrees. Read and kept for later: nothing turns the player yet |
| `props` | the props put up once the property is owned: `[{"model": "...", "offset": [dx, dy, dz], "heading": 0}]`; with `"swing"` one is a door (below) |
| `unlock` / `unlock_hash` | only for the build file's `property.unlock` proc; a property sold in Real Estate needs none |

`subtitle`, `glyph` and `description` are shown by the test host's phone only.

### What happens in the game

1. About 2.5 to 3 minutes after the game started, the mod has hooked the Real Estate app; the log says `estate: ready: our listings are in the Real Estate app from its next opening`. If the app was open before that, close it and open it again.
2. The mod's properties are at the end of the app's list: those for sale, and those the player owns.
3. Choosing one puts up the game's own sheet: "Buy ($N)", "Set Destination", "View on Map". An owned property's sheet has no "Buy".
4. "Buy" pays from the pocket (below), writes the property into `saves\<slot>.json`, and puts its props up a moment later. A purchase that is refused closes the sheet and changes nothing; the log says why (`estate: prop.x was not bought: not enough money: $3,000 for $4,500`).
5. "Set Destination" and "View on Map" both move the player to the property at once (0.3 m above its `position`, so the character drops onto it). The game knows no script command for a map waypoint that the mod could use.

### Paying

- The price is taken from the pocket (the cash the character carries), not from the bank.
- The pocket must hold **more** than the price: the game's own take function always leaves at least $1. The game keeps at most $20,000 in the pocket, so a property of $20,000 or more cannot be paid for.
- **The order of a purchase** (`mods/shop/src/purchases.h`; unit tested, not yet seen in the game in this form):
  1. Buy is pressed: the mod only looks (is it for sale, not owned, not being bought, is there more money than the price).
  2. The purchase is written into the ownership record as `pending` and flushed to the disk. If that fails, nothing is charged and nothing is owned.
  3. Only then is the game asked for the money. The game books it a moment later.
  4. Taken: the record is written again as `owned`. Refused before the game took anything: the pending entry is removed and the listing is for sale again at the app's next opening.
- The log says how it ended: `estate: <id> bought for $4,500 (charged): ...`, or `estate: <id> was NOT bought: ...`.
- A run that ends between steps 2 and 4 leaves a pending entry. The next start makes it owned and says so in the log (`the last run wrote this purchase down and did not finish it`). The rule is that the mod never keeps money without giving the property; rarely this gives a property that was not paid for. The same rule applies when the game accepted the take but no balance was seen to move within 3 s.
- One property is never charged twice: a second Buy while the first is under way is refused.
- An ownership record that cannot be read at the start is kept as it is (plus a copy `*.unreadable-<time>`), and nothing is sold until it is repaired or moved away.
- When the mod cannot read the money at all, `"buy_without_money"` in `shop.json` decides: `false` (the default) refuses the purchase; `true` records the property anyway and the log says the price was NOT charged.
- The ownership record belongs to the mod, not to the game's save. It is kept per slot name (`"slot"` in `shop.json`), which you set by hand; loading an older save of the game does not take a property away.

### Position and props

- A `position` is where a standing character's middle is: its `z` is about 1.0 m above the ground. `live.json` (below) and the premises editor give positions in that form.
- An `offset` is in metres along the world's axes (x, y, z), from the property's `position`. A prop's own `heading` (degrees) turns the prop about the vertical axis once it is in the world (SET_ENTITY_HEADING; tried in the game through the live preview on 13 December 2026, not yet with a bought property).
- **A prop does not fall.** It stays at the height it is put at until something touches it. A prop that should stand on the ground needs `dz` = -1.0; on sloping ground a little more or less (the shipped yard uses -1.0, -1.1 and -1.2 because it slopes down to the street).
- A prop with `"swing"` is a door of one's own: `{"hinge": [-0.5, 0], "edge": [0.5, 0], "angle": 90, "radius": 2, "both": true}`. `offset` and `heading` are the closed door. `hinge` is the upright edge it turns about and `edge` the free one, in metres from the model's origin along its own axes (required, 0.3 to 10 m apart). `angle`: how far it opens, 10 to 170 degrees, against the clock seen from above, below 0 the other way. `radius`: how near to the middle of the closed door the player comes, 0.5 to 15 m. `both`: away from the player, whatever the sign. In a file with a `swing` that is wrong the object is put up and does not open; a package with one is refused. Switch: `door_leaves`; without it the door stands open. Not yet seen in the game.
- Use only model names somebody has seen working in the game. The 18 that were verified are in `editor/data/props.json` (entries with `"tried": true`). A model that does not work shows in the log: `premises: prop.x: <model> could not be put up: <reason>`.
- The props of every owned property with a position are put up at every start, once the player is in the world; with `prop_streaming` on, when the player comes near them. When the mod is unloaded during a hot reload it removes them; any it could not remove stay until the game is restarted.

### Limits

- At most 16 of the mod's listings (properties for sale plus owned ones, from `catalog.json` and premises files together). More are left out: `estate: more than 16 listings: prop.x is left out`.
- At most 32 pictures per run of the game. Every picture is scaled to exactly 512 x 512 pixels, so use square pictures. A listing without a picture, or with one that cannot be read, shows the picture of the app's first listing.

### Known gaps

- The count in the app's header ("N Properties Available") does not include the mod's listings.
- The listing's second line shows the game's own text, not the `place`.
- An owned listing shows an empty price line.
- Vehicles and items that are not properties are neither shown nor sold in the game yet. They work only in the test host, through the build file's procs.

## Premises files

The premises editor MapMaster Studio (in `editor\`, guide: [EDITOR.md](EDITOR.md)) writes one file per property into `mods\VodkaShop\premises\`. You can also write them by hand. The mod reads every `*.json` there at every start, after `catalog.json`, in name order (`mods/shop/src/catalog.cpp`, `add_premises_folder` and `add_premises_file`; every rule below has a test in `tests/unit/estate_tests.cpp`).

A complete small file, `mods\VodkaShop\premises\example_yard.json`:

```json
{
  "format": 1,
  "id": "prop.example_yard",
  "name": "Example Yard",
  "kind": "workshop",
  "for_sale": true,
  "price": 3000,
  "place": "Bayside",
  "picture": "example_yard.png",
  "description": "A small yard with a workbench.",
  "position": [-455.0, 1230.0, 3.4],
  "heading": 0,
  "props": [
    { "model": "prop_am_workbench_metal_01a", "label": "Workbench", "offset": [1.0, 2.0, -1.0], "heading": 0 }
  ],
  "doors": [],
  "notes": ""
}
```

The position here is only an example: take yours from `live.json` or from the editor.

| Key | Meaning |
|---|---|
| `format` | the number `1`. Required |
| `id` | required; only letters, digits, `.`, `_` and `-`. It must not be taken by `catalog.json` or by a file read earlier |
| `name` | required, not empty |
| `for_sale` | `true` or `false`; `true` when left out. `false`: the property is known but not offered; it is listed (and gets its props) only if the player owns it already |
| `price` | a number, 0 or more, rounded to whole dollars. Required unless `for_sale` is `false` |
| `place`, `position`, `heading` | as in the catalog (previous section) |
| `picture` | relative to the premises file's own folder (`premises\example_yard.png`), not to the mod's folder. No `picture`: no picture |
| `description` | kept with the item; shown only by the test host's phone |
| `props` | as in the catalog; `label` is the editor's name for the prop |
| `kind`, `doors`, `notes`, a prop's `label` | written by the editor and kept in the file; the mod does not use them yet. Other unknown keys are ignored too |

A premises file is all or nothing. The mod skips the whole file when:

- it cannot be read, is not JSON, or is not a JSON object;
- `format` is missing or is not the number 1 (the text `"1"` is not);
- `id` is missing, empty, holds other characters, or is taken;
- `name` is missing or empty;
- `for_sale` is not `true` or `false`;
- `price` is missing, not a number, or below 0 (while the property is for sale);
- `position` or a prop's `offset` is there but is not three numbers;
- a prop has no `model`.

(In `catalog.json` the same position and prop mistakes only drop the bad part; in a premises file they drop the file.)

The log says what happened to each file:

```
[warn] premises: example_yard.json skipped: "price" is not a number of 0 or more
premises: 3 file(s) in C:\...\mods\VodkaShop\premises: 2 loaded, 1 skipped
```

A missing `premises` folder is not an error: the summary then says 0 files. In the test host's phone a premises property joins the first shop that sells a property, or a new shop "Real Estate" when there is none.

## Packages: one file from a creator

A creator's work travels as one `.mmgta` file. Files called `.vodka`, the first name of the same format, work just as well. The player puts it into `mods\VodkaShop\packages\` (or lets the editor do it: `VodkaEdit --package install <mod folder> <file>`) and starts the game; while it runs, the package is noticed within a few seconds. Nothing else is edited or registered by hand.

A package is a ZIP archive whose entries are stored, not compressed, so any ZIP tool opens it:

| Entry | Content |
|---|---|
| `manifest.json` | id, name, version, creator, the least version of the mod, the builds of the game it was checked with, the capabilities it requires and the ones it uses when it can, dependencies, conflicts, and the size and SHA-256 of every other entry |
| `commerce/properties.json` | `{"properties": [...]}`: premises as described above, the picture named as `photography/<file>.png` |
| `photography/*.png` | listing pictures |
| `doors/definitions.json` | door plans. The mod does not act on them yet and says so. |
| `interiors/transitions.json` | entrances that move the player (below) |

It carries the creator's own text and pictures. Models are named, never included.

At the start of the game the mod reads every `*.mmgta` and `*.vodka` in the folder, in name order, and writes what it did to `mods\VodkaShop\packages-state.json` and the log:

```
packages: ann.yard.vodka (ann.yard 1.0.0 by Ann) is in: 1 property(ies)
[warn] packages: ann.yard.vodka: doors/definitions.json: the door plan(s) in it are not applied: ... (door.access) is unknown ...
[warn] packages: b.vodka (b.thing 2.0.0 by Bob) was refused: it requires something this version of the mod cannot do: ...
packages: 2 in C:\...\mods\VodkaShop\packages: 1 in, 1 refused, 0 switched off
```

A package is taken whole or refused whole. It is refused when the file is damaged or was changed after it was made, when it needs a newer mod, when it was made for another build of the game, when a capability it requires is not usable, when a package it depends on is missing, when it conflicts with one that is active, or when one of its ids is already taken (by the catalog, a premises file or an earlier package).

`packages-state.json` says for every file the `state` (`active`, `refused`, `disabled`), the `reason` for a person, and for a program the `code` and `with`, the ids of the packages that are the reason:

| `code` | Refused because |
|---|---|
| `unreadable`, `damaged` | the file cannot be read, or is not what its maker wrote |
| `runtime`, `game_build`, `capability` | it needs a newer mod, another build of the game, or something that is not usable in this run |
| `content` | a property, picture or entrance in it is wrong |
| `same_package`, `older_version` | another file holds the same package, or a higher version of it |
| `dependency` | a package it needs is missing, too old, switched off or itself refused |
| `cycle` | packages need each other in a ring; `with` is the ring |
| `conflict` | it and another say they cannot be used together; the first by file name stays |
| `property_taken` | a property in it is already there; `with` is the package it came from, when it came from one |

**Dependencies and conflicts** are in the manifest: `"dependencies": [{"id": "ann.base", "version": "1.2.0"}]` (the least version) and `"conflicts": ["bob.yard"]`. The order of the files does not matter for a dependency.

**While the game runs** (`package_live_reload`) the mod looks at the folder every 2 seconds and reads it once it has stopped changing. Listings, objects and entrances follow; ownership and money are not touched; during a purchase it waits.

**Updates** (`package_updates`): of two files with the same id the higher version is used. A copy of each package that worked is kept in `packages\.previous\`; when its file is damaged or refused later, that copy is used and `"previous": true` says so. Removing the file removes the copy.

To switch a package off, move it into `packages\disabled\`; to remove it, delete the file. Both take effect as above, or at the next start with live reload off. What the player bought stays in the ownership record: a package that comes back returns the property and does not charge again.

The limits: 32 MiB a file, 8 MiB an entry, 16 properties a package, 256 objects and 8 entrances a property.

### Transitions: `interiors/transitions.json`

An entrance moves the player to a spot elsewhere, and from there back. It is always called a transition: the player is moved, nobody walks through a door. Not yet seen in the game.

```json
{ "transitions": [
  { "property": "prop.ann_yard", "id": "front", "label": "Front door", "access": "owner",
    "entrance": { "offset": [4, 0, 0],   "heading": 90, "radius": 1.2 },
    "inside":   { "offset": [0, 0, 40],  "heading": 0 },
    "exit":     { "offset": [0, -3, 40], "radius": 1.2 } } ] }
```

- `offset` is in metres from the property's `position`, at the height of a standing person's middle, as `position` is.
- `heading` is where the player looks after the move: out of the entrance on the way back, into the room on the way in.
- `access` is `owner` (the default) or `everyone`. The way out is open to everyone.
- Without `exit` the way out is where the player arrived. `radius` is 0.5 to 5 m, 1.2 when left out.
- The player has to stand in the circle for 0.7 s. After a move nothing happens until they have stepped out of every circle.
- The objects around the other end are put up first; when they are not there in 15 s, the player is not moved. Whoever falls after arriving is put back, and the entrance is not used again in that run.
- One wrong entrance makes the package refused whole: a wrong place would drop the player somewhere.

In a premises file the same entries, without `property`, are the property's `"transitions"`. A package lists `interior.transition` under what it uses when it can; with the switch off the property still comes, without its entrances.

## What the mod can do: `capabilities.json`

`sdk/data/capabilities.json` lists every capability with a status (`verified`, `experimental`, `unverified`, `unsupported`, `blocked`, `unknown`), the evidence, and what to know. The table is built into the mod and the editor; [CAPABILITY_MATRIX.md](CAPABILITY_MATRIX.md) is generated from it.

A package may be activated only when everything it requires is `verified`, `experimental` or `unverified`. `unknown` means nobody has tried, and counts as not usable.

When the game starts, the mod writes the table as it holds in that run to `mods\VodkaShop\capabilities.json`: on another build of the game, without the native runner, without the bridge to the Real Estate app or with a feature switched off in `shop.json`, the capabilities that depend on it are turned off, each with the reason. The editor shows that report ("Capabilities" in the top bar, or `VodkaEdit --capabilities <mod folder>`).

To change a status, edit the JSON, give the finding as evidence, and run `VodkaEdit --capabilities --markdown > docs\CAPABILITY_MATRIX.md`. A test fails when the two differ.

## The live position: `live.json`

With `"live_position": true` in `shop.json` (the default), the mod writes `mods\VodkaShop\live.json` for the premises editor (`mods/shop/src/live.cpp`). It is one line:

```json
{ "time": "2026-12-13T19:50:01", "in_world": true, "position": [-461.000, 1223.500, 3.100], "heading": 123.40 }
```

| Field | Meaning |
|---|---|
| `time` | the PC's local time of the write |
| `in_world` | whether the position is current |
| `position` | `[x, y, z]` of the player, in the form a property's `position` takes (z about 1 m above the ground) |
| `heading` | the player's heading in degrees, 0 to 360 |

- The file appears once the mod has set itself up in the game (the same few minutes as the Real Estate listings). The mod looks where the player is four times a second and writes the file at most twice a second when the player moved more than 5 cm or turned more than 1 degree, and every 2 seconds anyway, so `time` shows that the game is alive.
- `in_world` is `false` while the game runs no script that could answer (loading screens, menus, a paused game: no answer within 2 seconds), when the mod could not hook the game's script commands at all, or when the player has no position. The file then keeps the last known `position` and `heading`.
- The file is removed when the mod is unloaded and when the game ends. After a crash it can stay behind; its `time` then no longer changes.

### `preview.json` and `preview-state.json`: the editor's live preview

While the game runs, the editor writes the place being edited to `preview.json` in the mod's folder and the mod puts it up in the world at once, answering in `preview-state.json`. The fields and rules are in [LIVE-PREVIEW.md](LIVE-PREVIEW.md). Switch: `"live_preview"` in `shop.json` (default `true`). The preview changes no premises file, no ownership and no save.

## Settings: `shop.json`

These are all the settings the mod reads (`load_settings` in `mods/shop/src/dllmain.cpp`). A setting left out keeps the default.

| Setting | Default | Meaning |
|---|---|---|
| `language` | `"en"` | `"sk"` or `"en"`. Test host only: the texts of the mod's own phone (the log is always English) |
| `slot` | `"default"` | the ownership record is `saves\<slot>.json`. The mod cannot ask the game yet which save is loaded; if you play several saves, switch it by hand |
| `buy_without_money` | `false` | when the money cannot be read: `false` refuses the purchase, `true` records it without charging it (for tests) |
| `prop_streaming` | off when left out; shipped off, because making everything at the start is what was seen to work: `{"on": false, "make_within": 120, "remove_beyond": 160, "max_live": 256}` | the objects of owned properties are made near the player and taken away far from them, nearest first. Off: all at the start, for good |
| `interior_transitions` | off when left out; shipped `true` | entrances that move the player |
| `door_leaves` | off when left out; shipped `true` | objects with `"swing"` open when the player comes near; off: they stand open |
| `package_live_reload` | off when left out; shipped `true` | packages are noticed while the game runs |
| `package_updates` | off when left out; shipped `true` | the higher version wins; the last copy that worked is kept |
| `live_position` | `true` | write `live.json` for the premises editor |
| `title` | `{"module_prefixes": ["larp-image-"], "min_size_mb": 32, "settle_ms": 5000}` | how the game's module is recognised, and how long the layer is given to place its own patches before the mod looks at the code |
| `save_backup` | `{"enabled": true, "keep": 5, "folders": [...]}` | which save folders are copied to `backups\<time>\` before the mod can change anything the game will save, and how many copies are kept. The originals are only read. For the build whose Real Estate app the mod sells in, the copy is made at every start of the game, before the part that takes money and places props is started (once per game, not again when a build is swapped in). For any other build it is made only when the build file has a tick and a proc that can run |
| `keys` | F4 to open, the arrows, Space/Enter, Ctrl/Backspace, Esc, and the number pad | test host only: the keys of the mod's own phone (`toggle`, `up`, `down`, `left`, `right`, `select`, `back`, `close`: one key or a list of up to three; `need_foreground`: keys count only while the game's window is in front) |
| `pad` | `{"enabled": true, "toggle": ["LB", "RB", "DPAD_DOWN"]}` | test host only: the controller for the mod's own phone |
| `game_phone` | `{"enabled": true, "key": "G", ...}` | test host only: the prompt line and key that open the mod's own phone from the home screen of the game's phone (`enabled`, `key`, `exit_key`, `open_key`, `prompts`, `rows_below`, `label`); it also needs the build file's `game_phone` part |

Leave `title` and `save_backup` as they are unless you know why you change them. The shipped `shop.json` has neither `keys`, `pad` nor `game_phone`: the defaults serve the test host.

## Shops and items in the catalog

Every entry of `"apps"` in `catalog.json` is one shop. In the game only its properties are used (above). In the test host each shop is an icon on the home screen of the mod's own phone, and everything below decides how it looks there. This is the third shop of the shipped file:

```jsonc
{
  "id": "jeweller",
  "name": "Jeweller",
  "style": "app",
  "tagline": "Watches and jewellery",
  "glyph": "star",
  "color": "#D97706",
  "items": [
    { "id": "gem.example_watch", "name": "Sample: watch", "type": "item", "price": 9500,
      "proc": "item.give", "inputs": { "item": "joaat:example_watch", "count": 1 }, "redeliver": false,
      "subtitle": "Steel · automatic",
      "description": "An example of goods that are neither a car nor a property." }
  ]
}
```

| Key of a shop | Meaning |
|---|---|
| `id` | unique among the shops |
| `name` | the label under the icon and the title of the shop |
| `categories` | tabs, each with `id`, `name` and `items`; or `items` for a shop without tabs |
| `style`, `address`, `tagline`, `glyph`, `icon`, `color` | test host only: `"app"` (dark, a coloured header) or `"web"` (light, an address bar showing `address`), a line under the title, the icon's symbol (`car`, `garage`, `house`, `estate`, `star`, ... or one or two letters) or picture, the shop's colour `"#RRGGBB"` |

`"currency"` at the top of the file is the sign the test host's phone puts before every price. An older shape of the file, with `categories` at the top level instead of `apps`, is still read: each category becomes a shop.

| Key of an item | Meaning |
|---|---|
| `id`, `name`, `price` | as for a property |
| `type` | `"vehicle"` (also when left out), `"property"`, or any other word |
| `model` / `model_hash` | for a `vehicle`: the game's model name (hashed the way the engine hashes names), or the hash itself as `"0x..."` |
| `proc`, `inputs` | for any other type: the proc of the build file that hands the item over, and what that proc takes |
| `redeliver` | `false`: the item cannot be called again after it was bought. `true` when left out |
| `image`, `glyph`, `subtitle`, `description` | test host only: the item's picture (about 16:10, 800 pixels wide is plenty), its symbol when it has no picture, the texts of its card and its page |

What the type does in the test host (through the build file's procs and the tick, neither of which works in the game yet):

- `vehicle` runs the proc `vehicle.deliver` with the input `model`.
- `property` runs the proc `property.unlock` with the input `key` (the value of `unlock` or `unlock_hash`), when it has one.
- Any other type must name its `proc` and give `inputs`. An input is a number, a text `"0x..."`, or `"joaat:name"` (the hash of a name, as the engine uses it).

**The shipped vehicles and the jeweller's watch are samples.** Their names say so ("Sample: ..."), and their `model` and item names are made up. The two properties are not samples: they stand beside the first safehouse in Bayside and use props from the verified list.

### Trying a purchase without a car

In the test host, or in the game once the tick and the money of the build file are mapped, the whole purchase through a proc can be tried with an item that hands nothing over:

```jsonc
// builds\<build>.json, in "procs":
"item.test": [ { "op": "log", "text": "test delivered" } ]
// catalog.json, in one of the shops:
{ "id": "test.nothing", "name": "Test", "type": "test", "price": 1, "proc": "item.test" }
```

### Seeing a shop without the game

Edit `tests\data\catalog.json`, run `tools\test.ps1` and look at the pictures in `build\stage\`. The tests count on the original goods and may then report failures, so put the file back afterwards. `tools\test.ps1` shows small windows for a few seconds ([DEVELOPMENT.md](DEVELOPMENT.md)).

## Pictures

- Put them into `mods\VodkaShop\images\` (in the repository: `mods\shop\data\images\`), PNG or JPG, and name them from the catalog: `"picture": "images/premises-yard.png"` for a listing in Real Estate. A premises file names a picture beside itself.
- A Real Estate picture is shown at 512 x 512: make it square.
- **Pictures must be your own**: no files of the game and nothing cut from them, no logos, no screenshots of its vehicles or places.

`tools\package.ps1` packs what is in `images\`; it refuses file types it does not expect and files over 8 MB.

## The look of the test host's phone: `theme.json`

Test host only: the game never shows this phone. `theme.json` sets where the phone stands, its size, colours, fonts, wallpaper, the number of icons in a row, whether it slides in, and how the key prompt lines look (`prompts`). Everything in it is optional; the comments in the shipped file describe every key. What `theme.json` cannot change is a change to `sdk/src/phone.cpp`.

## The build file: `builds\<build>.json`

What the mod knows about one build of the game for its procs is in one file, named after the build: the 16 hex digits in the name of the game's module (`larp-image-<build>.dll`). The shipped one is `builds\b99f876b74d4a77f.json`, build 1.0.2.1. The DLL only knows the names of procs, so a new finding is an edit of this file and a restart of the game.

The Real Estate sale does not use this file. It works through the SDK's own table of the game's script commands and functions (`vmod/native.h`, `vmod/world.h`) and the mod's `gamebridge.cpp`, each address checked against the bytes expected there. The build file is what vehicles, other goods and the test host's purchases go through, and in the shipped file most of it is still `todo`.

Its parts:

| Part | What it holds |
|---|---|
| `build`, `label` | the build's id and a readable name (`"1.0.2.1"`) |
| `tick` | where the mod gets to run on the game's own thread, once per frame |
| `game_phone` | where the state of the game's own phone is in memory; read only, and only for the test host's prompt line |
| `functions` | name: address of code the mod may call |
| `values` | name: `address`, `chain`, `type` of data the mod may read or write |
| `procs` | name: a list of steps, what the mod does with the functions and values |
| `known` | addresses already written down elsewhere; the mod does not read this part |

### How an address is written

| Form | Meaning |
|---|---|
| `{"pattern": "48 8B ?? ...", "offset": 0}` | a byte pattern that must be found exactly once in the game's code; `offset` moves the result. Preferred |
| `{"pattern": "...", "rip": {"at": 3, "len": 7}, "add": 0}` | the pattern points at an instruction with a relative address; the result is the address it refers to |
| `{"rva": "0x1234567", "verify": "48 83 EC 28"}` | a fixed offset from the start of the module; `verify` are the bytes that must be there. Holds for one build only |
| `{"abs": "0x..."}` | an absolute address, for experiments only |
| `{"todo": "what has to be found"}` | not found yet |

A pattern is searched in code only; `"section": "any"` searches everywhere. The numbers in these examples are made up.

A value has an `address`, a `chain` (the offsets in the order Cheat Engine shows them; empty: the value is at the address itself) and a `type` (`i32`, `i64`, `f32`, ...):

```jsonc
"player.cash": { "address": { "rva": "0xab56e38" }, "chain": ["0x10", "0x248"], "type": "i32" }
```

Again a made-up example. In the shipped file the address of `player.cash` is still a `todo`.

### The tick

```jsonc
"tick": { "kind": "callsite", "address": { "rva": "0x7c5ee1", "verify": "E8 1A 3A 3A 00" } }
"tick": { "kind": "entry", "address": { "rva": "0xb69900", "verify": "56 57 53 48 83 EC 20" }, "steal": 7 }
```

`callsite` hooks a `call` instruction; `entry` hooks a function's first `steal` bytes (5 or more). These two are the candidates written in the shipped file's comments; neither has been tried in the game, and in the shipped file the tick is empty (`"kind": ""`). In the running game the layer has already redirected the call at `0x7c5ee1`, so its `verify` does not match there; the `entry` candidate is the one to try first. A third kind, `"thread"`, runs the mod on a thread of its own: for experiments that only read values, never for calling the game.

Without a tick the procs never run and the mod copies no saves. (The Real Estate sale does not need the tick: it runs inside the game's own script calls.)

### Procs

A proc is a list of steps run in order on the game's thread, one or more per frame. The shipped file has `money.get`, `money.add`, `vehicle.deliver`, `property.unlock` and `item.give`. For example:

```jsonc
"money.add": [
  { "op": "read", "value": "player.cash", "into": "cash" },
  { "op": "add", "var": "cash", "expr": "$amount" },
  { "op": "write", "value": "player.cash", "from": "$cash" }
]
```

The steps (`set`, `add`, `fadd`, `neg`, `read`, `write`, `peek`, `poke`, `call`, `native`, `poll`, `wait`, `require`, `result`, `log`) and the expressions (`"$x"`, `"f32:1.5"`, `"0x1F"`, `"joaat:name"`, `"&buf+16"`, ...) are described at the top of [sdk/include/vmod/proc.h](../sdk/include/vmod/proc.h).

The shipped procs are written the way older games on the same engine expose the same things to their scripts. For this game that is an **assumption**: the order and number of arguments must be checked for every function that is found, and the proc changed if it differs.

### What a missing entry looks like

Every `todo`, and every proc that cannot run because of one, is reported in `VodkaShop.log`:

```
[warn] build file: function "cmd.create_vehicle": not found yet (script command handler: create a vehicle of a model at a position)
[warn] build file: value "player.cash": not found yet (static pointer that leads to the player's cash)
[warn] build file: proc "vehicle.deliver" cannot run: needs function "cmd.request_model"
[warn] tick: none in the build file
```

In the test host the "Mod status" app of the mod's own phone shows the same list.

### Filling one in

1. Find the function or value in the running game ([DEVELOPMENT.md](DEVELOPMENT.md)).
2. Record it as a finding in the knowledge base first ([CONTRIBUTING.md](../CONTRIBUTING.md)).
3. Replace the `todo` with an address. Check a `verify` against the game's file with `tools\peek.ps1` before you write it down; what is in memory can still differ.
4. Start the game. The log says whether a pattern was found once, several times or not at all, and the warning for that entry is gone.

## A new mod from the HelloVodka template

`mods/hello/hello.cpp` is the smallest mod there is, and the template. It changes nothing in the game and shows the three things every mod builds on:

1. the layer loads the DLL (a log line, written from a thread of the mod's own);
2. the game's module can be found, and which build it is;
3. a byte pattern can be looked up in the game's code.

Its log is `mods\HelloVodka\HelloVodka.log` beside the DLL, with the lines `loaded into ...`, `title found: build ...` and `pattern scan: ...`.

To start your own:

1. Copy `mods/hello` to `mods/<name>` and add a target to `CMakeLists.txt` the way HelloVodka has one:

   ```cmake
   add_library(HelloVodka SHARED mods/hello/hello.cpp)
   target_link_libraries(HelloVodka PRIVATE vmodsdk)
   set_target_properties(HelloVodka PROPERTIES PREFIX "")
   ```

2. In `DllMain` only start a thread and return: never work under the loader's lock. Mods load before the game does, so wait for its module with `vmod::find_title`, asking again until it answers, as `hello.cpp` does.
3. Keep the mod's files in a folder named after the DLL beside it (`mods\<Name>\`): the log, the settings, the data. Ask for it with `vmod::mod_home(instance)` in `DllMain`, as `hello.cpp` does; then the mod can also be hot reloaded.
4. Check every address of the game before you use it. Either put it into a `builds\<build>.json` of your own and read it through `vmod::Bindings`, or keep it in C++ for one build and check the bytes there first, as `vmod/native.h`, `vmod/world.h` and VodkaShop's `gamebridge.cpp` do. An address that is used unchecked is not acceptable.
5. Call functions of the game only on a game thread: inside the tick, or inside a job of the native runner (`vmod::native::run_in_script`). Never from a thread of your own.
6. Show nothing of your own in the game: no window, no overlay, no key of your own. Put what the player sees into the game's own interface, the way VodkaShop adds its listings to the Real Estate app (`mods/shop/src/gamebridge.h`). The SDK's phone (`vmod::PhoneView`, `vmod::PhoneOverlay`) is for the test host.
7. If a window of your own cannot be avoided (the probe's strip is one), never show it before `vmod::game_window_settled(<the game's window>)` says yes. A window that is visible while the game starts gets the game's picture and the game stays white (finding F-0018).
8. Export `vmod_shutdown` if the mod is to be hot reloaded ([kb/hot-reload.md](kb/hot-reload.md)).
9. Add the mod to `tools\test.ps1` and `tools\package.ps1`, and give it a player's readme.

### The SDK

The SDK's headers are in `sdk/include/vmod/`. Each begins with a comment that explains what it is for:

- `log.h`, `json.h`, `util.h`: the log, JSON with comments, small helpers.
- `title.h`: finding the game's module and its build, byte patterns, addresses.
- `call.h`, `hook.h`, `proc.h`: calling a function by its address, hooks (the tick), build files and procs.
- `native.h`: the game's script commands ("natives"). A native is found by its first bytes, its shape and the 64-bit id its code carries; the header holds the table for build 1.0.2.1 and checks each entry before use. Natives may be called only while a game script runs on the calling thread, so the header has a runner: it hooks one native that scripts call all the time (VodkaShop uses `PLAYER_PED_ID`) and runs your queued jobs inside its calls (`start_runner`, `run_in_script`, `stop_runner`). It also has a trace: code inside a hook writes lines there instead of to a file, and the mod's own thread puts them into the log.
- `world.h`: the world through those natives. The player's ped, an entity's position and heading, moving an entity, making a prop (asynchronous: `spawn_object` returns a handle that finishes later) and deleting it again. Money: the four balances (pocket, bank, stash, total) read through the game's own functions, and `pay`, which takes from the pocket (or gives back) through the game's inventory. It refuses a take that would leave less than $1 in the pocket, and a give that would take the pocket past the game's limit of $20,000.
- `picture.h`: `vmod::load_picture` reads a PNG, JPG or BMP file into plain RGBA pixels, scaled to a given size if asked; VodkaShop makes its Real Estate pictures from them.
- `ui.h`, `phone.h`, `gamephone.h`: keys and the game's window, the SDK's phone and prompt lines, the state of the game's own phone. VodkaShop uses the last two in the test host only.

VodkaShop also exports a small text interface, `VodkaShop_Exec`, for tests and for other mods (`status`, `buy <id>`, `deliver <id>`, `money`, `nav ...`, `view`, `snapshot <file.png>`); it is described above the function in `mods/shop/src/dllmain.cpp`. `nav`, `view` and `snapshot` drive the test host's phone; `buy` and `deliver` go through the procs.

The same ground rules hold for every mod: single-player only, no online features, no game files and no third-party assets, no third-party DLLs without a review. See [CONTRIBUTING.md](../CONTRIBUTING.md).

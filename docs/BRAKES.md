# Brakes

Four brake kits besides the stock brakes: what each does to a vehicle, what it looks like, and
what is still missing before any of it works in the game.

**State: one drive in the game, nothing bought there yet.** There is a mod of its own,
[VodkaBrakes](#the-mod-vodkabrakes), that makes vehicles stop sooner (VERIFIED IN GAME with one
kit) and sells the kits in the game's auto shop (the row VERIFIED IN GAME 2026-12-16; its page INTEGRATION TESTED). Kits
are not seen on the cars. The data, the
purchase logic and the models are UNIT TESTED; the models and the editor's screen VERIFIED IN
EDITOR, off screen.

## The kits

| Kit | Price | Character | What it costs you |
|---|---|---|---|
| Stock | - | The brakes the vehicle came with | Fades from the second hard stop on |
| Street Sport | $2,500 | Firmer, more resistant to fade, good when cold | A little heavier, fades in the end |
| Race | $9,500 | Best when hot, the same on the tenth stop | The first stop is its weakest; heaviest; needs large wheels |
| Drag | $6,500 | Lightest, among the shortest first stops | Overheats on the second: not for a road with corners |
| Carbon Ceramic | $18,500 | Strong at once, next to no fade, lighter than stock | Price; race brakes must be owned first; needs large wheels |

Prices stay under $20,000 because the pocket the mod charges holds no more.

## The mod VodkaBrakes

`mods\VodkaBrakes.dll` with `mods\VodkaBrakes\settings.json` (`mods/brakes/` here;
`tools\package.ps1` makes the zip). It needs no other mod. How to use it is in
[CITAJ-MA.txt](../mods/brakes/CITAJ-MA.txt).

Where the game keeps a vehicle's brakes is not known, so the mod works from outside. About once
a frame, while the driver brakes, it looks how hard the game itself slows the vehicle down and
takes off the rest of what the kit would: `torque * friction - 1` times the game's braking, up to
`strongest_g` in all. From that follows:

- **On ice little is added**, because the game brakes little there.
- **Only the speed changes, never the direction.** The mod does not steer and does not stop a slide.
- **No kit is worse than the game's brakes.** One that is too hot or too cold adds nothing.
- The weight, the brake balance and the pedal's feel of a kit do not reach the game. Every
  vehicle is taken for 1,500 kg when its discs heat up.

It uses eight script commands of the game, from the public list of ViceHook and ScriptHook VI.
The mod is careful with them:

- Commands are found by the id in their code, not by an address. When one is missing, nothing is done.
- The velocity must agree with how the vehicle moves for two seconds before anything is written.
- A collision, wheels in the air, reversing and being on foot add nothing.
- A command that faults is never called again, nor is any other.
- It hooks `GET_GAME_TIMER`, which VodkaShop does not use. Two mods that put hooks in at the same
  moment can stop each other's threads for good, and VodkaShop was seen to take 73 seconds in the
  real game. So when `VodkaShop.dll` is loaded, the mod waits until that one's last hook is in
  (the command that registers a menu), and three seconds more. If the hook never comes, it begins
  after four minutes.

`tools\install.ps1 -Brakes` puts only this mod into the game and leaves the others and an existing
`settings.json` as they are.

The log has a line for each hard braking: how much the game did and how much the kit added. That
also answers how weak the game's own brakes are.

### The row in the auto shop

Kits are sold in the game's own auto shop: **Performance**, the row **Brakes** under Boost. Select
(Space or Enter) opens the page **Brakes**, laid out like the shop's own: the kit's name, its price,
what it is, "2 / 5", and "Applied" for the one the vehicle has. Left and Right show the others, and
Select buys or installs one. What was bought is kept for each
vehicle model in `mods\VodkaBrakes\garage.json`; a kit bought once can be put back for nothing.
`"auto_shop": false` takes the row away. Seen in the game on 2026-12-16 with one vehicle: the row,
its line at the bottom, and a kit installed for nothing. **Not seen in the game yet**: the page (until
then kits were sold in the line at the bottom), paying, a pad, other vehicles, and the correction for
later openings of the menu (below).

How it works (`mods/brakes/src/shoprow.cpp`), from a recording of 2026-12-16, build
`b99f876b74d4a77f`:

- The shop's script keeps its menu as a tree, one for the vehicle that stands there. Parts the
  vehicle cannot have are in the tree too, but hidden. Until a tab is opened all its places are
  hidden; then the script works them out from its plan of the menu, which has every part by name.
  The last place on the Performance page, for a part without a text, is given the node of Full
  Engine a second time, in the tree and in the plan, before the tab is opened. So the script shows
  a row more by itself. Nothing is allocated and no list grows.
- That row gets a name of ours, and so does the line at the bottom while it is chosen. The game
  asks one function for every text; ours answers after it, and after VodkaShop's, which stands
  there already (`vmod::hook_over`).
- Select on our row makes the script open Full Engine's page. Its title is looked up at that moment,
  and the answer is our name; the fields of the page then get the kit's. The text a field had looked
  up is taken away, so that its number counts. The page opens on the part the vehicle has, where the
  script's own Select does nothing.
- Space, Enter, Left, Right, A and D are kept from the game while that page is open, so the script's
  own part never moves. **A pad's buttons cannot be kept back**: when the part moves after all, the
  mod lets go, and the page shows the engine part that Select would buy. Full Engine opened from its own row
  is not touched.
- Every object on the way is checked by its type before each write. In another build of the game
  the row is left out.

| Object | Type | Fields used |
|---|---|---|
| Page on the screen | `4CA5E11C` | `+38` a list of rows is up (byte), `+F8` bottom text, `+110` view (empty once the menu is closed) |
| View | `4CE6E886` | `+10` rows, `+38` list whose first item is the script's side |
| Script's side | `099079A7` | `+48` place |
| Place | `890CF2DF` | `+18` node, `+20` tab, `+24` index in that tab's children, hidden ones counted, `+38` which places are rows (`67499AB9`: `+08` list, `+10` count), `+68` plan (`10119F0B`, `+10` a dictionary) |
| Node | `361EB4EB` | `+10` key, `+18` children, `+30` visible (byte; true for all once the menu was opened before in the run) |
| Key | `C0B45AFB` | `+08` name, `+14` description |
| Rows | `937D990F` | `+08` list, `+10` count |
| Row | `C06E7187` | `+0C` and `+94` name |
| Bottom text | `0D7AE62C` | in the list: `+2C` description. On a part's page: `+08` name (`+10` looked up), `+29` has a description (byte), `+2C` description (`+30` looked up), `+38` shows a price (byte), `+3C` price, `+60` `+64` picture and `+68` whether it is shown (the tick), `+70` state (`638A4C19` Applied, `274E2B04` Not owned), `+F0` / `+F4` which of how many |
| Looked-up text | `A37B6922` | `+18` what was found: `+10` letters, `+28` the text's number. The page's title is at page `+20` |

Names are joaat hashes: `menu_mod_shop_performance`, `menu_engine`, `menu_induction`,
`menu_transmission`, `menu_boost`. A list has its length at `+08` and its items from `+28`.

First visits with it (2026-12-16): no row. The mod took two and a half minutes to put its hooks in
while the game was played, longer than the player needed to reach the shop, and then it found the
page only when Performance was opened, after the rows were drawn. The script draws them from a list
of the visible places (`890CF2DF` `+38`) that it makes when a tab is opened, so the row has to be in
the tree before that. Now every announced field is looked at, and a hook's thread goes first while
the hook is put in; ready a minute after the start. The third visit showed no row either: every
place was still hidden and the mod waited for a visible one. The log says what was on the screen: `tab 3 on the screen with 5 rows`.

The fourth visit showed the row and sold a kit. When the menu was opened again, the row was there but
was called Full Engine: the mod counted the nodes marked as visible, and from the second opening on
every node is. Now it goes by the script's own list of rows (`890CF2DF` `+38`).
Select also seemed to do nothing: it changed only the small line at the bottom, and once it reached the
game and opened Full Engine (why was not found out). Since then the kits have a page of their own.

**Paying.** The price is taken from the wallet, as VodkaShop does it, and a dollar must stay there.
The shop itself also charges the bank; how is not known. `"buy_without_money": true` gives the kits
away.

**Recording.** `"watch_menus": true` (off as shipped) writes down what the game's menus are made of:
lines that begin with `menu:` in the log, and in `mods\VodkaBrakes\menus\<time>\` all objects of the
shop after each change, with a picture while the game is in front. It reads only.

## What the first drive showed

One drive in the real game (2026-12-16, a Progen Emerus, kit street). The commands work, and the
velocity agreed with the movement at once. **The game alone brakes with 2.1 to 2.5 g**, twice what
real road tyres hold, so its brakes are not weak in numbers with this car. The kit added nothing:
the limit was 1.05 g, and more than 2.2 g counted as a crash. Since then the limit is 3.5 g and a
crash begins at 6 g. With the new limits the kit street added
0.25 to 0.44 g in the next drive; another car braked with 1.1 to 1.6 g by itself.

Open: how it feels, and more vehicles. Pads that Windows does not know as Xbox ones are not read.

## Why the game's own brakes feel weak

Not found out. What is known:

- **The controls are not the cause in the layer.** Its source passes the trigger and the key on
  in full, with no extra dead zone. `S` brakes only with `KeyboardDriving = 1` in
  `bindings.ini`; without it, only the key bound to `LT` does.
- **The cause is therefore in the game's own physics or its numbers**, and nobody has measured it.

Measuring comes first. `"brake_meter": true` in `shop.json` (off as shipped) writes every hard
stop into the mod's log as a line that begins with `braking:` with the speeds, the metres, the
time and the mean deceleration in g, for the first and the second half of the stop. It only
reads the player's position, ten times a second. How to read it:

| What it shows | What it means |
|---|---|
| About 1 g on a dry road | The brakes already use the tyres. More torque would change nothing; grip would |
| Well under 1 g, the same in both halves | Too little torque: what a kit is for |
| The second half weaker than the first | Fade, or the pedal is let go |
| The first half weaker than the second | A slow pedal, or speed-dependent braking |

## The rules of the model

`mods/shop/src/brakes.h` holds for any numbers in the table:

1. **Tyres stop a vehicle, brakes only use what the tyres have.** Torque beyond that is a margin
   against fade, not a shorter stop.
2. **The rear wheels never lock first.** The front share is at least
   `front_weight + grip * cg_height / wheelbase`, so a kit cannot turn a vehicle round.
3. **Without ABS** the torque is held to 97 % of what the tyres hold on a dry road. On ice such a
   vehicle still locks its wheels, the front ones first.
4. **A kit that does not fit the wheel is not sold.** Discs shrink to 78 % at most.

`stop()` is a straight-line stop of a two-axle vehicle: load transfer, tyre slip, ABS, the
pedal's delay, air drag, the inertia of the wheels, and discs that heat up and cool down.
There is no steering, so "no unexpected oversteer" is shown by the order in which the wheels
lock and by nothing else.

## The values in `sdk/data/brakes.json`

The numbers are this project's own, from general engineering knowledge. None was read from the
game. The file is built into the mod and the editor; both refuse a table with a mistake.

| Value | Meaning |
|---|---|
| `torque` | Times what the vehicle's own brakes can do |
| `response_s` | Delay of the pedal, seconds (first order) |
| `bias_margin` | How much more than rule 2 asks the front wheels brake |
| `cooling` | Times the cooling of a plain vented disc |
| `friction` | Pairs: disc temperature in Celsius, share of the torque left there |
| `rotor` | Material, size in mm, `fill` (share of the ring that is not air), weight of the hat |
| `caliper` | Style, pistons, weight, reach beyond the disc, length in degrees, width |
| `look` | Surface, holes, slots, vanes, wavy edge, two-piece disc, colour |
| `needs` | Kits that must be owned first, on any vehicle |

## What comes out

From `build\brakes_table.exe`. **The vehicles are made up** (`tools/brakes/brakes_vehicles.h`):
these are results of the model, not measurements of the game or of real cars.

100 to 0 km/h, dry, cold discs, metres:

| Vehicle | Stock | Street | Race | Drag | Carbon |
|---|---|---|---|---|---|
| compact | 54.3 | 48.2 | does not fit | 44.7 | does not fit |
| sedan | 53.0 | 44.8 | 49.1 | 42.8 | 43.6 |
| sports | 50.0 | 41.4 | 42.0 | 39.3 | 38.9 |
| supercar | 47.9 | 38.7 | 40.1 | 36.5 | 36.1 |
| muscle | 56.3 | 45.3 | 49.0 | 43.1 | 43.0 |
| classic, no ABS | 69.0 | 54.6 | 67.9 | 53.0 | 57.0 |
| van | 59.8 | 49.1 | 54.5 | 46.8 | 47.8 |

Sports car, 200 to 60 km/h every 12 seconds, metres:

| Stop | Stock | Street | Race | Drag | Carbon |
|---|---|---|---|---|---|
| 1 | 164.9 | 138.8 | 138.4 | 134.0 | 133.5 |
| 3 | 249.2 | 138.1 | 133.3 | 203.1 | 132.9 |
| 5 | 331.6 | 157.4 | 133.0 | 306.2 | 132.9 |
| 10 | 352.9 | 190.4 | 132.8 | 355.6 | 132.9 |

Supercar, against stock: street +3.5 kg at the wheels, race +9.5, drag -15.8, carbon -5.4.

## The models

Made by `editor/src/brakes/shape.rs` from the numbers in the table. There are no model files and
nothing in them comes from the game or from anybody else. Each kit has a shape of its own: a
sliding one-piston caliper on a plain disc; drilled discs with four pistons; slotted two-piece
discs with six; a thin wavy disc on a spider with a small billet caliper; a dark ceramic disc
with a pale hat under a long caliper.

- Front and rear, three levels of detail; at most 13,000, 5,000 and 400 triangles for one wheel.
- The disc, its hat and the bolts turn; the caliper, its pads and the bracket do not.
- Tests check that the turning parts touch no still part, and that everything stays inside the rim.
- `VodkaEdit --brakes <folder>` writes every kit as `.glb` and pictures of all sides. It opens no
  window and needs no game.

In the Studio: **Vehicles**, **Brakes** in the form, **Look**. See [EDITOR.md](EDITOR.md#vehicles).

Nobody knows yet how the game takes new models. The `.glb` files were read by no other program so far.

## What is missing for the game

`mods/shop/src/workshop.h` buys, fits and remembers kits the way properties are bought: the
record is on the disk before the money is asked for. It reaches the game through `brakes::Port`
alone, and the only one there is is closed. The mod does not start it yet.

In this order:

1. Measure the game's braking with the meter, at several speeds and with several vehicles.
2. Find out whether a running vehicle's brakes can be read and changed, and changed back. This
   gives `vehicle.handling` a status.
3. Write a `Port` for it. `read` must give the vehicle with its own numbers, and `apply` with
   `stock` must put back exactly what was there.
4. Find out how a vehicle is recognised after a restart (`vehicle.persist`).
5. A place to buy for this one: VodkaBrakes sells in the auto shop with records of its own, and the
   two do not know of each other.
6. Showing the models on a vehicle (`vehicle.customize`).

Steps 1 and 2 need a session in the game that the owner has agreed to, with a lawfully obtained
copy ([IN_GAME_TEST_PLAN.md](IN_GAME_TEST_PLAN.md)).

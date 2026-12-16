# Brakes

Factory brakes for six kinds of vehicle and six kits to replace them: what each does, what it costs,
what it looks like, and what is still missing.

**State.** [VodkaBrakes](#the-mod-vodkabrakes), a mod of its own, changes how vehicles brake and sells
the kits in the game's auto shop. VERIFIED IN GAME (2026-12-16, four vehicles driven, one in the shop): stronger
braking, the row **Brakes** on the Wheels tab and its page, kits fitted from it without paying, prices by
vehicle, discs that heat up, factory brakes of a sports car that fade from about 600 C on. **Not seen in the
game yet** (INTEGRATION TESTED against a made-up game): the calipers on the wheels changing with the kit, paying
with cash, a pad, and how the light of glowing discs looks (the log says it was drawn).

## The kits

| Kit | Price | Best at | Character |
|---|---|---|---|
| Factory | $600 to $1,500 | by vehicle, below | New discs and pads, as it left the factory |
| Street Sport | $900 to $1,900 | up to 470 C | Good when cold, takes more heat |
| Heavy Duty | $1,100 to $2,100 | 90 to 500 C | Thick discs that swallow heat; heavy |
| Drag | $1,400 to $2,600 | up to 420 C | One strong stop; the next one finds them hot |
| Grand Touring | $1,800 to $3,200 | 150 to 600 C | At their best when used often and warm |
| Race | $2,800 to $4,400 | 225 to 680 C | Weak when cold, the strongest when hot |
| Carbon Ceramic | $3,900 to $5,500 | 100 to 900 C | Strong at once, next to no fade |

The low price is for a small car, the high one for a supercar. A kit bought once can be put back for
nothing. Factory brakes are bought new each time: the old discs and pads are gone.

## The vehicles

| class | stock | street | heavy | drag | touring | race | carbon |
|---|---|---|---|---|---|---|---|
| small car | 600 | 900 | 1100 | 1400 | 1800 | 2800 | 3900 |
| motorcycle | 600 | 900 | 1100 | 1400 | 1800 | 2800 | 3900 |
| car | 850 | 1150 | 1350 | 1700 | 2150 | 3200 | 4300 |
| truck or van | 900 | 1250 | 1450 | 1800 | 2300 | 3350 | 4450 |
| sports car | 1150 | 1500 | 1700 | 2100 | 2650 | 3750 | 4850 |
| supercar | 1500 | 1900 | 2100 | 2600 | 3200 | 4400 | 5500 |

Which class a model belongs to is in `sdk/data/brakes.json` (431 model names that are public from the
earlier games of the series). A model that is not there is classed by the top speed the game tells, and
the log says so; `"classes"` in `settings.json` corrects it. The class decides the price, the weight, how large
its discs are, and how good its factory brakes are:

| Class | Weight | Factory brakes begin to fade at | Margin |
|---|---|---|---|
| Small car | 1,150 kg | 230 C | 8 % |
| Motorcycle | 280 kg | 320 C | 15 % |
| Car | 1,550 kg | 300 C | 15 % |
| Truck or van | 2,400 kg | 310 C | 10 % |
| Sports car | 1,550 kg | 420 C | 25 % |
| Supercar | 1,450 kg | 560 C | 40 % |

## Heat

Every braking heats the discs by the energy it takes from the vehicle; air cools them, faster at speed.
Pads hold by temperature: organic ones of a small car lose their grip early, race pads hardly hold until
they are warm, carbon ceramic ones do not mind. That much is known from general engineering; the exact
temperatures are this project's own choice.

180 to 60 km/h every 12 seconds, mean g at stop 1, 3, 6 and 10, and the front disc after the last one, with
a vehicle the game slows down by 1.2 g:

| class | stock | street | heavy | drag | touring | race | carbon |
|---|---|---|---|---|---|---|---|
| small car | 1.18 0.63 0.52 0.52 (977) | 1.51 1.50 1.44 1.31 (641) | 1.37 1.39 1.39 1.36 (558) | 1.58 1.25 0.81 0.64 (1089) | 1.57 1.63 1.63 1.63 (534) | 1.44 1.68 1.77 1.77 (439) | 1.74 1.76 1.77 1.77 (403) |
| motorcycle | 1.20 1.20 1.17 1.10 (486) | 1.51 1.50 1.50 1.50 (358) | 1.34 1.39 1.39 1.39 (317) | 1.58 1.53 1.26 1.09 (749) | 1.53 1.59 1.63 1.63 (294) | 1.39 1.54 1.63 1.67 (238) | 1.71 1.73 1.76 1.76 (220) |
| car | 1.20 0.93 0.65 0.65 (920) | 1.52 1.50 1.31 1.13 (756) | 1.38 1.39 1.39 1.24 (667) | 1.58 1.10 0.65 0.56 (1196) | 1.58 1.63 1.63 1.60 (642) | 1.48 1.73 1.77 1.77 (531) | 1.76 1.77 1.77 1.77 (488) |
| truck or van | 1.20 0.81 0.63 0.63 (1074) | 1.52 1.48 1.13 0.94 (885) | 1.39 1.39 1.30 1.06 (788) | 1.58 0.95 0.57 0.52 (1325) | 1.59 1.63 1.62 1.45 (768) | 1.51 1.76 1.77 1.77 (644) | 1.77 1.77 1.77 1.77 (592) |
| sports car | 1.20 1.20 1.18 0.98 (701) | 1.51 1.50 1.38 1.20 (709) | 1.37 1.39 1.39 1.30 (618) | 1.58 1.18 0.72 0.58 (1156) | 1.57 1.63 1.63 1.63 (596) | 1.45 1.71 1.77 1.77 (492) | 1.74 1.77 1.77 1.77 (452) |
| supercar | 1.20 1.20 1.20 1.20 (485) | 1.51 1.50 1.42 1.27 (671) | 1.37 1.39 1.39 1.33 (582) | 1.58 1.23 0.77 0.61 (1122) | 1.57 1.63 1.63 1.63 (561) | 1.44 1.70 1.77 1.77 (463) | 1.74 1.76 1.77 1.77 (425) |

From 480 C on the discs glow: a light at each wheel, dark red to orange (`"glow"` in `settings.json`, 0 to
switch it off). It uses the wheel's bone and the game's command for a light.

## The mod VodkaBrakes

`mods\VodkaBrakes.dll` with `mods\VodkaBrakes\settings.json` (`mods/brakes/` here;
`tools\package.ps1` makes the zip). It needs no other mod. How to use it is in
[CITAJ-MA.txt](../mods/brakes/CITAJ-MA.txt).

Where the game keeps a vehicle's brakes is not known, so the mod works from outside. About once
a frame, while the driver brakes, it looks how hard the game itself slows the vehicle down and
takes off the rest of what the kit would: `torque * friction - 1` times the game's braking, up to
`strongest_g` in all. When that is below zero, the brakes are too hot (or race pads too cold), and it gives
back that much of the speed the game took. From that follows:

- **On ice little is added**, because the game brakes little there.
- **Only the speed changes, never the direction.** The mod does not steer and does not stop a slide.
- **Brakes that fade do less than the game's**, down to 40 % of it. A vehicle never gets faster by that than
  it was when the mod last looked. `"fade": false` keeps brakes from ever being worse than the game's.
- **Factory brakes are the game's own** while they are not too hot: their margin delays the fade and adds nothing.
- The weight, the brake balance and the pedal's feel of a kit do not reach the game.

It uses twelve script commands of the game, from the public list of ViceHook and ScriptHook VI.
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

Kits are sold in the game's own auto shop: **Wheels**, the row **Brakes** between Rim Style and Rim Colors.
Its line at the bottom says what the vehicle has and whether the discs are cold, warm, too hot or glowing.
Select (Space or Enter) opens the page **Brakes**, laid out like the shop's own: the kit's name, its price,
what it is, "2 / 7", and "Applied" for the one the vehicle has. Left and Right show the others, and
Select buys or installs one. What was bought is kept for each
vehicle model in `mods\VodkaBrakes\garage.json`. `"auto_shop": false` takes the row away.
Seen in the game on 2026-12-16 with one vehicle: the row under Wheels, its page, kits fitted. **Not seen yet**:
the calipers that change, paying, a pad, the shop with other vehicles.

How it works (`mods/brakes/src/shoprow.cpp`), from a recording of 2026-12-16, build
`b99f876b74d4a77f`:

- The shop's script keeps its menu as a tree, one for the vehicle that stands there. Parts the
  vehicle cannot have are in the tree too, but hidden. Until a tab is opened all its places are
  hidden; then the script works them out from its plan of the menu, which has every part by name.
  A place on the Wheels page that was hidden on every vehicle seen (`39D5E253`, which has nothing in it, or
  `08DE36EB`) is given the node of Calipers a second time, in the tree and in the plan, before the tab is opened. So the script shows
  a row more by itself. Nothing is allocated and no list grows.
- That row gets a name of ours, and so does the line at the bottom while it is chosen. The game
  asks one function for every text; ours answers after it, and after VodkaShop's, which stands
  there already (`vmod::hook_over`).
- Select on our row makes the script open the page of the calipers. Its title is looked up at that moment,
  and the answer is our name (a title that was looked up too early is put right on the page); the fields of the page then get the kit's. The text a field had looked
  up is taken away, so that its number counts. The page opens on the part the vehicle has, where the
  script's own Select does nothing.
- Space, Enter, Left, Right, A and D are kept from the game while that page is open; the mod presses them
  itself (below). **A pad's buttons cannot be kept back**: when the shop's caliper moves without the mod, that
  counts as Left or Right for the kits, and A as Select. Calipers opened from its own row is not touched.
- The page of the calipers shows a row of colours, and "6 / 14" counts those, not the kits. When it shows no
  part in two seconds, it is laid out in another way: the mod leaves it alone, and from then on its row opens
  the page of Full Engine. The same for a vehicle that has no calipers to choose. There no key is pressed
  for the game, and the mod lets go when a pad turns the engine's part.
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

Names are joaat hashes: `menu_mod_shop_wheels` (`A8994901`), `menu_mod_shop_performance`, `menu_engine`, `menu_induction`,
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

The fifth visit showed that page, and kits were fitted from it. Opened again, it was called Full Engine: the
title had been looked up while the mod did not expect it.

**Visible calipers** (`mods/brakes/src/caliper.h`, not seen in the game yet). The game's own caliper goes along with
the kit: the mod presses Left or Right for the shop's page until the one of that kit is on the wheel, and looks
after each press where the page is. Select buys the kit and then presses Select for the shop, so the
caliper is the vehicle's own afterwards and the game keeps it. Leaving without buying changes nothing. The
kit on the vehicle always goes with the caliper on the vehicle, also one that was chosen under Calipers.

| Kit | Place in the shop's row | Colour seen there |
|---|---|---|
| Heavy Duty | 1 | black |
| Factory | 2 | grey |
| Drag | 3 | silver |
| Street Sport | 4 | red |
| Grand Touring | 5 | orange |
| Carbon Ceramic | 6 | yellow |
| Race | 7 | not seen yet: the recording shows the first six of 14 |

Others can be set in `"calipers"` in `settings.json`; `"change_calipers": false` leaves them alone. The log names each
caliper that was on the wheel, with the shop's price. Which one is on the wheel: `890CF2DF` `+24` holds its
number (-1 for the first), and `+38` the list of them in their order. When four presses move nothing, the mod
leaves the calipers as they are.

The kits' own discs and calipers as 3D models stay in the Studio. New models in the game need rebuilt game
archives and a patched signature check, which this project does not do.

**Paying.** The price is taken from the wallet, as VodkaShop does it, and a dollar must stay there. What the
shop itself takes for the caliper, from the bank, is part of the price: the mod watches the money go and takes
only the rest. `"buy_without_money": true` takes nothing for the kit; the shop still takes its own for the
caliper, and the page says how much. How a mod could charge the bank is not known.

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
| `price`, `price_top` | For the cheapest and the most expensive class; `level` of a class says where between |
| `classes` | `mass`, `discs` (weight of a kit's discs there), `top_kmh` (for models not listed), `stock` (its factory brakes), `vehicles` |
| `needs` | Kits that must be owned first, on any vehicle |

## What comes out

From `build\brakes_table.exe`. **The vehicles are made up** (`tools/brakes/brakes_vehicles.h`):
these are results of the model, not measurements of the game or of real cars.

100 to 0 km/h, dry, cold discs, metres:

| Vehicle | stock | street | heavy | drag | touring | race | carbon |
|---|---|---|---|---|---|---|---|
| compact | 54.3 | 48.2 | 54.0 | 44.7 | 49.7 | does not fit | does not fit |
| sedan | 53.0 | 44.8 | 48.4 | 42.8 | 43.9 | 49.1 | 43.6 |
| sports | 50.0 | 41.4 | 45.1 | 39.3 | 40.0 | 42.0 | 38.9 |
| supercar | 47.9 | 38.7 | 42.8 | 36.5 | 37.4 | 40.1 | 36.1 |
| muscle | 56.3 | 45.3 | 50.1 | 43.1 | 43.9 | 49.0 | 43.0 |
| classic, no ABS | 69.0 | 54.6 | 62.2 | 53.0 | 57.3 | 67.9 | 57.0 |
| van | 59.8 | 49.1 | 53.3 | 46.8 | 48.1 | 54.5 | 47.8 |

Sports car, 200 to 60 km/h every 12 seconds, metres:

| stop | stock | street | heavy | drag | touring | race | carbon |
|---|---|---|---|---|---|---|---|
| 1 | 164.9 (316) | 138.8 (227) | 148.5 (174) | 134.0 (385) | 135.1 (184) | 138.4 (167) | 133.5 (158) |
| 3 | 249.2 (667) | 138.1 (526) | 145.1 (415) | 203.1 (885) | 133.9 (422) | 133.3 (365) | 132.9 (347) |
| 5 | 331.6 (807) | 157.4 (705) | 146.1 (588) | 306.2 (1084) | 133.8 (571) | 133.0 (482) | 132.9 (458) |
| 10 | 352.9 (903) | 190.4 (816) | 179.9 (782) | 355.6 (1168) | 134.1 (732) | 132.8 (599) | 132.9 (569) |

Degrees of the front disc in brackets. Supercar, against stock: street +3.5 kg at the wheels, heavy +18.3,
drag -15.8, touring +7.8, race +9.5, carbon -5.4.

## The models

Made by `editor/src/brakes/shape.rs` from the numbers in the table. There are no model files and
nothing in them comes from the game or from anybody else. Each kit has a shape of its own: a
sliding one-piston caliper on a plain disc; drilled discs with four pistons; slotted two-piece
discs with six, in yellow (race), or one-piece ones in blue (touring); a thick plain disc under a black
caliper (heavy); a thin wavy disc on a spider with a small billet caliper; a dark ceramic disc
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

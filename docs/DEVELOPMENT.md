# Development workflow

How a mod is built, tested and tried in the game, and how the game is mapped: building and the tests without the game, installing into the layer's `mods` folder, trying VodkaShop in the game's Real Estate app, the probe, memory recordings, running the game with nobody at the keyboard, swapping a new build into the running game, and finding what the build file still lacks.

This is a condensed English version of the procedures in [kb/postupy.md](kb/postupy.md) (Slovak, the source of truth; the procedure numbers P-xx below are its). For the rules of contributing and packaging see [CONTRIBUTING.md](../CONTRIBUTING.md); for the files a mod reads see [MODDING.md](MODDING.md); for the premises editor see [EDITOR.md](EDITOR.md).

## Before anything touches the game

- **Work on a working copy** of the VODKA folder. The original installation stays untouched.
- **The launcher's update buttons are never pressed**, by you or by a script. A mod is tied to one build of the game (1.0.2.1, `b99f876b74d4a77f`) and was tried with VODKA 0.6.3. Write down both versions.
- **Saves are copied first.** The launcher makes copies of its own, and `tools\game.ps1 start` copies them before every start. VodkaShop copies the save folders to `mods\VodkaShop\backups\<time>\` at every start of the game, before its Real Estate part starts (log line `save backup: N save folder(s) copied to ...`); `tools\test.ps1` checks that. Before an experiment, check that a fresh copy exists.
- **Mapping is done with the project's own probe**, not with somebody else's memory scanner. A third-party tool, mod or DLL is not run without a security review.
- **Nothing of the game leaves the machine.** Memory recordings, screenshots of the game's window and the layer's cached image stay where they are: never into the repository, never into a package, never to anyone else. A finding is written down as an address, a few bytes and a description.
- **A finding is an assumption until it was confirmed twice, once after a restart of the game.** Record it in the knowledge base before anything relies on it ([CONTRIBUTING.md](../CONTRIBUTING.md)).
- **Nothing that shows windows or presses keys runs while somebody is using the PC.** That is the game itself, `tools\game.ps1` (below) and `tools\test.ps1`. Ask first.

The tools below expect the repository to lie inside the working copy, so that `mods\` beside `vodka.exe` is one level above the repository. `install.ps1` and `reload.ps1` take `-Mods`, `probe.ps1` and `snap.ps1` take `-Dir`, if it lies elsewhere.

## Build and test without the game (P-01)

```powershell
tools\build.ps1                       # MSVC into build\, or MinGW into build-mingw\ when MSVC is missing
tools\build.ps1 -Compiler mingw       # MinGW-w64 g++ from PATH
tools\build.ps1 -BuildDir build-dev   # a build folder of your own
build\vmod_unit.exe                   # the unit tests only
tools\test.ps1                        # every test that needs no game
```

- `tools\build.ps1` needs CMake and Ninja on PATH and Visual Studio (C++ workload) or MinGW-w64. It builds the mods, the probe, the lab modules and the tests.
- `build\vmod_unit.exe` runs the unit tests of the SDK and the shop's logic, among them every rule of the premises files and of `live.json` (`tests\unit\estate_tests.cpp`). It is a console program and opens no window.
- `tools\test.ps1` runs the unit tests, then the test host `vmod_host`: a stand-in for the layer that loads the built mods, maps a fake title and plays whole sessions, the hot reload loop included. **It shows small windows for a few seconds**: the host's stand-in for the game's window and the mod's own phone under test. Do not run it while somebody is using the PC. The phone's screens are saved as pictures in `build\stage\`.
- The premises editor MapMaster Studio (Rust, in `editor\`) is not part of `tools\build.ps1`. Build it with `cargo build --release` in `editor\`. How to use it: [EDITOR.md](EDITOR.md).

## Install into the layer's mods folder, and remove (P-02)

The game and the launcher are closed: the layer loads mods only when it starts.

By hand:

1. Create `mods\` beside `vodka.exe`.
2. Copy `build\VodkaShop.dll` there, and the contents of `mods\shop\data\` into `mods\VodkaShop\`. Or unpack `dist\VodkaShop-<version>.zip` beside `vodka.exe`.
3. Start the game and try it as in "Trying it in the game" below.

With the script:

```powershell
tools\install.ps1                          # VodkaShop and HelloVodka with their data; takes the probe out
tools\install.ps1 -Probe                   # also VodkaProbe (the developer's tool)
tools\install.ps1 -Probe -Session mobil    # and the steps of a recording (mods\probe\data\session-mobil.txt)
tools\install.ps1 -Probe -Session none     # the probe without steps
tools\install.ps1 -Probe -Lab              # the probe may also write to the game's memory and swap mods
tools\install.ps1 -BuildDir build-mingw    # from the MinGW build
tools\install.ps1 -Mods D:\other\mods      # another mods folder
```

- It refuses to run while the game is running.
- `shop.json`, `catalog.json`, `theme.json`, the build files and `images\` are replaced by the repository's. What the mods wrote themselves (saves, backups, logs, recordings) is left alone, and so is `mods\VodkaShop\premises\`.
- **Without `-Probe` it is an install for playing:** it also takes the developer's probe out of the game's mods folder: `VodkaProbe.dll`, its hot copies (`VodkaProbe\hot\*.hot-*.dll`), `lab.on` and unanswered command files (`cmd.txt`, `cmd.tmp`). The probe's logs and recordings stay.
- With `-Probe`, `lab.on` is written only when `-Lab` is given and removed otherwise, and unanswered command files are removed. Without `-Session` the recording steps stay as they were.

When the game does not come up after a mod was added: set the environment variable `LARP_NO_MODS=1`, or delete the DLL from `mods\`. A mod changes nothing outside its own folder, so deleting `VodkaShop.dll` and `mods\VodkaShop\` removes it. `mods\VodkaShop\saves\` holds the record of what was bought, `premises\` the editor's properties and `backups\` the copies of the saves; put them aside first if you want them.

## Trying it in the game (P-06)

1. Check that a fresh copy of the saves exists.
2. Start the game and load a save.
3. Wait. About 2.5 to 3 minutes after the game started, the mod has put its hooks in (each takes seconds in the game). `mods\VodkaShop\VodkaShop.log` then has the line

   ```
   estate: ready: our listings are in the Real Estate app from its next opening
   ```

   and, before it, `world: the native runner is up on PLAYER_PED_ID (...)`.
4. Take out the game's phone (arrow up) and open Real Estate. The mod's listings are at the end of the list. If the app was open before the `ready` line, close it and open it again.
5. Choose one: the game's sheet offers "Buy ($N)", "Set Destination" and "View on Map". See [MODDING.md](MODDING.md) for what each does and for the known gaps.

What the log says along the way:

| Line | Meaning |
|---|---|
| `own phone: none (no window, no prompt, no keys): ...` | as it should be in the game; `own phone: shown` appears only in the test host |
| `catalog: N item(s) in M app(s)`, `premises: N file(s) in ...: K loaded, M skipped` | what was read; a skipped file has a `premises: <file> skipped: <reason>` line |
| `estate: hooked <name> at t+0x... in N ms` | one hook of the Real Estate app is in |
| `estate: N listing(s) for the app's next opening: ...` | what the app will show |
| `estate: build ... is not b99f876b74d4a77f: ...` or `... the bytes at t+0x... are not the expected ones: nothing is hooked` | another build of the game: the mod leaves the app alone |
| `estate: prop.x bought: ...`, `estate: prop.x was not bought: <reason>` | a purchase; `wallet: ...` says later whether the game took the money |
| `premises: prop.x: <model> is in the world`, `... could not be put up: <reason>` | the props of an owned property |
| `live: the player's position goes to ...\live.json for the editor` | `live.json` is written |

To try a finding of the build file: try the tick first and on its own, with no other change. A whole purchase through a proc can then be tried without cars, with a proc that does nothing ([MODDING.md](MODDING.md), "Trying a purchase without a car"). A finding is verified only after the second confirmation, one of them after a restart of the game.

When the game crashes: switch the mod off (`LARP_NO_MODS=1` or remove the DLL), keep the mod's log and the layer's `crashes.log`, and write down what you tried.

## Bytes of the game without the game (P-03)

```powershell
tools\peek.ps1 -Sections                 # the sections of the game's module
tools\peek.ps1 0x7c5ee1, 0xb69900        # 16 bytes at each offset
```

Reads the game's image from the layer's cache and changes nothing. Use it to check a `verify` before it goes into a build file. What is in memory can differ: the layer patches some code when it starts the game, and most of `.data` exists only in memory.

## The probe: VodkaProbe (P-11)

The project's own mapping tool: a DLL that reads memory inside the running game and answers commands. It calls nothing of the game. It is for the team only and is not part of any package.

1. Copy `build\VodkaProbe.dll` into `mods\` beside `vodka.exe` (or `tools\install.ps1 -Probe -Session none`) and start the game.
2. Send commands from PowerShell; every argument is one command:

   ```powershell
   tools\probe.ps1 help
   tools\probe.ps1 info wnd
   tools\probe.ps1 "r ptr t+0xab56e38" "rb t+0xb69900 16"
   ```

| Command | What it does |
|---|---|
| `info`, `mods`, `wnd` | the game's module and its sections; the loaded modules; the process's windows |
| `r TYPE ADDR`, `rb ADDR [N]`, `str ADDR` | a value, bytes, text |
| `watch TYPE ADDR [MS]` | how a value changes over time |
| `scan TYPE VALUE` | every place in writable memory that holds the value (also `LO..HI`) |
| `next VALUE`, `next same`, `changed`, `up`, `down` | narrow the hits |
| `hits [N]` | the hits and what they hold now |
| `chain ADDR` | pointer paths from the game's own data to the address |
| `pat BYTES...` | a byte pattern in the game's code |
| `xref ADDR` | places in the game's code that refer to the address |
| `findstr TEXT`, `findstrw TEXT`, `findb BYTES...` | text or bytes anywhere in memory |
| `snap [LABEL]` | saves a snapshot of the memory (next section) |

An address is an expression: `0x1234`, `t` (the start of the game's module), `t+0xab56e38`, `[x]` (the 8 bytes at x), `h3` (hit 3), with `+` and `-` between them. Types: `i8 u8 i16 u16 i32 u32 i64 u64 f32 f64 ptr`. Fixed addresses are always counted from the start of the module: its base is not the preferred one.

A scan of the whole memory takes a while (about 11 seconds for 12 GB in the first run); the game may slow down for a moment.

**Writing is off.** The knowledge base describes the probe as a tool that only reads (decision D-012). `tools\install.ps1 -Probe -Lab` additionally lets it write to the game's memory (`w`, `wb`, `cp`, `alloc`) and swap mods (next sections but one); an install without `-Lab` switches that off again. There is no written procedure for writing yet: treat it as experimental, only on a working copy whose saves were copied aside, and record what you did.

## Recordings: save the game's state with a key, analyse it without the game (P-12)

For things that can only be found by comparing states: the phone open and closed, which app is chosen, the money before and after a purchase. In the game somebody presses one key; the analysis happens later and can be repeated.

**Prepare (the game is closed)**

```powershell
tools\install.ps1 -Probe -Session mobil
```

This copies the probe, its `probe.json` and the steps from `mods\probe\data\session-mobil.txt` as `mods\VodkaProbe\session.txt`. For steps of your own write a new file `session-<name>.txt`: one line is one step, `#` starts a remark. The shipped steps, and the texts of the on-screen strip in `probe.json`, are in Slovak.

**In the game**

1. Start the game as always, full screen. A strip that says what to do appears at the top of the game's window only after the game shows its picture (for a game set to a framed window, 90 seconds after the start). Until the strip is visible, F11 does nothing.
2. Do what the strip says and press **F11**.
3. It beeps and the strip says it is saving. Change nothing until it beeps again and the strip shows the next step. The first save takes around half a minute to a minute, the following ones a few seconds.
4. After the last step the strip says it is done. The game can be closed.

If the game does not look as usual after the start (a white window, a framed window), close it and remove the probe from `mods\` (`VodkaProbe.dll`): that is the case of finding F-0018, a mod window shown before the game's first picture.

Every step saves into `mods\VodkaProbe\rec\<time>\` a picture of the game's window with the strip (`01.png`), a snapshot of the memory (`01.snap`) and a description (`01.txt`); the pages' contents are in `pages.bin`. A recording of the phone session takes about 10 to 30 GB. With recording switched on, loading the world takes several minutes instead of half a minute.

**Analyse (the game is closed)**

```powershell
tools\snap.ps1 -List                         # the recordings there are
tools\snap.ps1 snaps                         # the snapshots of the newest recording
tools\snap.ps1 "flag 1,3,11 2,4,10 u32"      # places with one value while the phone is away and another while it is up
tools\snap.ps1 "seq 4,5,6,7 u32"             # places that go by the same step (the chosen app)
tools\snap.ps1 "use 2" "findstr UiHomeScreenApp" "chain h0"
```

All the probe's commands work except `watch` and `wnd`; they read the snapshot chosen with `use N`. The hits stay when the snapshot is switched, so a `scan` in one and a `next` in another compares states. `flag` and `seq` list places in the game's own data first (those are at the same place in the module in every run).

**Rules**

- **A recording holds the game's memory, that is, the game's data. It stays on this machine beside the game: never into the repository, never into a package, never to anyone else.**
- Delete a recording (`mods\VodkaProbe\rec\<time>\`) once its findings are written into [kb/nalezy.md](kb/nalezy.md). The exception: while rules that a mod uses are still being checked against it (F-0019), it is worth keeping; a new rule can be tried on it without starting the game.
- A place found in one recording is an assumption (PREDPOKLAD). It is verified (OVERENÉ) only by a second recording from a new start of the game.
- When nothing is to be recorded, install the probe without steps (`tools\install.ps1 -Probe -Session none`); the strip then does not appear.

## The game with nobody at the keyboard (P-13)

For tests that need no playing: does the mod load, what does the log say, what does a key do, reading memory in a given state of the game. `tools\game.ps1` does what a player would do and changes nothing of VODKA or of the game.

**Only on a PC nobody is using.** `front` and `key` take the keyboard focus: they bring the game's window to the front (with a tap of Alt, which Windows requires) and send keys to it. `shot` copies whatever is on the screen where the game's window is; when another window covers it, that window is in the picture, and without a game window it takes the whole main screen. `key` checks before every key that the game's window is still in front; if it is not, it tries to bring it back, and if that fails it stops and presses none of the remaining keys. `state`, `world`, `start` and `stop` press no keys, but `start` starts the game, which takes the screen.

```powershell
tools\install.ps1 -Probe -Session none      # new DLLs into mods\ (the game is closed)
tools\game.ps1 start                        # copies the saves aside, presses Play in the launcher, waits for the window
tools\game.ps1 key wait14000 space          # waits 14 s for the character selection and confirms it
tools\game.ps1 world -TimeoutSec 400        # waits until the world is drawn
tools\game.ps1 key wait3000 w -HoldMs 500   # a step forward; the character stops leaning
tools\game.ps1 key up wait3000              # the game's phone
tools\game.ps1 shot C:\path\picture.png     # the game's window as a picture; with X Y W H a part of it at full size
tools\game.ps1 state                        # what runs, where the game's window is, which mod windows are visible
tools\probe.ps1 "r u32 0x..."               # the probe, as above
tools\game.ps1 key ctrl wait2500            # put the phone away
tools\game.ps1 stop                         # closes the game's window the way its close button does
```

- Key names: letters and digits, `space`, `enter`, `esc`, `backspace`, `tab`, `ctrl`, `shift`, `delete`, `insert`, `home`, `end`, `pgup`, `pgdn`, the arrows `up` `down` `left` `right`, `f1` to `f12`, `num0` to `num9`. `waitN` between them waits N milliseconds. A key is held for 120 ms (`-HoldMs`; shorter presses were missed by the game now and then), with 450 ms between keys (`-DelayMs`).
- `start` refuses to run when the game is already running. `stop` closes only a game that `start` started.
- **In the launcher exactly one button is pressed: Play. The script neither looks for nor presses the update buttons.** If the Play button were not named "Play" or were not enabled, the script ends with an error and presses nothing.
- **The game saves by itself while it runs** (autosave, within a minute of the world loading and then now and again). That is why `start` copies the `saves` folder aside first, to `%APPDATA%\app.skuza.vodka\data\<id>\saves-backup-auto-<time>`. Old copies have to be deleted by hand from time to time.
- After `stop`, look at the end of `%APPDATA%\app.skuza.vodka\logs\launcher.log`: a clean close ends with the lines `title: suspending (window closed)` and `[launcher] Play finished`. The size of `crashes.log` in the data folder must not change.
- **Pictures of the game's window are pictures of the game**: for comparison on this machine only, never into the repository or a package.
- From the character selection (Space) to the drawn world it takes about 30 to 50 seconds; with the probe recording, several minutes. `world` tells from the launcher's log, where the layer writes the number of draws per frame every few seconds: loading pictures have a handful, the world thousands. The mod's Real Estate listings come later still (about 2.5 to 3 minutes after the start): wait for the `estate: ready` line in the mod's log.
- Every such start is a new run of the game and counts as the confirmation "after a restart".

Why it is done this way, and what was found on the way, is finding F-0022.

## A new build without a new game (hot reload)

A start of the game takes minutes. With `tools\reload.ps1` a new build of a mod is swapped into the running game instead: the old build stops itself (`vmod_shutdown`), is unloaded, and a copy of the new DLL is loaded in its place. The details, the probe's commands and the risks are in [kb/hot-reload.md](kb/hot-reload.md). It has been verified with the test host only, not yet in the real game.

Once, with the game closed:

```powershell
tools\build.ps1
tools\install.ps1 -Probe -Lab
```

Then start the game, and after every change to the code or the data:

```powershell
tools\reload.ps1                       # build, then swap VodkaShop
tools\reload.ps1 -NoBuild              # swap in what is built already
tools\reload.ps1 -BuildDir build-dev   # a build folder of your own
tools\reload.ps1 -Compiler mingw       # build with MinGW (build-mingw\)
tools\reload.ps1 -NoData               # leave the data files in the game's folder as they are
tools\reload.ps1 -Mod HelloVodka       # another mod; no data files are copied for it
```

- It first asks the probe in the running game whether it may swap mods, and says why not when it cannot (no probe, no game, no `lab.on` when the game started).
- It copies the data files of `mods\shop\data` that are new or different into `mods\VodkaShop`; nothing there is deleted, and what the mod wrote itself is left alone.
- The DLL in `mods\` is not replaced: the next start of the game loads what `tools\install.ps1` put there. Install the new build (game closed) once it is good.
- **WorldLab and VodkaShop hook the same game function.** The lab module WorldLab (`mods/lab/worldlab.cpp`, loaded with the probe's `load`) and VodkaShop both run their native runner on `PLAYER_PED_ID`. Only one of them can have it at a time: the second one finds the function already hooked and does not hook it. WorldLab then does nothing; VodkaShop still lists its properties but puts up no props, cannot move the player and cannot take money. Unload one before you load the other.
- **Props can outlive the build that made them.** VodkaShop removes its props when it is unloaded and logs how many it removed; any it could not remove in time stay in the world. WorldLab removes nothing when it is unloaded. Such props stay until the game is restarted.

## Find the money and write it down (P-04)

The Real Estate sale does not need this: it reads the pocket and takes money through the game's own functions (`sdk/include/vmod/world.h`). The build file's `player.cash` is what the procs (`money.get`, `money.add`, and so the vehicles and other goods) need, and it is not done yet; the next steps ([kb/dalsie-kroky.md](kb/dalsie-kroky.md)) no longer plan it, because the sale pays through the game's own functions. Done with the probe, not with a third-party program. The game is running and a save is loaded.

1. Look in the game how much cash you have, say 5,000, and search for that number:

   ```powershell
   tools\probe.ps1 "scan i32 5000"
   ```
2. Change the cash in the game (buy something, earn something) and keep only the places that now hold the new number. Repeat until a few are left:

   ```powershell
   tools\probe.ps1 "next 4200" "hits 20"
   ```

   If nothing is found, try `i64` or `f32`.
3. For a place that is left, find a pointer path from the game's own data. The probe prints it in the form the build file takes:

   ```powershell
   tools\probe.ps1 "chain h0"
   ```
4. **Restart the game** and check that the path still leads to the cash (`tools\probe.ps1 "r i32 [[t+0x...]+0x...]+0x..."`). Do not write it down without that.
5. Write it into `builds\b99f876b74d4a77f.json` as `player.cash`:

   ```jsonc
   "player.cash": { "address": { "rva": "0xab56e38" }, "chain": ["0x10", "0x248"], "type": "i32" }
   ```

   The numbers in this example are made up. An empty `chain` means the value is at the address itself.
6. Record the finding in [kb/nalezy.md](kb/nalezy.md) and update [kb/mapa-funkcii.md](kb/mapa-funkcii.md).

If the game keeps its money some other way (for example as a statistic that has to be changed through a function), the path will not survive a restart or the change will not be saved. Then a function is needed (next section) and the procs `money.get` and `money.add` have to be rewritten as calls. `world.h` describes how the game itself does it: a balance is the count of the inventory item `currency_cash`, read and changed by the game's own functions.

Where the search by value stands (finding F-0023, one observation): the save used for the tests showed $28,710 in the checking account of the game's banking app, and a search for that value found 1,447 places. Narrowing them by changing the amount has not been done.

## Find a function and write it down (P-05)

For the build file this is not done for any function, and decision D-020 explains why the addresses went into C++ instead. The script commands and functions that the Real Estate sale uses are bound in C++ instead (`vmod/native.h`, `vmod/world.h`, `mods/shop/src/gamebridge.cpp`), each checked against its bytes; how they were found is in [research/natives-and-spawning.md](research/natives-and-spawning.md).

1. Find the function in the running game: with a debugger at a place where the game itself calls it (for example a breakpoint where a vehicle is created), or through the table of script commands, if you find one. A debugger is a third-party tool: the review rule above applies to it.
2. Take as many bytes from its start as it needs to be found exactly once in the game's code. Replace bytes that are an address or an offset (they change between builds) with `??`. The probe's `pat` looks a pattern up in the game's code.
3. Write it into the build file:

   ```jsonc
   "cmd.create_vehicle": { "pattern": "48 8B C4 48 89 58 ?? 55 56 57", "offset": 0 }
   ```

   The pattern here is made up. If you cannot find a pattern, use `{"rva": "0x...", "verify": "..."}`; it holds for this build only.
4. Check the order and number of its arguments and change the proc in `procs` if they differ from what was assumed.
5. Start the game. The mod writes into its log whether the pattern was found once, several times or not at all.

Looking for functions through names or texts in the game's file does not work: this build has none (dead end S-001).

# Hot reload: a new build of a mod without a new game

A start of the game takes minutes; a change to the mod takes seconds to build. With the loop below the mod's code is rebuilt and swapped while the game keeps running: the old build stops and is unloaded, a copy of the new one is loaded in its place.

**State, 13 December 2026: verified with the test host only** (`tools\test.ps1`, both compilers). It has not been tried in the real game yet. Until it has been, twice, treat everything here that is about the real game as PREDPOKLAD.

A developer's tool. It needs the probe with writing switched on, which is never part of a package.

## The loop

Once, with the game closed:

```
tools\build.ps1
tools\install.ps1 -Probe -Lab
```

`-Lab` leaves a file `lab.on` beside the probe's settings. The probe reads it when the game starts, and only then; with it the probe may swap mods (and write to the game's memory: `w`, `wb`, `cp`, `alloc`). A later `tools\install.ps1` without `-Lab` switches both off again.

Then start the game, and after every change to the code or the data:

```
tools\reload.ps1
```

| | |
|---|---|
| `tools\reload.ps1` | build (`build\`), then swap VodkaShop |
| `tools\reload.ps1 -NoBuild` | swap in what is built already |
| `tools\reload.ps1 -BuildDir build-dev` | a build folder of your own |
| `tools\reload.ps1 -Compiler mingw` | build with MinGW (`build-mingw\`) |
| `tools\reload.ps1 -NoData` | leave the data files in the game's folder as they are |
| `tools\reload.ps1 -Mod HelloVodka` | another mod; no data files are copied for it |
| `tools\reload.ps1 -Mods <folder>` | another mods folder than `mods\` beside `vodka.exe` |

What it does, in this order:

1. asks the probe in the running game whether it may swap mods (before anything is built);
2. builds with `tools\build.ps1`; a failed build ends here and the game keeps the build it has;
3. copies the data files that are new or different (`shop.json`, `catalog.json`, `theme.json`, `builds\*.json`, `images\`) from `mods\shop\data` into `mods\VodkaShop` beside `vodka.exe`. Nothing is deleted there, and what the mod wrote itself (saves, backups, logs) is not touched;
4. sends the probe `reload "<build folder>\VodkaShop.dll" "<mods>\VodkaShop"` and prints the answer. It ends with exit code 0 only when the answer has a line `loaded VodkaShop.dll at 0x...`.

It says why when it cannot work:

| It says | Meaning |
|---|---|
| `the probe is not there` | no `VodkaProbe.log` in `mods\VodkaProbe`: the probe was never installed, or the game never ran with it |
| `the probe does not answer` | the game is not running (or was started without the probe) |
| `writing is off` | the game was started without `lab.on`: close it, `tools\install.ps1 -Probe -Lab`, start it again |
| `an older build that cannot swap mods` | the probe in the game does not know `loaded` yet: install the new probe with the game closed |
| `does not export vmod_shutdown` | the game was started with a build of the mod from before hot reload, which cannot be asked to stop: install a current build with the game closed |
| `cannot stop now (its vmod_shutdown answered 0 ...)` | see "When the mod cannot leave" below; the old build stays loaded |

The DLL in `mods\` is not replaced. The next start of the game loads what `tools\install.ps1` put there, so install the new build (game closed) once it is good.

## The probe's commands

Through `tools\probe.ps1`, or as `tools\reload.ps1` sends them. They work only in the running game and only with `lab.on`. A path with spaces goes in double quotes.

| Command | What it does |
|---|---|
| `loaded` | the mods that can be unloaded: those `load` brought in, and those the layer loaded that export `vmod_shutdown` |
| `load PATH [FOLDER]` | copies the DLL, loads the copy, remembers it under the original's file name. `FOLDER` is where the mod keeps its files; without it, the folder named like the DLL beside the DLL |
| `unload NAME` | `NAME` is a file name such as `VodkaShop.dll`. Calls the mod's `vmod_shutdown`, and on a 1 frees the DLL until it is really gone, then deletes the copy |
| `reload PATH [FOLDER]` | `unload`, then `load`. Without `FOLDER` the mod keeps the folder it had. If the old build cannot be unloaded, nothing is loaded |

`unload VodkaShop.dll` also takes out the DLL the layer loaded at the start; that is what the first `reload` of a game does.

The probe refuses: to unload the game, its title or itself; a DLL of the layer's that does not export `vmod_shutdown`; a mod whose `vmod_shutdown` answered 0; a mod that says 1 while threads it started are still running (the probe counts them itself); to load a mod beside one with the same name.

## What is reloaded, and what is not

| | |
|---|---|
| Reloaded | the mod's code; `shop.json`, `catalog.json`, `theme.json`, the build file, pictures: the new build reads them all when it starts |
| Kept | everything on disk: the ownership record `saves\<slot>.json`, the backups; and the game's own state |
| Lost | everything that lives only in the mod's memory: the open screen (the phone goes away, open it again), a notification on the screen, a purchase that was queued and had not begun, the money that was read, where the game's phone was found (it is looked for again) |
| Not reloaded | the probe, the layer, the DLL file in `mods\`; any other mod than the one named |

The saves are copied aside once per game, by the first build that hooks the tick, not at every reload (a mark in the process's environment, `VMOD_VODKASHOP_SAVES_COPIED`): otherwise a session of reloads would push the copies of earlier games out of `save_backup.keep`.

## How it works

**A copy is loaded, not the file that was built.** Windows keeps a loaded DLL's file locked, and the next build has to write it. `load` copies the DLL to `mods\VodkaProbe\hot\<name>.hot-<process id>-<n>.dll` and loads that. The copies are never put in `mods\` itself, where the next game would load them as mods. A copy is deleted when its mod is unloaded; those a game left behind are deleted when the next game's probe starts.

**The copy is told its folder.** A mod finds its files in the folder named like its DLL, and the copy has another name. Whoever loads a copy sets the environment variable `VMOD_DATA_DIR_<file name of the copy>` to the mod's folder before `LoadLibrary` and takes it away after; the mod asks `vmod::mod_home(instance)` in `DllMain` (the only moment the variable is there). The mod's name, and so its log's name, is then the folder's: `mods\VodkaShop\VodkaShop.log`, as always.

**The mod stops itself.** Only the mod knows its threads, hooks and windows, so only it can make unloading safe. It exports

```cpp
extern "C" __declspec(dllexport) int vmod_shutdown();
```

which returns 1 when `FreeLibrary` is safe and 0 when the DLL must stay loaded. It may be called more than once. It waits for threads, so it must never be called from `DllMain` (the loader's lock) and never from the game's own thread (the tick runs there and has to be let finish). `DllMain` itself joins nothing.

What VodkaShop's does, in order (`mods\shop\src\dllmain.cpp`):

1. asks the tick to start nothing new and waits, up to 5 s, until no purchase or delivery is under way;
2. tells every thread to leave its loop and waits for each: main, phone, game phone, tick (when the tick is a thread). The phone's thread gives the keys back to the game (`KeyHold::hold(None)`, then the keyboard hook is taken out), destroys the phone's and the prompts' windows and unregisters their window classes;
3. waits until no caller is inside `VodkaShop_Exec`; later callers are turned away;
4. takes the tick out of the title's code (`vmod::unhook_all`, below);
5. shuts GDI+ down, writes and closes the log.

HelloVodka shows the smallest form: one event, one thread, one wait.

**Taking a code hook out** (`sdk\src\hook.cpp`). The stub every hook goes through counts the threads that are inside the handler. `unhook_all(timeout)` pauses every other thread, checks that the bytes at the hook are still the ones it wrote, puts the original bytes back when no thread is inside them, and then waits until the count is zero and no thread is anywhere in the stub. It returns false, and the mod's `vmod_shutdown` then 0, when that does not happen in time or when the bytes are no longer ours. The stub's memory is never given back.

## What a mod needs to be reloadable

- `g_home = vmod::mod_home(instance)` in `DllMain`, and every path of the mod built from `g_home.data` and `g_home.name`;
- every thread started with a handle that is kept, every loop ending on one stop event, no `Sleep` longer than the wait it can afford at shutdown;
- `vmod_shutdown` as above: stop, join with a time limit, hooks out, windows and window classes gone, log closed; 0 whenever any of it did not happen;
- nothing of the mod left where Windows or the game would call it later: no timer, no window procedure, no callback given to the game, no hook of any kind;
- its state on disk written when it changes, not when the mod leaves.

## When the mod cannot leave

`vmod_shutdown` answers 0, the probe says `cannot stop now`, and the old DLL stays loaded. The mod's log says which case it was:

- **A purchase or delivery did not finish within 5 s.** Nothing was stopped; the mod works on as before. Try again.
- **A thread did not end in time, a caller stayed inside `VodkaShop_Exec`, or the tick could not be taken out.** The mod is then partly stopped (its threads have ended, the phone is gone) and stays so; it is harmless but does nothing. `unload` again goes on from where it stopped; if it still answers 0, restart the game.

## Limits and risks

- **Not tried in the real game.** The test host is a console program with one "game" thread. In the game the first reload unloads a DLL that the layer loaded; whether the layer ever uses its handle to that DLL again (for instance to free it when the game ends) is not known. `load` therefore holds every copy twice, so that one stray `FreeLibrary` on the old handle does not unmap a copy that sits at the same address.
- **A hook that cannot be removed keeps the DLL loaded.** That is the case when the layer or another mod has rewritten the same bytes after us (F-0009 is about one such place), or when a thread sits in the handler for longer than the 3 s `vmod_shutdown` gives it. The DLL is never unloaded on a guess.
- **One gap is left in taking a hook out.** A thread that was created while the others were being paused, and that enters the hooked function in that same instant, is not seen. It counts itself in within a dozen instructions, and the count is read again 20 ms later; the stub is never freed. What remains is a thread that stays between the hook's first instruction and its count for more than 20 ms.
- **Memory is left behind on purpose.** 8 KB (and 64 KB of address space near the title) per hook per reload. Measured in the test, per reload of VodkaShop: about 20 KB of private memory with MSVC, 100 to 125 KB with MinGW. A session of some hundred reloads is fine; it is not a way to run the game for days.
- **One look for the game's phone cannot be cut short.** It reads the game's heap; `vmod_shutdown` waits up to 10 s for a look that is under way. How long one takes in the game is in the mod's log (`game phone: ... one look takes N ms`). If it is ever longer, the first `unload` answers 0 and the second one finishes.
- **Do not reload while a purchase is in flight.** One that has begun is waited for (5 s), and the reload is refused if it does not finish. One that was only queued is dropped without a word.
- **Static state is lost.** Anything a build kept in memory is gone; a new build starts as if the game had just loaded the mod, except that the game is long past its start.
- **Pointers into the old build go stale.** Another mod that kept the address of `VodkaShop_Exec` must look it up again (the copy's module is not called `VodkaShop.dll`; look for the export).
- **The log keeps two builds.** Every load moves `<name>.log` to `<name>.previous.log`. A program that holds the log open without sharing it for deletion stops that move, and the log is started over instead.
- **`lab.on` is read when the game starts**, and it also lets the probe write to the game's memory. Without it nothing can be swapped; there is no way to switch it on in a running game.
- **`reload` can leave the game without the mod**: when the old build was unloaded and Windows then does not load the new one (a DLL that does not start, a full disk). The probe says so; `load` brings a build back.
- **The probe cannot reload itself**, and a mod that does not export `vmod_shutdown` can be unloaded only if `load` brought it in and it left no thread running.
- The controller library the SDK loads (`xinput`) keeps one more reference per reload. Harmless.

## Tests

`tools\test.ps1` (section 6 of its header) covers the loop without the game:

- the unit tests: `mod_home` and its variable; `unhook_all` with a thread inside the handler and with somebody else's bytes on the hook; the probe's `load`, `unload`, `reload`, `loaded` with HelloVodka, and their refusals;
- `vmod_host ... reload 20`: the shop is bought from, then twenty times: phone open and keys held, `vmod_shutdown`, one `FreeLibrary`, the module gone, no thread, window, window class or keyboard hook left, the title's frames go on, the DLL loaded again, what was bought still owned, a purchase or delivery through the new hook. At the end: handles, GDI and USER objects, threads and memory compared between the third and the last cycle. A hang ends the host after 240 s with a failure;
- `vmod_host ... hot <dll>`: the same through the probe's commands, starting from the DLL "the layer" loaded;
- `vmod_host ... serve`: a host that keeps running while `tools\reload.ps1` swaps the mod in it twice, and the cases in which the script must refuse.

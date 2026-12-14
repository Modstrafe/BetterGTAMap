# Contributing

This repository holds mod DLLs for a single-player game run through VODKA (or larp), the SDK they share, the tools around them and a knowledge base of what is known about the game. Read the [README](README.md) first, above all its status table: the shop works against a fake game, and in the real game nothing can be bought yet.

This file says what a change has to satisfy. Where changes are sent is not recorded in the repository yet; the licence is undecided too (see the ground rules).

## Ground rules

These come first and are not up for negotiation in a change.

- **Single-player only.** No online features, no getting around protections.
- **VODKA is not modified.** A mod is a DLL in the layer's `mods` folder and nothing else.
- **No game files, anywhere.** Not in the repository, not in a package, not in a report: no files of the game, no parts of them, no memory dumps or recordings, no disassembly databases, no pictures cut from the game, no screenshots of it. `.gitignore` lists the file types that never belong here. For the knowledge base an address, a few bytes to check and a description are enough; long listings of the game's code do not belong there either.
- **Own assets only.** Own code, own pictures, own notes. Without a picture the phone draws a symbol from a system font.
- **No third-party tool, mod, library or DLL without a security review.** The mods use only the Windows API and the C++ standard library; the mapping is done with the project's own probe, not with somebody else's memory scanner (decisions D-001 and D-012).
- **The original copy of the game is read-only, and saves are copied first.** Work on a working copy of the VODKA folder. Do not accept the launcher's updates: a mod is tied to one build of the game.
- **The licence is undecided.** There is no `LICENSE` file, and adding one is not a contribution: the licence and publishing are the project lead's decision (D-011). Until then packages are not published outside the team.

## Set up

You need Windows with PowerShell, CMake (3.20 or newer) and Ninja on `PATH`, and one compiler: Visual Studio or its Build Tools with the C++ workload (recommended), or MinGW-w64 (`g++` on `PATH`). Having both is better: the second compiler is the cross-check.

To build and to run the tests you do not need the game. The tools that work with the game (`install.ps1`, `probe.ps1`, `snap.ps1`, `game.ps1`) expect the repository to lie inside a working copy of the VODKA folder, so that `mods\` beside `vodka.exe` is one level above it; [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) covers them.

## Build

```powershell
tools\build.ps1                    # MSVC when it is installed, else MinGW
tools\build.ps1 -Compiler msvc     # MSVC, output in build\
tools\build.ps1 -Compiler mingw    # MinGW-w64, output in build-mingw\
tools\build.ps1 -BuildDir build-dev    # into a folder of its own, so two people do not build over each other
```

`-BuildDir` is a folder name inside the repository, not a path; `tools\test.ps1` and `tools\package.ps1` take the same name.

The script configures with CMake and Ninja and takes the MSVC environment from `vcvars64.bat`. CMake's Visual Studio generator was tried and failed on the development machine (dead end S-005), which is why Ninja is used. The C++ runtime is linked in statically with both compilers, so a mod needs no DLL the player does not already have. The MSVC build is the one meant for sharing.

## Test

```powershell
tools\test.ps1                        # tests build\
tools\test.ps1 -BuildDir build-mingw  # tests the MinGW build
```

No game is needed. The script runs, in order:

1. `vmod_unit`: the SDK and the shop's logic;
2. `vmod_host`: a stand-in for the layer loads the built mods from a folder, maps a fake title (`tests/fake_title`) and plays a whole session against it, then a second one over the same folder, where what was bought must still be owned; the phone's screens are saved as pictures in `<build>\stage`;
3. what the sessions left on disk: the ownership record, the save backup, the logs;
4. `vmod_host` again with the data that ships (`mods\shop\data`), for a build in which nothing is found yet: the phone works, nothing is sold, the title is not touched;
5. the probe: asked through its files, made to record four steps, and the recording read back with `vmod_snap`.

A passing run ends with `All tests passed.`; a failing one prints `FAILED:` with the names of the failed steps and exits with 1. A change should pass on both compilers.

Know the limit: the fake title behaves the way we assume the game behaves. Green tests do not mean buying works in the game (decision D-009). Note also that step 4 runs the shipped `catalog.json` and `shop.json`, so the test compares a few of their texts: change those files and the test together.

## Package

```powershell
tools\package.ps1                 # tests build\ first, then packs it
tools\package.ps1 -SkipTests
```

The result is `dist\VodkaShop-<version>.zip`, `dist\HelloVodka-<version>.zip` and `dist\SHA256SUMS.txt`; the version comes from `CMakeLists.txt`. A zip holds the DLL, the data files, the shops' own pictures from `mods\shop\data\images\` and the player's readme (`CITAJ-MA.txt`, English and Slovak; the script expects that file name). The script refuses any file it does not expect, any file over 8 MB, and a DLL that imports from a library that is not part of Windows.

Before a package goes to anyone: open the zip and check that it holds only the DLL, text files and own pictures; send the line from `SHA256SUMS.txt` with it; and remember that publishing outside the team is the project lead's decision.

## Code conventions

These are what the code already does; a change should look like the code around it.

- **C++20**, compiler extensions off, warnings on (`/W4 /permissive-` with MSVC, `-Wall -Wextra` with MinGW).
- **No third-party libraries.** Only the Windows API and the standard library. A mod is one DLL that imports from a handful of system libraries, which keeps it easy to review. A need that is not worth writing ourselves would mean a library with source, after a review (D-001).
- **Everything about the game lives in the per-build JSON**, `builds\<build>.json`: addresses, byte patterns, pointer chains and the procs that use them. The DLL only asks for procs by name. A new finding is a text edit and a restart of the game, not a rebuild (D-002). Do not hard-code an address, an offset or a pattern of the game in C++.
- **The game's functions are called only from the game's own thread**, through the tick (D-003). A mod's own threads wait, draw and read input.
- **`DllMain` only starts a thread.** Nothing waits or loads libraries under the loader's lock. The game is mapped after the mods, so a mod waits for it with `vmod::find_title`.
- **No window of a mod is shown before `vmod::game_window_settled` says yes.** A mod window that is visible while the game starts gets the game's picture, and the game's own window stays white (finding F-0018). `PhoneOverlay` takes care of this itself.
- **Screens are described, not drawn**: a mod fills a `vmod::PhoneView` and `vmod::PhoneOverlay` draws it, so every mod looks the same. How it looks is data (`theme.json`).
- **Comments explain why**, not what: the reason a thing is done this way, the finding it rests on (`F-0020`), what went wrong when it was done otherwise. Code and comments are in English.
- **Interface texts exist in English and Slovak** (`tr` in `mods/shop/src/shop.cpp`); add both. The player's readme `CITAJ-MA.txt` carries both languages as well.
- **JSON files are UTF-8** and may carry `//` and `/* */` comments and a comma after the last element. The comments in `mods/shop/data/*.json` are the format's reference: keep them true.
- **New behaviour comes with a test** that needs no game. A new mod is added to `tools\test.ps1` and `tools\package.ps1`.

## The knowledge base and its evidence rules

`docs/kb/` records what is known about the game and about VODKA, where it is known from, and how sure it is. It is written in Slovak, and the Slovak files are the source of truth for now; [docs/kb/README.en.md](docs/kb/README.en.md) is an English index. A finding that is not written there does not exist.

A finding (`nalezy.md`, numbered `F-0001` onwards) states:

- what was found;
- how: the tool and the steps, so that anyone can repeat it;
- on which build of the game;
- its status.

There are two statuses, and the Slovak words are used as they are:

- **OVERENÉ** (verified): the finding was confirmed twice, one of the two after a restart of the game. For a finding that is not about the running game (source code, a file on disk) it is enough that anyone can repeat it from the source given; the status line then says so.
- **PREDPOKLAD** (assumption): everything else. An assumption can carry an experiment, not a release.

A run started with `tools\game.ps1` is a new run of the game and counts as the confirmation "after a restart". Something found in one memory recording is an assumption; it is verified by a second recording from a new start of the game.

The order of work:

1. **Record the finding first**, at the end of `nalezy.md` with the next number, before a build file or code relies on it.
2. If it is a function or a value a mod uses, write it into `mods/shop/data/builds/<build>.json` and update its row in `mapa-funkcii.md`.
3. After the second confirmation (one after a restart of the game) change the status to OVERENÉ and add the date.
4. If something did not work, write it into `slepe-ulicky.md` with the reason, so nobody tries it again. Look there before you start.

Two more rules of the same kind:

- A decision (`rozhodnutia.md`) carries its reason and what would change it. It is never rewritten: when it stops holding, a new one is added and the old one is marked as replaced.
- "It was so in every run I saw" is not a reason why it should be so (dead end S-009). A rule the mod relies on should rest on a link the game itself keeps, such as a pointer, and a mark should be compared with the other objects of the same class, not only with the same object in another state.

How contributions to the knowledge base in English are taken in is not settled. Until it is, keep the ids (`F-`, `D-`, `S-`, `P-`), the fields above and the two status words exactly, so an entry can be moved over.

## Reporting a new build of the game

A mod is tied to one build. The build's id is the 16 hex digits in the name of the game's module, `larp-image-<build>.dll`; the only build with a build file today is `b99f876b74d4a77f` (1.0.2.1), seen with VODKA 0.6.3.

To find out which build you have, and whether the mods load at all:

1. Put only `HelloVodka.dll` into `mods\` beside `vodka.exe` and start the game.
2. Read `mods\HelloVodka\HelloVodka.log`. It should hold three lines: `loaded into vodka.exe`, `title found: build <id> ...` and `pattern scan: ...`.
3. If there is no log, the layer did not load the DLL: look at the layer's own log for `mod loaded` or `did not load` and check the folder. If the `title found` line does not appear within a few minutes, that is worth reporting too.

With VodkaShop on a build it has no file for, the phone still opens with F4, the "Mod status" app shows "No builds file for this build of the game" with the file name it looked for, and the log says `no usable build file for build <id>: the menu works, buying does not`. The entry from the game's own phone needs that file's `game_phone` part, so it is missing as well.

A report of a new build holds:

- the build id and the version of VODKA or larp;
- the whole `HelloVodka.log` and, if VodkaShop was installed, `VodkaShop.log`;
- optionally the output of `tools\peek.ps1 -Sections` (the base and the section table of the layer's cached image; the file is only read).

It never holds files of the game, parts of them, memory dumps, recordings or screenshots.

Supporting the build is then mapping work: a new file `mods\shop\data\builds\<build>.json`, findings in `nalezy.md` that name the build, and the rows of `mapa-funkcii.md`. Entries written as a byte pattern may still resolve in a new build; entries written as `rva` hold for one build only; the `game_phone` part has to be found again. [docs/MODDING.md](docs/MODDING.md) describes the file, [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) the tools.

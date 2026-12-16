# Install MapMaster GTA

For players and creators who were given a release, a file named `MapMaster-<version>-win64.zip`. No release is published: the licence is not decided yet (see `LICENCE-NOTICE.txt` in the zip). To build one yourself, see [BUILDING.md](BUILDING.md).

You need 64-bit Windows 10 or 11. The **Studio** (the editor) runs without the game. The **Runtime** (the mod that shows your places in the game) needs the game in the one build it was made for, 1.0.2.1 (its program has 120,181,760 bytes), and the layer that loads mods (`vodka.exe` or `larp.exe`).

## Install

1. Compare the zip with its SHA-256, if you were given one: `Get-FileHash MapMaster-<version>-win64.zip` in PowerShell.
2. Close the game, its launcher and the Studio.
3. Unpack the **whole** zip and start `MapMasterSetup.exe` from the folder that comes out. The programs are not signed, so Windows may ask whether you trust them.
4. Look at what it found:
   - **Folder**: where the Studio goes. Without a choice of yours, `%LOCALAPPDATA%\Programs\MapMaster`. It has to be a new or an empty folder.
   - **Game**: the folder with `game_scarlett_master.exe`. It is looked for in the usual places; when it is elsewhere, choose it.
   - **Mods**: the folder with `vodka.exe` or `larp.exe`, or the `mods` folder in it. It is looked for on your drives (in the top folders, `Games` and `Program Files`), on the desktop and in your downloads and documents. When there is more than one, choose.
5. Press **Install**.

Nothing needs administrator's rights, and nothing is sent anywhere. The setup looks only at the names and the size of the game's files. It does not open them and changes nothing in the game's folder.

When the game is of another build, or the layer is not found, the Studio is installed and the Runtime is not; the window says why. The Runtime writes into the running game at places that differ from build to build, so there is no way to force it. Start the setup again after you have chosen the folders, or with a release that knows your build.

### What goes where

| What | Where |
|---|---|
| The Studio, the setup, headers, these pages, and the Runtime as it was released | the folder you chose |
| The Runtime | `mods\VodkaShop.dll` and `mods\VodkaShop\` beside the layer |
| The shortcut | your start menu, "MapMaster Studio" |
| The entry in Windows' list of installed programs | `HKEY_CURRENT_USER`, for you only |

`install.json` in the Studio's folder lists every file with its SHA-256. Update, repair and removal go by that list.

### Without installing

The Studio also works where you unpacked it: start `VodkaEdit.exe`. To put the mod in by hand, follow `runtime\CITAJ-MA.txt`.

## Update

Close the game and the Studio, unpack the new release and start its `MapMasterSetup.exe`. It finds the installed copy and offers **Update**.

Your projects, the Studio's settings, packages, premises, what you bought, backups and logs stay as they are. A file of MapMaster that you changed is never lost:

- `shop.json`, `catalog.json` and `theme.json` of the mod stay yours. When the release brings a new one, it is put beside yours with `.new` at the end.
- Any other changed file is replaced, and yours is kept beside it with `.changed` at the end.

An older version replaces a newer one only when you tick that you want it.

## Repair

Start the setup of the same version again and press **Repair**: it puts back every file that is missing or was changed, by the same rules. The installed setup can repair the Runtime, the shortcut and the entry in the list of programs. For the Studio's own files you need the folder you unpacked.

When a setup was cut short (a power cut, a full disk), start it again. The first thing it does is to take the half-done change back.

## Remove

Windows settings > Apps > MapMaster Studio > Uninstall, or **Remove MapMaster...** in the setup. It removes the files it installed, and only those that are still as it installed them. If you changed some, it shows them and asks. These stay, and you can delete them by hand:

- your projects, wherever you keep them;
- `mods\VodkaShop\` with `saves`, `packages`, `premises`, `backups` and the log. What you bought is in `saves`; a later install finds it again;
- `%APPDATA%\VodkaEdit` (settings and your library of models) and `%LOCALAPPDATA%\MapMaster` (a cache).

A copy of the setup named `MapMasterSetup-<number>.exe` stays in the folder for temporary files, because a program cannot delete itself. The next setup removes it.

## Packages

"Packages" at the top of the Studio shows the packages in the mod's folder and what the mod will do with each: take it, or not, and why (switched off, damaged, made for another build of the game, another package missing, an ID that is taken). There you can also

- **install** one from a file (or drop it on the window). It is checked and shown before anything happens;
- **switch** it off and on;
- **update** it: installing a newer version keeps the old one, up to five, and **Roll back** returns to it;
- **remove** it. It is kept under "Removed" until you delete it, and can be put back.

What you bought stays written down in all of these cases. The mod looks at the folder every few seconds while the game runs, unless `package_live_reload` in `shop.json` is off; then it reads packages when the game starts. That was not tried in the running game yet.

## From a command line

```
MapMasterSetup --install [--app <folder>] [--game <folder>] [--mods <folder>]
                         [--no-runtime] [--no-shortcut] [--older] [--dry-run]
MapMasterSetup --repair
MapMasterSetup --uninstall [--changed keep|remove]
MapMasterSetup --status
MapMasterSetup --check-release
VodkaEdit --packages <mod folder> [check|install <file> | on|off|remove|back <id>]
```

`--dry-run` only says what would be done. `--status` says whether every file is as it was installed. The code at the end is 0 when all is well, 1 when something is not and 2 when the command was not understood. `MapMasterSetup --help` and `VodkaEdit --help` list the rest. Both are programs with a window: in PowerShell write `| Out-Host` after the command to wait for the answer.

## When something does not work

| It says | Do this |
|---|---|
| `vodka.exe is running` | Close the game and its launcher, then try again. |
| `... is in use` | Close MapMaster Studio. |
| `There is no release.json` | You started the setup inside the zip or copied it out alone. Unpack everything. |
| `missing or damaged` | Unpack the zip again; if that does not help, get it again. |
| `of a build this version does not know` | The game was updated. Wait for a release for it; the Studio works meanwhile. |
| `there is something else in it` | Choose an empty folder for the Studio. |
| The mod does nothing in the game | `mods\VodkaShop\VodkaShop.log` says why. See [RUNTIME.md](RUNTIME.md). |

## What is not in a release

The program that reads the world out of the game's archives is not part of any release, and neither is anything else that reads them. Without it the Studio shows places over the measured height field and props as boxes of their approximate size; [EDITOR.md](EDITOR.md) describes views that need it.

Some links in these pages lead to files that are only in the repository.

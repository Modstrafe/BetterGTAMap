# Puts a new build of a mod into the game while the game keeps running
# (docs\kb\hot-reload.md):
#
#   1. asks the probe in the running game whether it may swap mods;
#   2. builds (tools\build.ps1), unless -NoBuild;
#   3. copies the data files that changed (shop.json, catalog.json, theme.json,
#      builds\*.json, images) into the mod's folder in the game's mods folder;
#   4. tells the probe to stop the mod, unload it and load a copy of the new
#      DLL straight from the build folder, with that folder as its own.
#
#   tools\reload.ps1                       build, then swap VodkaShop
#   tools\reload.ps1 -NoBuild              swap in what is built already
#   tools\reload.ps1 -BuildDir build-dev   a build folder of your own
#   tools\reload.ps1 -Mod HelloVodka       another mod (no data files are copied)
#
# Needs VodkaProbe in the game with writing switched on: once, with the game
# closed, tools\install.ps1 -Probe -Lab. The mods folder is mods\ beside
# vodka.exe, which is the folder above this repository unless -Mods says
# otherwise. Nothing in it is replaced but the data files: the DLL the layer
# loads at the next start is still the one tools\install.ps1 put there.
param(
    [string]$Mod = 'VodkaShop',
    [ValidateSet('auto', 'msvc', 'mingw')][string]$Compiler = 'auto',
    # A folder in the repository; empty: build, or build-mingw with -Compiler mingw.
    [string]$BuildDir = '',
    [switch]$NoBuild,
    [string]$Mods = '',
    # Where the mod's data files come from; empty: mods\shop\data for VodkaShop.
    [string]$Data = '',
    [switch]$NoData,
    # How long the probe may take to stop the old build and load the new one.
    [int]$TimeoutSec = 90
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Mods) { $Mods = Join-Path (Split-Path -Parent $root) 'mods' }
# The probe gets full paths: what is relative here is not relative in the game.
if (Test-Path $Mods) { $Mods = (Resolve-Path $Mods).ProviderPath.TrimEnd('\') }
if (-not $BuildDir) {
    if ($Compiler -eq 'mingw') { $BuildDir = 'build-mingw' } else { $BuildDir = 'build' }
}
if ($Mod -match '[\\/:\s"]' -or $Mod -match '\.dll$') { throw "-Mod is a mod's name, such as VodkaShop: $Mod" }
$build = Join-Path $root $BuildDir
$dll = Join-Path $build "$Mod.dll"
$folder = Join-Path $Mods $Mod
if (-not $Data -and $Mod -eq 'VodkaShop') { $Data = Join-Path $root 'mods\shop\data' }
$probeDir = Join-Path $Mods 'VodkaProbe'
$utf8 = New-Object System.Text.UTF8Encoding($false)

# One question to the probe, the way tools\probe.ps1 asks; $null when no
# answer came in time.
function Send-Probe([string]$command, [int]$seconds) {
    $id = '#' + [guid]::NewGuid().ToString('N')
    $answer = Join-Path $probeDir 'out.txt'
    $pending = Join-Path $probeDir 'cmd.tmp'
    $sent = Join-Path $probeDir 'cmd.txt'
    [System.IO.File]::WriteAllText($pending, "$id`n$command`n", $utf8)
    Move-Item -Force $pending $sent
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $answer) {
            $text = $null
            try { $text = [System.IO.File]::ReadAllText($answer, $utf8) } catch { $text = $null }
            if ($text -and $text.StartsWith($id)) { return $text.Substring($id.Length).TrimStart("`r", "`n").TrimEnd() }
        }
        Start-Sleep -Milliseconds 100
    }
    # A question nobody took must not be answered by the next game.
    try {
        if ((Test-Path $sent) -and [System.IO.File]::ReadAllText($sent, $utf8).StartsWith($id)) { Remove-Item $sent -Force -Confirm:$false }
    } catch { }
    return $null
}

# Before anything is built: is there a probe to give the build to?
$howTo = 'Close the game, run tools\install.ps1 -Probe -Lab, start the game again.'
if (-not (Test-Path (Join-Path $probeDir 'VodkaProbe.log'))) {
    throw "the probe is not there: no VodkaProbe.log in $probeDir. A mod can only be swapped through VodkaProbe. $howTo"
}
$listed = Send-Probe 'loaded' ([Math]::Min($TimeoutSec, 10))
if ($null -eq $listed) {
    throw "the probe does not answer (asked through $probeDir): is the game running, and was it started with VodkaProbe.dll in its mods folder? $howTo"
}
if ($listed -match 'writing is off') {
    throw "the probe is there, but it may not swap mods: writing is off (no lab.on when the game started). $howTo"
}
if ($listed -match 'unknown command') {
    throw "the probe in the game is an older build that cannot swap mods. $howTo"
}
if ($listed -match 'only in the running game') { throw "the probe cannot swap mods where it runs: $listed" }

if (-not $NoBuild) {
    # In a process of its own: the build takes over a compiler's environment.
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build.ps1') -Compiler $Compiler -BuildDir $BuildDir | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'the build failed: the game keeps the build it has' }
}
if (-not (Test-Path $dll)) { throw "$dll is missing - run without -NoBuild, or name the build folder with -BuildDir" }

# The data files, as tools\install.ps1 copies them, but only those that are
# new or different. What the mod wrote itself (saves, backups, logs) is not
# in the source folder and is left alone.
$copied = 0
if ($Data -and -not $NoData) {
    if (-not (Test-Path $Data)) { throw "no such data folder: $Data" }
    $from = (Resolve-Path $Data).ProviderPath.TrimEnd('\')
    foreach ($file in Get-ChildItem $from -Recurse -File) {
        $target = Join-Path $folder $file.FullName.Substring($from.Length + 1)
        $same = $false
        if (Test-Path $target) {
            $same = ((Get-Item $target).Length -eq $file.Length) -and
                    ((Get-FileHash $target -Algorithm SHA256).Hash -eq (Get-FileHash $file.FullName -Algorithm SHA256).Hash)
        }
        if (-not $same) {
            New-Item -ItemType Directory -Force (Split-Path -Parent $target) | Out-Null
            Copy-Item $file.FullName $target -Force
            Write-Output "data: $($file.FullName.Substring($from.Length + 1))"
            $copied++
        }
    }
    Write-Output "data: $copied file(s) changed -> $folder"
}

# The probe copies the DLL before it maps it, so the next build can be
# written over $dll while this one runs.
$answer = Send-Probe "reload `"$dll`" `"$folder`"" $TimeoutSec
if ($null -eq $answer) {
    throw "the probe did not answer in $TimeoutSec s: look at $(Join-Path $probeDir 'VodkaProbe.log') and the mod's log - is the game still running?"
}
Write-Output $answer
if ($answer -notmatch "(?m)^loaded $([regex]::Escape($Mod))\.dll at ") {
    throw "$Mod was not swapped (the probe's answer is above; the mod's log in $folder says more)"
}
Write-Output "$Mod is reloaded: the game runs the build from $build"

# Copies the built mods into the layer's mods folder (mods\ beside vodka.exe,
# which is the folder above this repository unless -Mods says otherwise).
# The game must be closed: the layer loads mods only when it starts.
#
#   tools\install.ps1                  VodkaShop and HelloVodka with their data;
#                                      takes VodkaProbe.dll out again if it is there
#   tools\install.ps1 -Probe           also VodkaProbe (the developer's tool)
#   tools\install.ps1 -Probe -Session mobil    and the steps of a recording
#                                      (mods\probe\data\session-mobil.txt)
#   tools\install.ps1 -Probe -Session none     the probe without steps
#   tools\install.ps1 -Probe -Lab              the probe may also write to the game's memory
#                                              (w, wb, cp, alloc): experiments only; without
#                                              -Lab the next install switches that off again
#   tools\install.ps1 -Brakes                  VodkaBrakes and nothing else: the other mods stay
#                                              as they are, and so does a settings.json that is there
#
# Data that is already there (shop.json, catalog.json, theme.json, build
# files) is replaced by the repository's; what the mods wrote themselves
# (saves, backups, logs, recordings) is left alone, and so are the premises
# files in mods\VodkaShop\premises\ (made with the editor or by hand).
param(
    [string]$BuildDir = 'build',
    [string]$Mods = '',
    [switch]$Probe,
    [string]$Session = '',
    [switch]$Lab,
    [switch]$Brakes
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$build = Join-Path $root $BuildDir
if (-not $Mods) { $Mods = Join-Path (Split-Path -Parent $root) 'mods' }
if (Get-Process vodka -ErrorAction SilentlyContinue) { throw 'the game is running - close it first (mods load when it starts)' }

if ($Brakes) {
    $home_ = Join-Path $Mods 'VodkaBrakes'
    New-Item -ItemType Directory -Force $home_ | Out-Null
    Copy-Item (Join-Path $build 'VodkaBrakes.dll') $Mods -Force
    $settings = Join-Path $home_ 'settings.json'
    if (-not (Test-Path $settings)) { Copy-Item (Join-Path $root 'mods\brakes\data\settings.json') $settings }
    Write-Output "VodkaBrakes -> $Mods"
    return
}

$utf8 = New-Object System.Text.UTF8Encoding($false)
New-Item -ItemType Directory -Force (Join-Path $Mods 'VodkaShop\builds') | Out-Null
# Where the premises editor saves: one file per property, read at every start.
New-Item -ItemType Directory -Force (Join-Path $Mods 'VodkaShop\premises') | Out-Null
Copy-Item (Join-Path $build 'VodkaShop.dll'), (Join-Path $build 'HelloVodka.dll') $Mods -Force
$data = Join-Path $root 'mods\shop\data'
Copy-Item (Join-Path $data 'shop.json'), (Join-Path $data 'catalog.json'), (Join-Path $data 'theme.json') (Join-Path $Mods 'VodkaShop') -Force
Copy-Item (Join-Path $data 'builds\*.json') (Join-Path $Mods 'VodkaShop\builds') -Force
if (Test-Path (Join-Path $data 'images')) { Copy-Item (Join-Path $data 'images') (Join-Path $Mods 'VodkaShop') -Recurse -Force }
Write-Output "VodkaShop, HelloVodka -> $Mods"

if ($Probe) {
    $probeData = Join-Path $Mods 'VodkaProbe'
    New-Item -ItemType Directory -Force $probeData | Out-Null
    Copy-Item (Join-Path $build 'VodkaProbe.dll') $Mods -Force
    Copy-Item (Join-Path $root 'mods\probe\data\probe.json') $probeData -Force
    # Writing to the game's memory is on only for the install that asks for it.
    $labFile = Join-Path $probeData 'lab.on'
    if ($Lab) {
        [System.IO.File]::WriteAllText($labFile, "The probe may write to the title's memory. Delete this file to switch that off.`r`n")
        Write-Output "VodkaProbe: writing to the game's memory is ON (lab.on)"
    } else {
        Remove-Item $labFile -Force -Confirm:$false -ErrorAction SilentlyContinue
    }
    # A command that was never answered must not run in the next game.
    Remove-Item (Join-Path $probeData 'cmd.txt'), (Join-Path $probeData 'cmd.tmp') -Force -Confirm:$false -ErrorAction SilentlyContinue
    $target = Join-Path $probeData 'session.txt'
    if ($Session -eq 'none') {
        Remove-Item $target -Force -Confirm:$false -ErrorAction SilentlyContinue
        Write-Output "VodkaProbe -> $Mods (no recording steps)"
    } elseif ($Session) {
        $source = Join-Path $root "mods\probe\data\session-$Session.txt"
        if (-not (Test-Path $source)) { throw "no such steps: $source" }
        [System.IO.File]::WriteAllText($target, [System.IO.File]::ReadAllText($source, $utf8), $utf8)
        Write-Output "VodkaProbe -> $Mods, recording steps: $Session"
    } else {
        Write-Output "VodkaProbe -> $Mods (recording steps left as they were)"
    }
} else {
    # An install for playing: the developer's tool does not stay in the game,
    # and neither does its permission to write. Its logs and recordings do.
    $left = Join-Path $Mods 'VodkaProbe.dll'
    if (Test-Path $left) {
        Remove-Item $left -Force -Confirm:$false
        Write-Output "VodkaProbe.dll taken out of $Mods (install with -Probe to have it there)"
    }
    $hot = Join-Path $Mods 'VodkaProbe\hot'
    if (Test-Path $hot) { Get-ChildItem $hot -Filter '*.hot-*.dll' -File | Remove-Item -Force -Confirm:$false -ErrorAction SilentlyContinue }
    Remove-Item (Join-Path $Mods 'VodkaProbe\lab.on'), (Join-Path $Mods 'VodkaProbe\cmd.txt'), (Join-Path $Mods 'VodkaProbe\cmd.tmp') -Force -Confirm:$false -ErrorAction SilentlyContinue
}

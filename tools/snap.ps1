# Runs the probe's commands over a recording that VodkaProbe saved, with the
# game closed. A recording is a folder under mods\VodkaProbe\rec\ beside
# vodka.exe; without -Dir the newest one is taken.
#
#   tools\snap.ps1 snaps
#   tools\snap.ps1 "flag 1,3,5 2,4,6" "hits 30"
#   tools\snap.ps1 "use 2" "findstr Settings"
#   tools\snap.ps1 -List                      the recordings there are
#
# A recording holds the game's memory. It stays on this machine: never into
# the repository, never to anyone else. Delete it when its findings are
# written down (docs\kb).
param(
    [Parameter(Position = 0, ValueFromRemainingArguments = $true)][string[]]$Command = @('snaps'),
    [string]$Dir = '',
    [string]$BuildDir = 'build',
    [switch]$List
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$recordings = Join-Path (Split-Path -Parent $root) 'mods\VodkaProbe\rec'
if ($List) {
    if (-not (Test-Path $recordings)) { Write-Output "no recordings in $recordings"; exit 0 }
    Get-ChildItem $recordings -Directory | Sort-Object Name | ForEach-Object {
        $size = (Get-ChildItem $_.FullName -File | Measure-Object Length -Sum).Sum
        $snaps = @(Get-ChildItem $_.FullName -Filter '*.snap').Count
        '{0}  {1,2} snapshot(s)  {2,7:N1} GB' -f $_.FullName, $snaps, ($size / 1GB)
    }
    exit 0
}
if (-not $Dir) {
    $newest = $null
    if (Test-Path $recordings) {
        $newest = Get-ChildItem $recordings -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'pages.bin') } |
            Sort-Object Name | Select-Object -Last 1
    }
    if (-not $newest) { throw "no recording in $recordings - press the recording key in the game first (see docs\kb\postupy.md)" }
    $Dir = $newest.FullName
}
$exe = Join-Path $root (Join-Path $BuildDir 'vmod_snap.exe')
if (-not (Test-Path $exe)) { throw "$exe is missing - run tools\build.ps1 first" }
& $exe $Dir @Command
exit $LASTEXITCODE

# Sends commands to VodkaProbe.dll inside the running game and prints its
# answer. The probe reads the game's memory and changes nothing.
#
#   tools\probe.ps1 help
#   tools\probe.ps1 info "r ptr t+0xab56e38"
#   tools\probe.ps1 "scan i32 5000"            then, after the value changed in the game:
#   tools\probe.ps1 "next 4200" "hits 20"
#   tools\probe.ps1 "chain h0"                 pointer paths to the first hit
#
# Each argument is one command. The probe's folder is mods\VodkaProbe beside
# vodka.exe; with the repository inside the layer's folder that is found by
# itself, otherwise pass -Dir.
param(
    [Parameter(Position = 0, ValueFromRemainingArguments = $true)][string[]]$Command = @('help'),
    [string]$Dir = '',
    [int]$TimeoutSec = 300
)
$ErrorActionPreference = 'Stop'
if (-not $Dir) {
    $root = Split-Path -Parent $PSScriptRoot
    $Dir = Join-Path (Split-Path -Parent $root) 'mods\VodkaProbe'
}
if (-not (Test-Path (Join-Path $Dir 'VodkaProbe.log'))) {
    throw "no VodkaProbe.log in $Dir - is VodkaProbe.dll in the mods folder, and was the game started after it was put there?"
}
$id = '#' + [guid]::NewGuid().ToString('N')
$answer = Join-Path $Dir 'out.txt'
$pending = Join-Path $Dir 'cmd.tmp'
$utf8 = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($pending, (@($id) + $Command -join "`n") + "`n", $utf8)
Move-Item -Force $pending (Join-Path $Dir 'cmd.txt')

$deadline = (Get-Date).AddSeconds($TimeoutSec)
while ((Get-Date) -lt $deadline) {
    if (Test-Path $answer) {
        $text = $null
        try { $text = [System.IO.File]::ReadAllText($answer, $utf8) } catch { $text = $null }
        if ($text -and $text.StartsWith($id)) {
            Write-Output $text.Substring($id.Length).TrimStart("`r", "`n").TrimEnd()
            exit 0
        }
    }
    Start-Sleep -Milliseconds 100
}
throw "no answer in $TimeoutSec s - is the game still running?"

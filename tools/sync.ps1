# MapMaster GTA — milestone synchronization.
#
# Pushes the private GitHub mirror and then makes a verified external backup.
# Run after every meaningful development milestone (per the master directive).
# Pushes only what git tracks: the reader crate (editor/gamefiles), RE notes
# (docs/research), game assets and keys are git-ignored and never leave here.
#
#   tools\sync.ps1                 push 'mapmaster' + backup
#   tools\sync.ps1 -Remote origin  use a different remote
param(
    [string]$Remote = 'mapmaster',
    [string]$Branch = 'master',
    [string]$Dest = $(if ($env:MAPMASTER_BACKUP) { $env:MAPMASTER_BACKUP } else { Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'mapmaster-backups' })
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

# Refuse to push if the working tree has uncommitted changes.
$dirty = & git status --porcelain
if ($dirty) { throw "working tree not clean; commit before sync:`n$dirty" }

# Push (git progress goes to stderr; relax the preference and gate on exit code).
$prev = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
& git push $Remote $Branch 2>&1 | Out-Null
$code = $LASTEXITCODE
$local = (& git rev-parse HEAD).Trim()
$remote = (& git rev-parse "$Remote/$Branch" 2>$null).Trim()
$ErrorActionPreference = $prev
if ($code -ne 0) { throw "git push failed ($code)" }
if ($local -ne $remote) { throw "remote $remote != local $local after push" }

# External backup (git bundle + checksums), verified.
& (Join-Path $PSScriptRoot 'backup.ps1') -Dest $Dest

Write-Host "sync OK: $Remote/$Branch @ $($local.Substring(0,7)) ; backup in $Dest"

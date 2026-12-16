# MapMaster GTA — independent external backup.
#
# Produces a timestamped, checksummed backup OUTSIDE the working tree:
#   - a verifiable git bundle of the full local history
#   - the git-ignored authorized own-source (editor/gamefiles, docs/research)
#   - SHA-256 manifest, verified after writing
#
# Never includes protected game archives, keys, credentials, or the game install.
# Destination is configurable; defaults outside the repo and the game folder.
#
#   tools/backup.ps1 [-Dest <dir>] [-Keep <n>]
param(
    [string]$Dest = $(if ($env:MAPMASTER_BACKUP) { $env:MAPMASTER_BACKUP } else { Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'mapmaster-backups' }),
    [int]$Keep = 10
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = Join-Path $Dest "mapmaster-$stamp"
New-Item -ItemType Directory -Force -Path $out | Out-Null

Push-Location $repo
try {
    # 1. Full-history git bundle (committed content only; no ignored files).
    # git writes progress/status to stderr; check exit codes, do not treat
    # stderr as failure.
    $bundle = Join-Path $out 'repo.bundle'
    # git writes progress to stderr; in PS 5.1 that surfaces as a terminating
    # NativeCommandError, so relax the preference and gate on exit codes.
    $prev = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & git bundle create $bundle --all 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { $ErrorActionPreference = $prev; throw "git bundle create failed ($LASTEXITCODE)" }
    & git bundle verify $bundle 2>&1 | Out-Null
    $vcode = $LASTEXITCODE
    $ErrorActionPreference = $prev
    if ($vcode -ne 0) { throw "git bundle verify failed ($vcode)" }

    # 2. Authorized own-source that is git-ignored (own code; no game bytes/keys).
    $srcZip = Join-Path $out 'gamefiles-src.zip'
    $items = @()
    foreach ($p in @('editor\gamefiles\src', 'editor\gamefiles\Cargo.toml', 'docs\research')) {
        if (Test-Path (Join-Path $repo $p)) { $items += (Join-Path $repo $p) }
    }
    if ($items.Count -gt 0) {
        Compress-Archive -Path $items -DestinationPath $srcZip -Force
    }
}
finally { Pop-Location }

# 3. SHA-256 manifest + verification.
$manifest = Join-Path $out 'SHA256SUMS.txt'
Get-ChildItem $out -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } | ForEach-Object {
    $h = (Get-FileHash $_.FullName -Algorithm SHA256).Hash
    "$h  $($_.Name)"
} | Set-Content -Encoding utf8 $manifest

$ok = $true
Get-Content $manifest | ForEach-Object {
    $parts = $_ -split '\s+', 2
    $actual = (Get-FileHash (Join-Path $out $parts[1].Trim()) -Algorithm SHA256).Hash
    if ($actual -ne $parts[0]) { $ok = $false; Write-Host "CHECKSUM MISMATCH: $($parts[1])" }
}

# 4. Retention: keep the newest N backups.
Get-ChildItem $Dest -Directory -Filter 'mapmaster-*' |
    Sort-Object Name -Descending | Select-Object -Skip $Keep |
    ForEach-Object { Remove-Item $_.FullName -Recurse -Force }

$size = [math]::Round((Get-ChildItem $out -Recurse -File | Measure-Object Length -Sum).Sum / 1MB, 2)
Write-Host "backup: $out  (${size} MB)  integrity=$(if ($ok) { 'OK' } else { 'FAILED' })"
if (-not $ok) { exit 1 }

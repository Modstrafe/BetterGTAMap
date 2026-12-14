# Makes the zips to share, from a build that passes its tests:
#
#   dist\VodkaShop-<version>.zip      mods\VodkaShop.dll + mods\VodkaShop\ (settings, catalog, theme,
#                                     build files, the shops' own pictures)
#   dist\HelloVodka-<version>.zip     mods\HelloVodka.dll
#   dist\SHA256SUMS.txt               so whoever gets a zip can check it
#
# A zip holds only what this repository builds and writes. Nothing of the game
# goes in: the script refuses any file it does not expect.
#
#   tools\package.ps1                 tests build\ first, then packs it
#   tools\package.ps1 -SkipTests
param(
    [string]$BuildDir = 'build',
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$build = Join-Path $root $BuildDir
$dist = Join-Path $root 'dist'

$project = Select-String -Path (Join-Path $root 'CMakeLists.txt') -Pattern 'project\(\s*\w+\s+VERSION\s+([0-9.]+)'
if (-not $project) { throw 'no version in CMakeLists.txt' }
$version = $project.Matches[0].Groups[1].Value

if (-not $SkipTests) {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'test.ps1') -BuildDir $BuildDir
    if ($LASTEXITCODE -ne 0) { throw 'the tests fail: nothing was packed' }
}

# The DLL names a PE file imports from (its import table, read from the file).
function Get-PeImports([string]$path) {
    $bytes = [System.IO.File]::ReadAllBytes($path)
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550) { throw "$path is not a PE file" }
    $sectionCount = [BitConverter]::ToUInt16($bytes, $pe + 6)
    $optionalSize = [BitConverter]::ToUInt16($bytes, $pe + 20)
    $optional = $pe + 24
    if ([BitConverter]::ToUInt16($bytes, $optional) -ne 0x20B) { throw "$path is not a 64-bit PE file" }
    $importRva = [BitConverter]::ToUInt32($bytes, $optional + 112 + 8)
    $sections = @()
    for ($k = 0; $k -lt $sectionCount; $k++) {
        $at = $optional + $optionalSize + 40 * $k
        $sections += [pscustomobject]@{
            Rva  = [BitConverter]::ToUInt32($bytes, $at + 12)
            Size = [Math]::Max([BitConverter]::ToUInt32($bytes, $at + 8), [BitConverter]::ToUInt32($bytes, $at + 16))
            File = [BitConverter]::ToUInt32($bytes, $at + 20)
        }
    }
    $offset = {
        param($rva)
        foreach ($s in $sections) { if ($rva -ge $s.Rva -and $rva -lt $s.Rva + $s.Size) { return $rva - $s.Rva + $s.File } }
        throw "address $rva is in no section of $path"
    }
    $names = @()
    if ($importRva -eq 0) { return $names }
    for ($at = & $offset $importRva; ; $at += 20) {
        $nameRva = [BitConverter]::ToUInt32($bytes, $at + 12)
        if ($nameRva -eq 0) { break }
        $start = & $offset $nameRva
        $end = $start
        while ($bytes[$end] -ne 0) { $end++ }
        $names += [System.Text.Encoding]::ASCII.GetString($bytes, $start, $end - $start)
    }
    return $names
}

# Parts of Windows itself. Anything else would have to travel with the mod.
# (ole32: the listings' pictures are read with Windows' own image decoder,
# sdk/src/picture.cpp.)
$systemDll = '^(kernel32|user32|gdi32|gdiplus|ole32|psapi|advapi32|ucrtbase|msvcrt|api-ms-win-crt-[a-z0-9-]+)\.dll$'

function New-ModPackage([string]$name, [string[]]$dataFiles, [string]$dataRoot, [string]$readme) {
    $stage = Join-Path $dist "$name-$version"
    $zip = "$stage.zip"
    if (Test-Path $stage) { Remove-Item -Recurse -Force -Confirm:$false $stage }
    if (Test-Path $zip) { Remove-Item -Force -Confirm:$false $zip }
    $mods = Join-Path $stage 'mods'
    New-Item -ItemType Directory -Force $mods | Out-Null

    $dll = Join-Path $build "$name.dll"
    if (-not (Test-Path $dll)) { throw "$dll is missing - run tools\build.ps1 first" }
    $foreign = @(Get-PeImports $dll | Where-Object { $_ -notmatch $systemDll })
    if ($foreign.Count -gt 0) { throw "$name.dll needs DLLs that are not part of Windows: $($foreign -join ', ')" }
    Copy-Item $dll $mods

    foreach ($relative in $dataFiles) {
        $target = Join-Path (Join-Path $mods $name) $relative
        New-Item -ItemType Directory -Force (Split-Path -Parent $target) | Out-Null
        Copy-Item (Join-Path $dataRoot $relative) $target
    }
    Copy-Item $readme (Join-Path $stage 'CITAJ-MA.txt')
    $licence = Join-Path $root 'LICENSE'
    if (Test-Path $licence) { Copy-Item $licence (Join-Path $stage 'LICENSE.txt') }

    # Only our own DLL, text, JSON and pictures, and nothing large, may be in a package.
    foreach ($file in Get-ChildItem $stage -Recurse -File) {
        $expected = ($file.Extension -in '.json', '.txt', '.png', '.jpg', '.jpeg') -or ($file.Name -eq "$name.dll")
        if (-not $expected) { throw "unexpected file in the package: $($file.FullName)" }
        if ($file.Length -gt 8MB) { throw "file too large for a mod package: $($file.FullName)" }
    }

    # Written entry by entry: Compress-Archive of Windows PowerShell 5 puts
    # backslashes in the names, which the zip format does not allow.
    $archive = [System.IO.Compression.ZipFile]::Open($zip, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in Get-ChildItem $stage -Recurse -File | Sort-Object FullName) {
            $entry = $file.FullName.Substring($stage.Length + 1).Replace('\', '/')
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $entry) | Out-Null
        }
    } finally {
        $archive.Dispose()
    }
    Remove-Item -Recurse -Force -Confirm:$false $stage
    return $zip
}

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
New-Item -ItemType Directory -Force $dist | Out-Null
$shopData = Join-Path $root 'mods\shop\data'
$shopFiles = @('shop.json', 'catalog.json', 'theme.json') + @(Get-ChildItem (Join-Path $shopData 'builds') -Filter '*.json' | ForEach-Object { "builds\$($_.Name)" })
# The shops' own pictures, when there are any.
$imageRoot = Join-Path $shopData 'images'
if (Test-Path $imageRoot) {
    $shopFiles += @(Get-ChildItem $imageRoot -Recurse -File | ForEach-Object { $_.FullName.Substring($shopData.Length + 1) })
}
$zips = @()
$zips += New-ModPackage 'VodkaShop' $shopFiles $shopData (Join-Path $root 'mods\shop\CITAJ-MA.txt')
$zips += New-ModPackage 'HelloVodka' @() '' (Join-Path $root 'mods\hello\CITAJ-MA.txt')

$sums = foreach ($zip in $zips) { "{0}  {1}" -f (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower(), (Split-Path -Leaf $zip) }
Set-Content -Path (Join-Path $dist 'SHA256SUMS.txt') -Value $sums -Encoding ascii
Write-Host ''
Write-Host 'Packages:'
foreach ($zip in $zips) { Write-Host ("  {0}  ({1:N0} bytes)" -f $zip, (Get-Item $zip).Length) }
$sums | ForEach-Object { Write-Host "  $_" }

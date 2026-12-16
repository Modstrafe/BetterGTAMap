# Makes a release for players: a folder that works where it is unpacked, and the
# same as one zip.
#
#   dist\MapMaster-<version>-win64\       MapMasterSetup.exe, VodkaEdit.exe (the Studio),
#                                         runtime\ (the mod and its data), sdk\ (headers), docs\,
#                                         the licence notice, the licences of others, release.json
#   dist\MapMaster-<version>-win64.zip    the same
#   dist\MapMaster-<version>-win64.zip.sha256
#
# It is built from what is committed, so it refuses a checkout with changes. Only
# files that a release may hold go in (editor\src\release.rs names them), and
# nothing that reads the game's archives is one of them. The programs must need no
# DLL but Windows' own and must not name a folder of the computer they were built
# on. The zip is written twice and has to be the same both times; then the release
# is installed, checked and removed again in a made-up computer in dist\.
#
#   tools\release.ps1                  tests, then all of the above
#   tools\release.ps1 -SkipTests       without the unit tests
#   tools\release.ps1 -Jobs 5          how many compilers run at once
#
# Needs git, cargo, node, CMake, Ninja and MSVC. Publishes nothing.
param(
    [switch]$SkipTests,
    [int]$Jobs = 0
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
. (Join-Path $PSScriptRoot 'pe.ps1')

foreach ($tool in 'git', 'cargo', 'rustc', 'node') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not on PATH" }
}

# Runs a program to its end. Its output comes back as text; a failure throws.
# (The setup is a program with a window: PowerShell would not wait for it.)
function Invoke-Program([string]$program, [string[]]$arguments, [int]$expected = 0) {
    $start = New-Object System.Diagnostics.ProcessStartInfo $program
    $start.Arguments = ($arguments | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $process = [System.Diagnostics.Process]::Start($start)
    $errors = $process.StandardError.ReadToEndAsync()
    $text = $process.StandardOutput.ReadToEnd()
    $process.WaitForExit()
    if ($process.ExitCode -ne $expected) { throw "$(Split-Path -Leaf $program) $($arguments[0]) ended with $($process.ExitCode): $text$($errors.Result)" }
    return $text.Trim()
}

# ---- What is built: the commit that is checked out, and nothing else
$changes = @(& git -C $root status --porcelain)
if ($LASTEXITCODE -ne 0) { throw 'git could not say what has changed' }
if ($changes.Count -gt 0) { throw "there are changes that are not committed:`n$($changes -join "`n")" }
$commit = (& git -C $root rev-parse HEAD).Trim()
$version = (Select-String -Path (Join-Path $root 'editor\Cargo.toml') -Pattern '^version = "([0-9.]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$runtime = (Select-String -Path (Join-Path $root 'CMakeLists.txt') -Pattern 'project\(\s*\w+\s+VERSION\s+([0-9.]+)').Matches[0].Groups[1].Value
$capabilities = Get-Content (Join-Path $root 'sdk\data\capabilities.json') -Raw -Encoding utf8 | ConvertFrom-Json
if ($capabilities.runtime -ne $runtime) { throw "the Runtime is $runtime in CMakeLists.txt and $($capabilities.runtime) in capabilities.json" }
$name = "MapMaster-$version-win64"
Write-Host "Release $name of $commit (Runtime $runtime)"
New-Item -ItemType Directory -Force $dist | Out-Null

# ---- The Runtime: the same source gives the same file, in whatever folder it is.
# /Brepro: no date in it; /pathmap: names the compiler makes up do not depend on the folder
$build = Join-Path $root 'build-dist'
if (Test-Path $build) { Remove-Item -Recurse -Force -Confirm:$false $build }
$shell = (Get-Process -Id $PID).Path
$before = @{ CL = $env:CL; LINK = $env:LINK }
try {
    # A build for players offers no developer console (mods\shop\src\dllmain.cpp).
    $env:CL = "/DVMOD_PLAYER_BUILD /Brepro /experimental:deterministic `"/pathmap:$root=mapmaster`" $env:CL"
    $env:LINK = "/Brepro $env:LINK"
    & $shell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'build.ps1') -Compiler msvc -BuildDir build-dist | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'the Runtime could not be built' }
} finally {
    $env:CL = $before.CL
    $env:LINK = $before.LINK
}

# ---- The Studio and the setup, without the folders of this computer in them
$target = ((& rustc -vV) -match '^host: ')[0].Substring(6).Trim()
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustHome = (& rustc --print sysroot).Trim()
$flags = @("--remap-path-prefix=$root=mapmaster", "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$rustHome=rust", '-Ctarget-feature=+crt-static')
if ($target -like '*-gnu') { $flags += '-Clink-arg=-Wl,--no-insert-timestamp' } else { $flags += '-Clink-arg=/Brepro' }
$before = @{ Flags = $env:CARGO_ENCODED_RUSTFLAGS; Target = $env:CARGO_TARGET_DIR; Contract = $env:MAPMASTER_CONTRACT }
$rust = Join-Path $dist 'rust'
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    $env:CARGO_TARGET_DIR = $rust
    $cargo = @('--release', '--locked', '--manifest-path', (Join-Path $root 'editor\Cargo.toml'))
    if ($Jobs -gt 0) { $cargo += @('-j', "$Jobs") }
    & cargo build @cargo | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'the Studio could not be built' }
    if (-not $SkipTests) {
        Invoke-Program (Join-Path $build 'vmod_unit.exe') @() | Out-Null
        # The mod's own code is asked about the packages the Studio makes.
        $env:MAPMASTER_CONTRACT = Join-Path $build 'property_contract.exe'
        & cargo test @cargo | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'the tests fail: nothing was released' }
    }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $before.Flags
    $env:CARGO_TARGET_DIR = $before.Target
    $env:MAPMASTER_CONTRACT = $before.Contract
}

# ---- The folder: files that are committed, and the three that were built
$stage = Join-Path $dist $name
if (Test-Path $stage) { Remove-Item -Recurse -Force -Confirm:$false $stage }
function Add-ToRelease([string]$from, [string]$to) {
    $path = Join-Path $stage $to
    New-Item -ItemType Directory -Force (Split-Path -Parent $path) | Out-Null
    Copy-Item -LiteralPath $from $path
}
# As they are in the commit: a checkout may have turned the line ends around.
function Add-Committed([string]$from, [string]$to) {
    $path = Join-Path $stage $to
    New-Item -ItemType Directory -Force (Split-Path -Parent $path) | Out-Null
    & cmd.exe /d /c "git -C `"$root`" cat-file blob `"HEAD:$from`" > `"$path`""
    if ($LASTEXITCODE -ne 0) { throw "$from is not in the commit" }
}
Add-ToRelease (Join-Path $rust 'release\MapMasterSetup.exe') 'MapMasterSetup.exe'
Add-ToRelease (Join-Path $rust 'release\VodkaEdit.exe') 'VodkaEdit.exe'
Add-ToRelease (Join-Path $build 'VodkaShop.dll') 'runtime\mods\VodkaShop.dll'
Add-Committed 'mods/shop/CITAJ-MA.txt' 'runtime\CITAJ-MA.txt'
foreach ($file in & git -C $root ls-files mods/shop/data) {
    Add-Committed $file ('runtime\mods\VodkaShop\' + $file.Substring('mods/shop/data/'.Length).Replace('/', '\'))
}
foreach ($file in & git -C $root ls-files sdk/include/vmod sdk/data/capabilities.json) { Add-Committed $file $file.Replace('/', '\') }
foreach ($doc in 'INSTALL', 'EDITOR', 'RUNTIME', 'MODDING', 'KNOWN_LIMITATIONS', 'CAPABILITY_MATRIX') { Add-Committed "docs/$doc.md" "docs\$doc.md" }
Add-Committed 'docs/LICENCE-NOTICE.txt' 'LICENCE-NOTICE.txt'
$others = Invoke-Program (Get-Command node).Source @((Join-Path $PSScriptRoot 'licences.mjs'), $target)
[System.IO.File]::WriteAllText((Join-Path $stage 'THIRD-PARTY.txt'), $others + "`n", (New-Object System.Text.UTF8Encoding($false)))

# ---- Nothing that only works here
foreach ($file in 'MapMasterSetup.exe', 'VodkaEdit.exe') {
    $foreign = @(Get-PeImports (Join-Path $stage $file) | Where-Object { $_ -notmatch $systemDllForWindows })
    if ($foreign.Count -gt 0) { throw "$file needs DLLs that are not part of Windows: $($foreign -join ', ')" }
}
$foreign = @(Get-PeImports (Join-Path $stage 'runtime\mods\VodkaShop.dll') | Where-Object { $_ -notmatch $systemDll })
if ($foreign.Count -gt 0) { throw "VodkaShop.dll needs DLLs that are not part of Windows: $($foreign -join ', ')" }

# The export table names what other programs may call.
$runtimeText = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes((Join-Path $stage 'runtime\mods\VodkaShop.dll')))
if ($runtimeText.Contains('VodkaShop_Exec')) { throw 'VodkaShop.dll offers the developer console' }
if (-not $runtimeText.Contains('vmod_shutdown')) { throw 'VodkaShop.dll does not offer vmod_shutdown' }

# Folders of this computer, with either slash, as bytes and as Windows' wide text.
$private = @($root, $cargoHome, $rustHome, $env:USERPROFILE) | Where-Object { $_ } | ForEach-Object { $_; $_.Replace('\', '/'); $_.Replace('\', '\\') } | Select-Object -Unique
$latin = [System.Text.Encoding]::GetEncoding(28591)
foreach ($file in Get-ChildItem $stage -Recurse -File) {
    $text = $latin.GetString([System.IO.File]::ReadAllBytes($file.FullName))
    foreach ($p in $private) {
        $wide = $latin.GetString([System.Text.Encoding]::Unicode.GetBytes($p))
        $utf8 = $latin.GetString([System.Text.Encoding]::UTF8.GetBytes($p))
        foreach ($form in $utf8, $wide) {
            if ($text.IndexOf($form, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$($file.Name) names a folder of this computer: $p" }
        }
    }
}

# ---- release.json and the zip, twice: the second time from a copy of the folder
$setup = Join-Path $rust 'release\MapMasterSetup.exe'
$zip = "$stage.zip"
$again = Join-Path $dist 'again'
if (Test-Path $again) { Remove-Item -Recurse -Force -Confirm:$false $again }
New-Item -ItemType Directory $again | Out-Null
Copy-Item -Recurse $stage (Join-Path $again $name)
Get-ChildItem $again -Recurse -File | ForEach-Object { $_.LastWriteTime = [datetime]'2001-02-03 04:05:06' }
Invoke-Program $setup @('--pack', $stage, $zip, $commit) | Out-Host
Invoke-Program $setup @('--pack', (Join-Path $again $name), (Join-Path $again "$name.zip"), $commit) | Out-Null
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
if ($hash -ne (Get-FileHash (Join-Path $again "$name.zip") -Algorithm SHA256).Hash.ToLower()) { throw 'the zip is not the same the second time' }
Write-Host "The zip was made twice and is the same: $hash"

# ---- What a player would do with the zip, in a made-up computer
$pc = Join-Path $again 'pc'
$game = Join-Path $pc 'Drive\Grand Theft Auto VI\game'
New-Item -ItemType Directory -Force $game, (Join-Path $pc 'Drive\layer'), (Join-Path $again 'unpacked') | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::ExtractToDirectory($zip, (Join-Path $again 'unpacked'))
$unpacked = Join-Path $again "unpacked\$name\MapMasterSetup.exe"
[System.IO.File]::WriteAllText((Join-Path $pc 'Drive\layer\vodka.exe'), 'not a program')
[System.IO.File]::WriteAllText((Join-Path $game 'levels.rpf'), 'made up')
$program = [System.IO.File]::Create((Join-Path $game 'game_scarlett_master.exe'))
$program.SetLength((Get-Content (Join-Path $stage 'release.json') -Raw | ConvertFrom-Json).game_builds[0].program_bytes)
$program.Dispose()
Invoke-Program $unpacked @('--check-release') | Out-Host
Invoke-Program $unpacked @('--install', '--root', $pc) | Out-Host
Invoke-Program $unpacked @('--status', '--root', $pc) | Out-Null
$installed = (Get-FileHash (Join-Path $pc 'Drive\layer\mods\VodkaShop.dll')).Hash
if ($installed -ne (Get-FileHash (Join-Path $stage 'runtime\mods\VodkaShop.dll')).Hash) { throw 'the Runtime did not arrive as it was released' }
$table = Invoke-Program (Join-Path $pc 'LocalAppData\Programs\MapMaster\VodkaEdit.exe') @('--capabilities')
if (-not $table) { throw 'the installed Studio does not run' }
Invoke-Program $unpacked @('--uninstall', '--root', $pc) | Out-Null
if ((Test-Path (Join-Path $pc 'LocalAppData\Programs')) -or (Test-Path (Join-Path $pc 'Drive\layer\mods'))) { throw 'the setup left something behind' }
Remove-Item -Recurse -Force -Confirm:$false $again

[System.IO.File]::WriteAllText("$zip.sha256", "$hash  $name.zip`n")
Write-Host ''
Write-Host "Release: $zip  ($('{0:N0}' -f (Get-Item $zip).Length) bytes)"
foreach ($file in Get-ChildItem $stage -Recurse -File | Sort-Object Length -Descending | Select-Object -First 4) {
    Write-Host ("  {0,12:N0}  {1}" -f $file.Length, $file.Name)
}

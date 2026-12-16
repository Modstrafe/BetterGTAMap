# Run in a child PowerShell. All fixtures and screenshots stay under build-contract.
param([switch]$Visual)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
function Invoke-CheckedProgram {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE)" }
}
Invoke-CheckedProgram cargo @('build','--locked','--manifest-path','editor/Cargo.toml')
Invoke-CheckedProgram cmake @('-S','.','-B','build-contract','-G','Ninja','-DCMAKE_BUILD_TYPE=Release','-DCMAKE_CXX_COMPILER=g++')
Invoke-CheckedProgram cmake @('--build','build-contract','--target','property_contract')
$root = (New-Item -ItemType Directory -Path "build-contract/run-$([guid]::NewGuid())").FullName
$source = (New-Item -ItemType Directory -Path "$root/source").FullName
$target = (New-Item -ItemType Directory -Path "$root/target").FullName
$env:VODKAEDIT_CONFIG_DIR = "$root/config"
$env:VODKAEDIT_MAP_DIR = "$root/map"
$editor = 'editor/target/debug/VodkaEdit.exe'
Copy-Item mods/shop/data/catalog.json $target
Invoke-CheckedProgram $editor @('--template','Workshop yard',$source)

# A picture, a door plan, a way inside and an object that opens like a door, as a
# creator would add them in the editor.
$file = (Get-ChildItem "$source/premises/*.json" | Select-Object -First 1).FullName
$text = [IO.File]::ReadAllText($file)
if ($text -notmatch '"picture": ""' -or $text -notmatch '"doors": \[\]' -or $text -notmatch '"label": "Tyre shelf"') { throw 'The template file is not as this test expects' }
$text = $text.Replace('"label": "Tyre shelf"', '"label": "Tyre shelf", "swing": {"hinge": [-0.5, 0.1], "edge": [0.5, 0.1], "angle": -80, "radius": 2.5, "both": true}')
$text = $text.Replace('"picture": ""', '"picture": "cover.png"').Replace('"doors": []', '"doors": [{"label": "Front door", "offset": [1.5, -2, 0], "locked": true}], "transitions": [{"id": "front", "label": "Front door", "access": "everyone", "entrance": {"offset": [4, 0, 0.5], "heading": 90, "radius": 1.5}, "inside": {"offset": [0, 0, 20], "heading": 180}, "exit": {"offset": [0, -3, 20], "radius": 1}}]')
[IO.File]::WriteAllText($file, $text)
Add-Type -AssemblyName System.Drawing
$bitmap = New-Object System.Drawing.Bitmap 640, 360
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.Clear([System.Drawing.Color]::FromArgb(40, 90, 140))
$graphics.Dispose()
$bitmap.Save("$source/premises/cover.png", [System.Drawing.Imaging.ImageFormat]::Png)
$bitmap.Dispose()

# Editor -> package -> the mod's own loader.
$package = "$root/yard.mmgta"
Invoke-CheckedProgram $editor @('--export',$source,'prop.workshop_yard',$package,'QA')
Invoke-CheckedProgram $editor @('--package','info',$package)
$mod = (New-Item -ItemType Directory -Path "$root/mod").FullName
Invoke-CheckedProgram $editor @('--package','install',$mod,$package)
Invoke-CheckedProgram $editor @('--package','list',$mod)
Invoke-CheckedProgram 'build-contract/property_contract.exe' @('--packages',"$mod/packages")
Invoke-CheckedProgram $editor @('--package','disable',$mod,'qa.workshop_yard')
Invoke-CheckedProgram $editor @('--package','enable',$mod,'qa.workshop_yard')
Invoke-CheckedProgram 'build-contract/property_contract.exe' @('--packages',"$mod/packages")
Invoke-CheckedProgram $editor @('--package','remove',$mod,'qa.workshop_yard')
if (Get-ChildItem "$mod/packages" -Include *.mmgta,*.vodka -Recurse) { throw 'A removed package left a file behind' }

# The mod's code -> package -> the editor.
Invoke-CheckedProgram 'build-contract/property_contract.exe' @('--write',"$root/from-mod.vodka")
Invoke-CheckedProgram $editor @('--package','info',"$root/from-mod.vodka")
if (-not (& $editor --package info "$root/from-mod.vodka" | Select-String -SimpleMatch '1 entrance(s) move the player')) {
    throw "The editor did not see the mod's transition"
}

# The packages for a session in the game (docs\IN_GAME_TEST_PLAN.md).
Invoke-CheckedProgram 'build-contract/property_contract.exe' @('--session',"$root/session-packages")

# Package -> another creator's project -> the mod's premises reader.
Invoke-CheckedProgram $editor @('--import',$target,$package)
Invoke-CheckedProgram $editor @('--check',$target)
Invoke-CheckedProgram 'build-contract/property_contract.exe' @("$target/premises")
if ($Visual) {
    Invoke-CheckedProgram $editor @('--fake-map',$env:VODKAEDIT_MAP_DIR,'--tiles','3')
    foreach ($mode in 'full','slice') {
        $env:VODKAEDIT_QA_SLICE = if ($mode -eq 'slice') { '1' } else { $null }
        $env:VODKAEDIT_QA_SCREENSHOT = "$root/$mode.png"
        Invoke-CheckedProgram $editor @($target)
        if (!(Test-Path -LiteralPath $env:VODKAEDIT_QA_SCREENSHOT)) { throw "Missing $mode screenshot" }
    }
}
Write-Host "Evidence in $root"

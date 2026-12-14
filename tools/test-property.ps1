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
Invoke-CheckedProgram $editor @('--export',$source,'prop.workshop_yard',"$root/yard.vodka",'QA')
Invoke-CheckedProgram $editor @('--import',$target,"$root/yard.vodka")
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

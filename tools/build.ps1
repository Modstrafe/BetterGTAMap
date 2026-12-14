# Builds every mod and test into build\ (MSVC) or build-mingw\ (MinGW).
#
#   tools\build.ps1                    MSVC when it is installed, else MinGW
#   tools\build.ps1 -Compiler mingw    MinGW-w64 g++ from PATH
#   tools\build.ps1 -BuildDir build-dev    into a folder of its own, so that two
#                                      people (or two tasks) do not build over each other
#
# Needs CMake and Ninja on PATH, and one of: Visual Studio or its Build Tools
# with the C++ workload, or MinGW-w64.
param(
    [ValidateSet('auto', 'msvc', 'mingw')][string]$Compiler = 'auto',
    # A folder in the repository; empty: build for MSVC, build-mingw for MinGW.
    [string]$BuildDir = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

foreach ($tool in 'cmake', 'ninja') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not on PATH" }
}

# The script that sets up a command prompt for the 64-bit MSVC tools, or nothing.
function Find-VcVars {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) { return $null }
    $install = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $install) { return $null }
    $vcvars = Join-Path ($install | Select-Object -First 1) 'VC\Auxiliary\Build\vcvars64.bat'
    if (Test-Path $vcvars) { return $vcvars }
    return $null
}

$vcvars = $null
if ($Compiler -ne 'mingw') { $vcvars = Find-VcVars }
if ($Compiler -eq 'msvc' -and -not $vcvars) { throw 'Visual Studio with the C++ workload was not found' }

if ($vcvars) {
    # Take over the environment that vcvars64.bat sets up.
    $lines = & cmd.exe /d /c "`"$vcvars`" >nul 2>&1 && set"
    if ($LASTEXITCODE -ne 0) { throw "vcvars64.bat failed: $vcvars" }
    foreach ($line in $lines) {
        $at = $line.IndexOf('=')
        if ($at -gt 0) { Set-Item -Path ("Env:" + $line.Substring(0, $at)) -Value $line.Substring($at + 1) }
    }
    $build = Join-Path $root 'build'
    $cxx = 'cl'
} else {
    if (-not (Get-Command g++ -ErrorAction SilentlyContinue)) { throw 'neither MSVC nor g++ was found' }
    $build = Join-Path $root 'build-mingw'
    $cxx = 'g++'
}
if ($BuildDir) {
    # A name, not a path: everything that is built stays inside the repository.
    if ($BuildDir -match '[\\/:]' -or $BuildDir -match '^\.+$') { throw "-BuildDir is a folder name inside the repository, not a path: $BuildDir" }
    $build = Join-Path $root $BuildDir
}

Write-Host "Compiler: $cxx   Output: $build"
& cmake -S $root -B $build -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_CXX_COMPILER=$cxx"
if ($LASTEXITCODE -ne 0) { throw 'CMake could not configure the project' }
& cmake --build $build
if ($LASTEXITCODE -ne 0) { throw 'the build failed' }
Write-Host "Built: $build"

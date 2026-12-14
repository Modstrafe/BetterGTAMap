<#
.SYNOPSIS
    Disassembles a stretch of the title's code from its image file on disk.

.DESCRIPTION
    Uses dumpbin from the installed Visual Studio C++ tools. The image is the
    one the layer keeps in %APPDATA%\app.skuza.vodka\cache\images; it is only
    read. Addresses are RVAs (offsets from the start of the module), the same
    numbers the probe prints as t+0x....

    The layer rewrites a few places of the code when the game starts, so the
    running game can differ from the file there: compare with
    tools\probe.ps1 "rb t+0x... N" when it matters.

.EXAMPLE
    tools\disasm.ps1 0xb69900            # 0x100 bytes from there
    tools\disasm.ps1 0xb69900 0x400      # 0x400 bytes
    tools\disasm.ps1 0xb69900 -Bytes     # with the code bytes
#>
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Rva,
    [Parameter(Position = 1)][string]$Length = '0x100',
    [string]$Image = '',
    [switch]$Bytes
)

$ErrorActionPreference = 'Stop'

function ConvertTo-Number([string]$text) {
    $t = $text.Trim()
    if ($t -match '^t\+') { $t = $t.Substring(2) }
    if ($t -match '^0x') { return [Convert]::ToUInt64($t.Substring(2), 16) }
    return [Convert]::ToUInt64($t, 10)
}

function Find-Dumpbin {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) { return $null }
    $install = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath |
        Select-Object -First 1
    if (-not $install) { return $null }
    $found = Get-ChildItem (Join-Path $install 'VC\Tools\MSVC') -Recurse -Filter dumpbin.exe -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1
    if ($found) { return $found.FullName }
    return $null
}

if (-not $Image) {
    $folder = Join-Path $env:APPDATA 'app.skuza.vodka\cache\images'
    $candidate = Get-ChildItem $folder -Filter 'larp-image-*.dll' -ErrorAction SilentlyContinue |
        Where-Object { $_.Length -ge 32MB } | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $candidate) { throw "No title image of 32 MB or more in $folder" }
    $Image = $candidate.FullName
}

$dumpbin = Find-Dumpbin
if (-not $dumpbin) { throw 'dumpbin.exe was not found (Visual Studio C++ tools)' }

# The image's preferred base; dumpbin speaks in those addresses.
$base = [UInt64]0x140000000
$start = $base + (ConvertTo-Number $Rva)
$end = $start + (ConvertTo-Number $Length)
$mode = '/disasm:nobytes'
if ($Bytes) { $mode = '/disasm' }

$range = '/range:0x{0:X},0x{1:X}' -f $start, $end
& $dumpbin /nologo $mode $range $Image | ForEach-Object {
    # 0000000140B69900: push rsi   ->   t+0xb69900: push rsi
    if ($_ -match '^\s+0000000([0-9A-F]{9}):(.*)$') {
        $address = [Convert]::ToUInt64($Matches[1], 16)
        't+0x{0:x}:{1}' -f ($address - $base), $Matches[2]
    } elseif ($_ -match '^\s*$|Dump of file|File Type|Summary|^\s+[0-9A-F]+ \.') {
        # header and footer lines: dropped
    } else {
        $_
    }
}

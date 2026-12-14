# Shows the title's bytes at an offset (RVA), read from the layer's cached
# image of the title on disk. The game does not have to run, and the file is
# only read.
#
#   tools\peek.ps1 -Sections                    the image's base and sections
#   tools\peek.ps1 0x7c5ee1                     16 bytes at that offset
#   tools\peek.ps1 0x7c5ee1, 0xb69900 -Count 24
#   tools\peek.ps1 0x7c5ee1 -Image D:\some\larp-image-....dll
#
# Use it to check a "verify" before it goes into builds\<build>.json. What is
# in memory can differ: the layer patches some code when it starts the title,
# and most of .data exists only in memory.
param(
    [Parameter(Position = 0)][uint64[]]$Rva = @(),
    [int]$Count = 16,
    [string]$Image = '',
    [switch]$Sections
)
$ErrorActionPreference = 'Stop'

if (-not $Image) {
    $folder = Join-Path $env:APPDATA 'app.skuza.vodka\cache\images'
    $found = @(Get-ChildItem $folder -Filter 'larp-image-*.dll' -ErrorAction SilentlyContinue | Sort-Object Length -Descending)
    if ($found.Count -eq 0) { throw "no larp-image-*.dll in $folder - start the game once, or pass -Image" }
    $Image = $found[0].FullName
}

$stream = [System.IO.File]::Open($Image, 'Open', 'Read', 'ReadWrite')
try {
    $reader = New-Object System.IO.BinaryReader($stream)
    function Read-At([long]$at, [int]$size) {
        $stream.Position = $at
        return , $reader.ReadBytes($size)
    }
    $pe = [BitConverter]::ToInt32((Read-At 0x3C 4), 0)
    $header = Read-At $pe 0x108
    if ([BitConverter]::ToUInt32($header, 0) -ne 0x4550) { throw "$Image is not a PE file" }
    if ([BitConverter]::ToUInt16($header, 24) -ne 0x20B) { throw "$Image is not a 64-bit PE file" }
    $sectionCount = [BitConverter]::ToUInt16($header, 6)
    $optionalSize = [BitConverter]::ToUInt16($header, 20)
    $base = [BitConverter]::ToUInt64($header, 24 + 24)
    $table = Read-At ($pe + 24 + $optionalSize) (40 * $sectionCount)
    $list = @()
    for ($k = 0; $k -lt $sectionCount; $k++) {
        $at = 40 * $k
        $list += [pscustomobject]@{
            Name    = ([System.Text.Encoding]::ASCII.GetString($table, $at, 8)).TrimEnd([char]0)
            Rva     = [BitConverter]::ToUInt32($table, $at + 12)
            Virtual = [BitConverter]::ToUInt32($table, $at + 8)
            File    = [BitConverter]::ToUInt32($table, $at + 20)
            Raw     = [BitConverter]::ToUInt32($table, $at + 16)
            Code    = ([BitConverter]::ToUInt32($table, $at + 36) -band 0x20000000) -ne 0
        }
    }

    Write-Host ("{0}  ({1:N0} bytes, base 0x{2:X})" -f (Split-Path $Image -Leaf), $stream.Length, $base)
    if ($Sections -or $Rva.Count -eq 0) {
        foreach ($s in $list) {
            Write-Host ("  {0,-9} rva 0x{1:x8}  in memory 0x{2:x8}  in file 0x{3:x8}{4}" -f $s.Name, $s.Rva, $s.Virtual, $s.Raw, $(if ($s.Code) { '  code' } else { '' }))
        }
    }
    foreach ($address in $Rva) {
        $section = $list | Where-Object { $address -ge $_.Rva -and $address -lt ($_.Rva + [Math]::Max($_.Virtual, $_.Raw)) } | Select-Object -First 1
        if (-not $section) { Write-Host ("  0x{0:x}: in no section" -f $address); continue }
        $inside = $address - $section.Rva
        if ($inside -ge $section.Raw) {
            Write-Host ("  0x{0:x} ({1}): not in the file - this part exists only in memory" -f $address, $section.Name)
            continue
        }
        $size = [int][Math]::Min([long]$Count, [long]($section.Raw - $inside))
        $bytes = Read-At ($section.File + $inside) $size
        Write-Host ("  0x{0:x} ({1}): {2}" -f $address, $section.Name, (($bytes | ForEach-Object { $_.ToString('X2') }) -join ' '))
    }
}
finally {
    $stream.Dispose()
}

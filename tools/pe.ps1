# Read by package.ps1 and release.ps1: what a program or a DLL needs to run.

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
# sdk/src/picture.cpp; bcrypt: the SHA-256 of packages.)
$systemDll = '^(kernel32|user32|gdi32|gdiplus|ole32|bcrypt|windowscodecs|psapi|advapi32|ucrtbase|msvcrt|api-ms-win-crt-[a-z0-9-]+)\.dll$'

# The same for the programs with a window (the Studio and the setup): also parts of
# every Windows.
$systemDllForWindows = '^(kernel32|user32|gdi32|ole32|oleaut32|combase|advapi32|shell32|shlwapi|comctl32|comdlg32|dwmapi|uxtheme|imm32|opengl32|ntdll|ws2_32|userenv|version|uiautomationcore|bcrypt|bcryptprimitives|msvcrt|api-ms-win-(crt|core)-[a-z0-9-]+)\.dll$'

# The names a 64-bit PE file offers to others (its export table).
function Get-PeExports([string]$path) {
    $bytes = [System.IO.File]::ReadAllBytes($path)
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    $optional = $pe + 24
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550 -or [BitConverter]::ToUInt16($bytes, $optional) -ne 0x20B) { throw "$path is not a 64-bit PE file" }
    $table = [BitConverter]::ToUInt32($bytes, $optional + 112)
    if ($table -eq 0) { return @() }
    $sectionCount = [BitConverter]::ToUInt16($bytes, $pe + 6)
    $first = $optional + [BitConverter]::ToUInt16($bytes, $pe + 20)
    $offset = {
        param($rva)
        for ($k = 0; $k -lt $sectionCount; $k++) {
            $at = $first + 40 * $k
            $start = [BitConverter]::ToUInt32($bytes, $at + 12)
            if ($rva -ge $start -and $rva -lt $start + [BitConverter]::ToUInt32($bytes, $at + 16)) { return $rva - $start + [BitConverter]::ToUInt32($bytes, $at + 20) }
        }
        throw "address $rva is in no section of $path"
    }
    $at = & $offset $table
    $count = [BitConverter]::ToUInt32($bytes, $at + 24)
    if ($count -eq 0) { return @() }
    $names = & $offset ([BitConverter]::ToUInt32($bytes, $at + 32))
    for ($k = 0; $k -lt $count; $k++) {
        $start = & $offset ([BitConverter]::ToUInt32($bytes, $names + 4 * $k))
        $end = $start
        while ($bytes[$end] -ne 0) { $end++ }
        [System.Text.Encoding]::ASCII.GetString($bytes, $start, $end - $start)
    }
}

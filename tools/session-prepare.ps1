# Prepares one supervised session in the game (docs\IN_GAME_TEST_PLAN.md):
# backs the saves up, makes a disposable profile, proves that the session
# cannot write the primary save, and puts everything back afterwards.
#
#   backup   -Primary DIR[,DIR] [-Also DIR[,DIR]] -Backup NEWDIR
#            copies the folders with a SHA-256 of every file, and reads the copy back
#   verify   -Backup DIR            reads the backup again against its checksums
#   stage    -Backup DIR -Session NEWDIR [-DataFrom DIR]
#            makes the disposable profile: data\ (empty, or the copy of DIR out of
#            the backup) and cache\; prints what to run next
#   lock     -Backup DIR            takes from this Windows user the right to write in the -Primary folders
#   check    -Backup DIR -Session DIR -ConfigOutput FILE -LawfulCopy [-Allow DIR[,DIR]]
#            the proof. Exit code 0 and "PROVEN", or 2 and the reasons
#   compare  -Backup DIR [-Session DIR]   what differs from the backup; 1 when a primary folder does
#   unlock   -Backup DIR            gives the right to write back
#   restore  -Backup DIR [-Only DIR] [-Yes]   without -Yes it only says what it would do
#
# -Primary are the folders with the player's own saves. The session must not
# write them: they are locked and checked. -Also are folders the session may
# write and that are put back afterwards (mods\VodkaShop). The backup remembers
# which is which, so the later steps take only -Backup.
#
# It never starts the game or the launcher and never runs vodka.exe. What the
# layer says about its folders is brought to it as a file that the person at
# the PC made. What cannot be proven is refused: there is no switch that skips
# a check.
#
# Exit codes: 0 good, 1 something differs or is damaged, 2 refused.
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('backup', 'verify', 'stage', 'lock', 'check', 'compare', 'unlock', 'restore')][string]$Action,
    [string[]]$Primary = @(),
    [string[]]$Also = @(),
    [string]$Backup = '',
    [string]$Session = '',
    [string]$DataFrom = '',
    [string]$ConfigOutput = '',
    [string[]]$Allow = @(),
    [string]$Only = '',
    [switch]$LawfulCopy,
    [switch]$Yes,
    # Where saves are known to lie. One that exists and is not among the
    # primary folders means the backup is not complete. (A test gives its own.)
    [string[]]$Known = @((Join-Path $env:APPDATA 'app.skuza.vodka'), (Join-Path $env:LOCALAPPDATA 'larp'), 'D:\Larp'),
    # Programs that must be closed.
    [string[]]$Programs = @('vodka', 'larp')
)
$ErrorActionPreference = 'Stop'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$sumsName = 'SHA256SUMS.txt'

class Refused : System.Exception { Refused([string]$why) : base($why) {} }
function Deny([string]$why) { throw [Refused]::new($why) }

# --- paths -------------------------------------------------------------------

function Get-Full([string]$path) {
    if (-not $path) { Deny 'a folder was not given' }
    if (-not [IO.Path]::IsPathRooted($path) -or $path.StartsWith('\\')) { Deny "not a full path on a local drive: $path" }
    $full = [IO.Path]::GetFullPath($path).TrimEnd('\')
    if ($full.Length -lt 4) { Deny "a whole drive is not a folder to work on: $path" }
    return $full
}

function Test-Within([string]$path, [string]$folder) {
    return $path.Equals($folder, 'OrdinalIgnoreCase') -or $path.StartsWith($folder + '\', 'OrdinalIgnoreCase')
}

function Test-Overlap([string]$a, [string]$b) { return (Test-Within $a $b) -or (Test-Within $b $a) }

# A link would make every comparison of paths worthless: the folder, what lies
# above it and what is in it must be real.
function Assert-NoLinkAbove([string]$path) {
    for ($at = $path; $at -and $at.Length -gt 3; $at = [IO.Path]::GetDirectoryName($at)) {
        if (([IO.Directory]::Exists($at) -or [IO.File]::Exists($at)) -and ([IO.File]::GetAttributes($at) -band [IO.FileAttributes]::ReparsePoint)) {
            Deny "$at is a link to another place"
        }
    }
}

# Every folder and file below $folder, each as its path from there.
function Get-Tree([string]$folder) {
    Assert-NoLinkAbove $folder
    $tree = @{ Folders = New-Object System.Collections.Generic.List[string]; Files = New-Object System.Collections.Generic.List[string] }
    $todo = New-Object System.Collections.Generic.Stack[string]
    $todo.Push($folder)
    while ($todo.Count) {
        $at = $todo.Pop()
        $tree.Folders.Add($at)
        foreach ($entry in ([IO.DirectoryInfo]$at).GetFileSystemInfos()) {
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { Deny "$($entry.FullName) is a link to another place" }
            if ($entry -is [IO.DirectoryInfo]) { $todo.Push($entry.FullName) } else { $tree.Files.Add($entry.FullName.Substring($folder.Length + 1)) }
        }
    }
    $tree.Files.Sort([StringComparer]::OrdinalIgnoreCase)
    return $tree
}

function Get-Sha([string]$file) {
    $sha = [Security.Cryptography.SHA256]::Create()
    # Others may read; somebody who has it open for writing makes this fail,
    # unless the session is running and only a comparison is asked for.
    $stream = [IO.File]::Open($file, 'Open', 'Read', $(if ($script:Action -eq 'compare') { 'ReadWrite' } else { 'Read' }))
    try { return ([BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-', '').ToLowerInvariant() }
    finally { $stream.Dispose(); $sha.Dispose() }
}

function Get-Sums([string]$folder) {
    $sums = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([StringComparer]::OrdinalIgnoreCase)
    foreach ($file in (Get-Tree $folder).Files) { $sums[$file] = Get-Sha (Join-Path $folder $file) }
    return , $sums
}

function Compare-Sums($before, $now) {
    $lines = @()
    foreach ($file in $before.Keys) {
        if (-not $now.ContainsKey($file)) { $lines += "missing  $file" } elseif ($now[$file] -ne $before[$file]) { $lines += "changed  $file" }
    }
    foreach ($file in $now.Keys) { if (-not $before.ContainsKey($file)) { $lines += "new      $file" } }
    return , @($lines | Sort-Object)
}

function Assert-Closed {
    $running = @(Get-Process -Name $Programs -ErrorAction SilentlyContinue)
    if ($running.Count) { Deny "$(($running | ForEach-Object { $_.ProcessName } | Select-Object -Unique) -join ', ') is running: close it yourself first" }
}

# --- the backup --------------------------------------------------------------

# A backup is <dir>\0\..., <dir>\1\... (one folder for each source), sources.json,
# and SHA256SUMS.txt over all of it.
function New-Backup($sources, [string]$dest) {
    if (Test-Path -LiteralPath $dest) { Deny "$dest is there already: a backup is never written over" }
    Assert-NoLinkAbove $dest
    $bytes = 0
    $trees = @()
    foreach ($source in $sources) {
        if (Test-Overlap $dest $source.path) { Deny "the backup must not lie in, or around, $($source.path)" }
        $tree = Get-Tree $source.path
        foreach ($file in $tree.Files) { $bytes += ([IO.FileInfo](Join-Path $source.path $file)).Length }
        $trees += , $tree
    }
    $free = ([IO.DriveInfo]$dest.Substring(0, 1)).AvailableFreeSpace
    if ($free -lt $bytes + 64MB) { Deny ("not enough room on {0}: {1:N0} MB are needed, {2:N0} MB are free" -f $dest.Substring(0, 2), ($bytes / 1MB + 64), ($free / 1MB)) }

    [void][IO.Directory]::CreateDirectory($dest)
    $lines = New-Object System.Collections.Generic.List[string]
    for ($i = 0; $i -lt $sources.Count; ++$i) {
        $from = $sources[$i].path
        $to = Join-Path $dest "$i"
        foreach ($folder in $trees[$i].Folders) { [void][IO.Directory]::CreateDirectory($to + $folder.Substring($from.Length)) }
        foreach ($file in $trees[$i].Files) {
            $sum = Get-Sha (Join-Path $from $file)
            [IO.File]::Copy((Join-Path $from $file), (Join-Path $to $file), $false)
            $lines.Add("$sum  $i\$file")
        }
    }
    [IO.File]::WriteAllText((Join-Path $dest 'sources.json'), (ConvertTo-Json @{ made = (Get-Date -Format s); sources = @($sources) } -Depth 4), $utf8)
    $lines.Add("$(Get-Sha (Join-Path $dest 'sources.json'))  sources.json")
    [IO.File]::WriteAllLines((Join-Path $dest $sumsName), $lines, $utf8)

    # The source must be what it was when it was read, or the copy is of no one moment.
    $saved = Read-Backup $dest
    for ($i = 0; $i -lt $sources.Count; ++$i) {
        $differs = Compare-Sums $saved.Sums[$i] (Get-Sums $sources[$i].path)
        if ($differs.Count) { throw "$($sources[$i].path) changed while it was copied: $($differs[0]). The backup in $dest is not good" }
    }
    return $saved
}

# Reads a backup and every file in it. Throws when anything is not as it was written.
function Read-Backup([string]$dir) {
    $sumsFile = Join-Path $dir $sumsName
    if (-not (Test-Path -LiteralPath $sumsFile)) { Deny "$dir is not a backup of this script (no $sumsName)" }
    $expected = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([StringComparer]::OrdinalIgnoreCase)
    foreach ($line in [IO.File]::ReadAllLines($sumsFile, $utf8)) {
        if ($line -notmatch '^([0-9a-f]{64})  (.+)$') { throw "$sumsFile is damaged: $line" }
        $expected[$Matches[2]] = $Matches[1]
    }
    $actual = Get-Sums $dir
    [void]$actual.Remove($sumsName)
    $differs = Compare-Sums $expected $actual
    if ($differs.Count) { throw "the backup in $dir is damaged: $($differs.Count) file(s), the first: $($differs[0])" }
    if (-not $expected.ContainsKey('sources.json')) { throw "the backup in $dir does not say what it is of" }

    $sources = @((ConvertFrom-Json ([IO.File]::ReadAllText((Join-Path $dir 'sources.json'), $utf8))).sources)
    $sums = @()
    for ($i = 0; $i -lt $sources.Count; ++$i) {
        $one = New-Object 'System.Collections.Generic.Dictionary[string,string]' ([StringComparer]::OrdinalIgnoreCase)
        foreach ($key in $expected.Keys) { if ($key.StartsWith("$i\")) { $one[$key.Substring("$i\".Length)] = $expected[$key] } }
        $sums += , $one
    }
    return @{ Dir = $dir; Sources = $sources; Sums = $sums; Files = $expected.Count - 1 }
}

# --- the lock ----------------------------------------------------------------

# Denied to this user: creating, writing, renaming and deleting, in the folder
# and in all below it. Reading stays, and so does changing the rights, which is
# how it is taken off again. Whatever the game starts runs as the same user.
function Get-LockRule {
    $rights = [Security.AccessControl.FileSystemRights]'WriteData, AppendData, WriteExtendedAttributes, WriteAttributes, DeleteSubdirectoriesAndFiles, Delete'
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User
    return [Security.AccessControl.FileSystemAccessRule]::new($user, $rights, 'ContainerInherit, ObjectInherit', 'None', 'Deny')
}

function Test-LockRule([string]$folder) {
    $rule = Get-LockRule
    $acl = [IO.Directory]::GetAccessControl($folder, 'Access')
    foreach ($have in $acl.GetAccessRules($true, $false, [Security.Principal.SecurityIdentifier])) {
        if ($have.AccessControlType -eq 'Deny' -and $have.IdentityReference -eq $rule.IdentityReference -and $have.FileSystemRights -eq $rule.FileSystemRights) { return $true }
    }
    return $false
}

function Set-Lock([string]$folder, [bool]$on) {
    $acl = [IO.Directory]::GetAccessControl($folder, 'Access')
    if ($on) { $acl.AddAccessRule((Get-LockRule)) } else { $acl.RemoveAccessRuleSpecific((Get-LockRule)) }
    [IO.Directory]::SetAccessControl($folder, $acl)
}

# Tries it: opens every file for writing (and writes nothing), and, where no
# file could be opened, makes a file in every folder. Returns what could be written.
function Get-Writable([string]$folder) {
    if (-not (Test-LockRule $folder)) { return "$folder is not locked" }
    $tree = Get-Tree $folder
    $open = @()
    foreach ($file in $tree.Files) {
        $path = Join-Path $folder $file
        try { [IO.File]::Open($path, 'Open', 'Write', 'ReadWrite, Delete').Dispose(); $open += "$path can be written" }
        catch { if ($_.Exception.InnerException -isnot [UnauthorizedAccessException]) { $open += "$path could not be tried: $($_.Exception.InnerException.Message)" } }
    }
    if ($open.Count) { return $open }
    foreach ($at in $tree.Folders) {
        $path = Join-Path $at "session-prepare-$([guid]::NewGuid().ToString('N')).tmp"
        try { [IO.FileStream]::new($path, 'CreateNew', 'Write', 'None', 16, 'DeleteOnClose').Dispose(); $open += "a file can be made in $at" }
        catch { if ($_.Exception.InnerException -isnot [UnauthorizedAccessException]) { $open += "$at could not be tried: $($_.Exception.InnerException.Message)" } }
    }
    return $open
}

# --- what the layer says -----------------------------------------------------

# The folders in the output of `vodka.exe config`. Its form is not known, so
# every full path in the text counts, and one that cannot be read as a plain
# path is a reason to refuse.
function Get-NamedPaths([string]$text) {
    $found = @()
    foreach ($line in ($text -split "\r?\n")) {
        $line = [Environment]::ExpandEnvironmentVariables($line).Replace('/', '\')
        $line = [regex]::Replace($line, '(?<=.)\\{2,}', '\')
        foreach ($m in [regex]::Matches($line, '(?<![A-Za-z0-9])[A-Za-z]:\\[^"''|<>*?\t]*')) {
            $found += $m.Value.Trim().TrimEnd('\', ',', ';', ')', ']', '}').Trim()
        }
        if ($line -match '(^|[\s"''=])\\[^\s\\]+\\') { $found += "?$($line.Trim())" }
        if ($line -match '%[A-Za-z_]+%|(^|[\s"''=])~\\|(^|\\)\.\.(\\|$)') { $found += "?$($line.Trim())" }
    }
    return , @($found | Select-Object -Unique)
}

# --- the actions -------------------------------------------------------------

function Invoke-Backup {
    if (-not $Primary.Count) { Deny 'name the folders with the saves: -Primary DIR[,DIR]' }
    $sources = @()
    foreach ($p in $Primary) { $sources += @{ path = (Get-Full $p); primary = $true } }
    foreach ($p in $Also) { $sources += @{ path = (Get-Full $p); primary = $false } }
    for ($i = 0; $i -lt $sources.Count; ++$i) {
        if (-not [IO.Directory]::Exists($sources[$i].path)) { Deny "no such folder: $($sources[$i].path)" }
        for ($j = 0; $j -lt $i; ++$j) { if (Test-Overlap $sources[$i].path $sources[$j].path) { Deny "$($sources[$i].path) and $($sources[$j].path) overlap" } }
    }
    Assert-Closed
    $saved = New-Backup $sources (Get-Full $Backup)
    Write-Host "backup: $($saved.Files) file(s) of $($sources.Count) folder(s) in $($saved.Dir), read back and equal"
    Write-Host "checksum of the list: $(Get-Sha (Join-Path $saved.Dir $sumsName))  (write it down)"
}

function Invoke-Stage($saved) {
    $dir = Get-Full $Session
    if (Test-Path -LiteralPath $dir) { Deny "$dir is there already: a disposable profile starts new" }
    Assert-NoLinkAbove $dir
    foreach ($folder in @($saved.Dir) + @($saved.Sources | ForEach-Object { $_.path }) + @($Known)) {
        if (Test-Overlap $dir $folder) { Deny "the session's folder must not lie in, or around, $folder" }
    }
    $data = Join-Path $dir 'data'
    $from = $null
    if ($DataFrom) {
        $wanted = Get-Full $DataFrom
        for ($i = 0; $i -lt $saved.Sources.Count; ++$i) {
            if (Test-Within $wanted $saved.Sources[$i].path) { $from = (Join-Path $saved.Dir "$i") + $wanted.Substring($saved.Sources[$i].path.Length) }
        }
        if (-not $from -or -not [IO.Directory]::Exists($from)) { Deny "$wanted is not in the backup" }
    }
    [void][IO.Directory]::CreateDirectory($data)
    [void][IO.Directory]::CreateDirectory((Join-Path $dir 'cache'))
    if ($from) {
        $tree = Get-Tree $from
        foreach ($folder in $tree.Folders) { [void][IO.Directory]::CreateDirectory($data + $folder.Substring($from.Length)) }
        foreach ($file in $tree.Files) { [IO.File]::Copy((Join-Path $from $file), (Join-Path $data $file), $false) }
        $differs = Compare-Sums (Get-Sums $from) (Get-Sums $data)
        if ($differs.Count) { throw "the copy differs: $($differs[0])" }
        Write-Host "stage: $($tree.Files.Count) file(s) copied out of the backup into $data"
    } else { Write-Host "stage: $data is empty" }
    [IO.File]::WriteAllText((Join-Path $dir 'session.json'), (ConvertTo-Json @{ made = (Get-Date).ToString('o'); backup = $saved.Dir }), $utf8)
    Write-Host 'next, in the PowerShell window the game will be started from:'
    Write-Host "  `$env:LARP_DATA_DIR = '$data'"
    Write-Host "  `$env:LARP_CACHE_DIR = '$(Join-Path $dir 'cache')'"
    Write-Host "  .\vodka.exe config > '$(Join-Path $dir 'config.txt')'"
    Write-Host 'then: lock, check'
}

function Invoke-Check($saved) {
    $dir = Get-Full $Session
    $start = Join-Path $dir 'proven.json'
    if ([IO.File]::Exists($start)) { [IO.File]::Delete($start) }   # an older proof proves nothing now
    if (-not [IO.File]::Exists((Join-Path $dir 'session.json'))) { Deny "$dir was not made by stage" }
    $about = ConvertFrom-Json ([IO.File]::ReadAllText((Join-Path $dir 'session.json'), $utf8))
    $data = Join-Path $dir 'data'
    $cache = Join-Path $dir 'cache'
    $script:reasons = @()
    function Check-Step([string]$what, $against) {
        $against = @($against | Where-Object { $_ })
        if (-not $against.Count) { Write-Host "  [ok] $what"; return }
        Write-Host "  [NO] $what"
        foreach ($why in ($against | Select-Object -First 5)) { Write-Host "       $why" }
        if ($against.Count -gt 5) { Write-Host "       and $($against.Count - 5) more" }
        $script:reasons += $what
    }

    Check-Step 'the copy of the game was obtained lawfully (the word of the person at the PC)' $(if (-not $LawfulCopy) { '-LawfulCopy was not given' })
    Check-Step 'this session belongs to this backup' $(if ($about.backup -ne $saved.Dir) { "it was made from $($about.backup)" })

    $primaries = @($saved.Sources | Where-Object { $_.primary } | ForEach-Object { $_.path })
    Check-Step 'every known place of saves is in the backup as a primary folder' $(
        foreach ($place in $Known) {
            if ((Test-Path -LiteralPath $place) -and -not @($primaries | Where-Object { Test-Overlap $_ $place }).Count) { "$place is there and was not backed up" }
        })
    Check-Step 'the primary folders are what the backup holds' $(
        for ($i = 0; $i -lt $saved.Sources.Count; ++$i) {
            if ($saved.Sources[$i].primary) { foreach ($line in (Compare-Sums $saved.Sums[$i] (Get-Sums $saved.Sources[$i].path))) { "$($saved.Sources[$i].path): $line" } }
        })
    Check-Step 'nothing can be written in the primary folders (tried, file by file)' $(foreach ($p in $primaries) { Get-Writable $p })
    Check-Step 'the disposable profile is a place of its own' $(
        foreach ($folder in $data, $cache) { if (-not [IO.Directory]::Exists($folder)) { "$folder is missing" } else { [void](Get-Tree $folder) } }
        foreach ($p in $primaries) { if (Test-Overlap $dir $p) { "it overlaps $p" } })

    Check-Step 'the layer names the disposable folders, and no other' $(
        if (-not $ConfigOutput) { 'no output of "vodka.exe config" was given (-ConfigOutput FILE)' }
        elseif (-not [IO.File]::Exists((Get-Full $ConfigOutput))) { "no such file: $ConfigOutput" }
        elseif ([IO.File]::GetLastWriteTime((Get-Full $ConfigOutput)) -lt [datetime]$about.made) { 'the output is older than the disposable profile' }
        else {
            $allowed = @($Allow | Where-Object { $_ } | ForEach-Object { Get-Full $_ })
            foreach ($a in $allowed) { foreach ($p in $primaries) { if (Test-Overlap $a $p) { "-Allow $a would allow $p" } } }
            $paths = Get-NamedPaths ([IO.File]::ReadAllText((Get-Full $ConfigOutput)))
            if (-not @($paths | Where-Object { Test-Within $_ $data }).Count) { "$data is not in it" }
            if (-not @($paths | Where-Object { Test-Within $_ $cache }).Count) { "$cache is not in it" }
            foreach ($path in $paths) {
                if ($path.StartsWith('?')) { "this line cannot be judged: $($path.Substring(1))"; continue }
                $inside = @($primaries | Where-Object { Test-Within $path $_ })
                if ($inside.Count) { "it names $path, which is the primary save"; continue }
                if (-not @(@($data, $cache) + $allowed | Where-Object { Test-Within $path $_ }).Count) { "it also names $path (if that is only the game's folder: -Allow)" }
            }
        })

    if ($script:reasons.Count) { Deny "NOT PROVEN, $($script:reasons.Count) of 7 checks say no. Do not start the game." }
    [IO.File]::WriteAllText($start, (ConvertTo-Json @{ time = (Get-Date).ToString('o'); data = $data; cache = $cache; config = (Get-Sha (Get-Full $ConfigOutput)) }), $utf8)
    Write-Host 'PROVEN: this session cannot write the primary save.'
    Write-Host 'It holds for a game started from the window in which "config" was run, and until "unlock".'
}

function Invoke-Compare($saved) {
    $bad = 0
    for ($i = 0; $i -lt $saved.Sources.Count; ++$i) {
        $source = $saved.Sources[$i]
        $differs = if ([IO.Directory]::Exists($source.path)) { Compare-Sums $saved.Sums[$i] (Get-Sums $source.path) } else { , @('missing  the whole folder') }
        $kind = if ($source.primary) { 'primary' } else { 'also' }
        Write-Host "$kind $($source.path): $(if ($differs.Count) { "$($differs.Count) file(s) differ" } else { 'unchanged' })"
        foreach ($line in $differs) { Write-Host "  $line" }
        if ($source.primary) { $bad += $differs.Count }
    }
    if ($Session) {
        $dir = Get-Full $Session
        $proof = Join-Path $dir 'proven.json'
        if (-not [IO.File]::Exists($proof)) { Deny "$dir has no proof: check was not passed" }
        $since = [IO.File]::GetLastWriteTimeUtc($proof)
        $data = Join-Path $dir 'data'
        $written = @((Get-Tree $data).Files | Where-Object { [IO.File]::GetLastWriteTimeUtc((Join-Path $data $_)) -gt $since })
        Write-Host "session ${data}: $($written.Count) file(s) written since the check$(if (-not $written.Count) { ': the game did not use it (or has not saved yet)' })"
    }
    return $bad -eq 0
}

function Invoke-Restore($saved) {
    $chosen = @()
    $wanted = if ($Only) { Get-Full $Only } else { '' }
    for ($i = 0; $i -lt $saved.Sources.Count; ++$i) { if (-not $wanted -or $saved.Sources[$i].path.Equals($wanted, 'OrdinalIgnoreCase')) { $chosen += $i } }
    if (-not $chosen.Count) { Deny "$wanted is not in the backup" }
    Assert-Closed
    $work = @()
    foreach ($i in $chosen) {
        $path = $saved.Sources[$i].path
        Assert-NoLinkAbove $path
        if ([IO.Directory]::Exists($path)) {
            if (Test-LockRule $path) { Deny "$path is locked: unlock first" }
            $differs = Compare-Sums $saved.Sums[$i] (Get-Sums $path)
        } else { $differs = @($saved.Sums[$i].Keys | ForEach-Object { "missing  $_" }) }
        Write-Host "${path}: $(if ($differs.Count) { "$($differs.Count) file(s) to put back" } else { 'is as in the backup' })"
        foreach ($line in $differs) { Write-Host "  $line" }
        if ($differs.Count) { $work += @{ Index = $i; Path = $path; Differs = $differs } }
    }
    if (-not $work.Count) { return }
    if (-not $Yes) { Write-Host 'nothing was changed: run it again with -Yes to do this'; return }

    # What is there now is kept too: a restore can be the mistake.
    $now = @($work | Where-Object { [IO.Directory]::Exists($_.Path) } | ForEach-Object { @{ path = $_.Path; primary = $false } })
    if ($now.Count) {
        $kept = New-Backup $now "$($saved.Dir)-before-restore-$(Get-Date -Format 'yyyyMMdd-HHmmss-fff')"
        Write-Host "what was there is kept in $($kept.Dir)"
    }
    foreach ($item in $work) {
        foreach ($line in $item.Differs) {
            $file = $line.Substring(9)
            $target = Join-Path $item.Path $file
            if ($line.StartsWith('new')) { [IO.File]::SetAttributes($target, 'Normal'); [IO.File]::Delete($target); continue }
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
            if ([IO.File]::Exists($target)) { [IO.File]::SetAttributes($target, 'Normal') }
            [IO.File]::Copy((Join-Path (Join-Path $saved.Dir "$($item.Index)") $file), $target, $true)
        }
        $left = Compare-Sums $saved.Sums[$item.Index] (Get-Sums $item.Path)
        if ($left.Count) { throw "$($item.Path) is still not as in the backup: $($left[0])" }
        Write-Host "$($item.Path): put back, read and equal"
    }
}

try {
    if ($Action -eq 'backup') { Invoke-Backup; exit 0 }
    $saved = Read-Backup (Get-Full $Backup)
    $primaries = @($saved.Sources | Where-Object { $_.primary } | ForEach-Object { $_.path })
    switch ($Action) {
        'verify' { Write-Host "verify: $($saved.Files) file(s) in $($saved.Dir) are as they were written" }
        'stage' { Invoke-Stage $saved }
        'lock' {
            Assert-Closed
            foreach ($p in $primaries) { if (-not (Test-LockRule $p)) { Set-Lock $p $true } }
            $open = @(foreach ($p in $primaries) { Get-Writable $p })
            if ($open.Count) { Deny "the lock does not hold: $($open[0]). Run unlock; do not start the game" }
            Write-Host "lock: nothing can be written in $($primaries -join ', ')"
        }
        'check' { Assert-Closed; Invoke-Check $saved }
        'compare' { if (-not (Invoke-Compare $saved)) { exit 1 } }
        'unlock' {
            Assert-Closed
            foreach ($p in $primaries) { if (Test-LockRule $p) { Set-Lock $p $false } }
            $still = @($primaries | Where-Object { Test-LockRule $_ })
            if ($still.Count) { throw "still locked: $($still -join ', ')" }
            Write-Host "unlock: $($primaries -join ', ') can be written again"
        }
        'restore' { Invoke-Restore $saved }
    }
    exit 0
} catch [Refused] {
    Write-Host "refused: $($_.Exception.Message)"
    exit 2
} catch {
    Write-Host "failed: $($_.Exception.Message)"
    exit 1
}

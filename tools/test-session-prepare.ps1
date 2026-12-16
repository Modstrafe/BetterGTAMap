# Tests tools\session-prepare.ps1 on made-up folders. It touches no save and
# no folder of the game, and starts nothing.
#
#   tools\test-session-prepare.ps1 [-Work DIR]    DIR gets a new folder that is removed at the end
param([string]$Work = $env:TEMP)
$ErrorActionPreference = 'Stop'
$tool = Join-Path $PSScriptRoot 'session-prepare.ps1'
$root = Join-Path ([IO.Path]::GetFullPath($Work)) "session-prepare-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
$script:failed = @()
$script:count = 0

$primary = Join-Path $root 'player\app data'   # a name with a space, as real ones have
$mod = Join-Path $root 'game\mods\VodkaShop'
$backup = Join-Path $root 'backup'
$session = Join-Path $root 'session'
$config = Join-Path $session 'config.txt'

function Put([string]$file, [string]$text) {
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
    [IO.File]::WriteAllText($file, $text)
}

# Runs the tool; what it said is in $script:said. No place of the real PC is
# looked at (-Known) and no real program stands in the way (-Programs).
function Run([hashtable]$with) {
    $all = @{ Known = @((Join-Path $root 'player')); Programs = @('no-such-program-here') }
    foreach ($key in $with.Keys) { $all[$key] = $with[$key] }
    $script:said = (& $tool @all 6>&1 | Out-String)
    return $LASTEXITCODE
}

function Expect([string]$name, [bool]$ok) {
    ++$script:count
    if ($ok) { Write-Host "  [ok] $name" } else { Write-Host "  [FAIL] $name"; Write-Host $script:said; $script:failed += $name }
}

function Said([string]$text) { return $script:said.Replace("`r`n", '').Contains($text) }

function Check([hashtable]$with = @{}) {
    $all = @{ Action = 'check'; Backup = $backup; Session = $session; ConfigOutput = $config; LawfulCopy = $true }
    foreach ($key in $with.Keys) { $all[$key] = $with[$key] }
    return Run $all
}

function Config([string]$text) { [IO.File]::WriteAllText($config, $text) }

try {
    Put "$primary\saves\slot 1.sav" 'one'
    Put "$primary\saves\slot2.sav" 'two'
    Put "$primary\settings.json" '{}'
    [void][IO.Directory]::CreateDirectory("$primary\empty")
    Put "$mod\saves\default.json" '{"owned":[]}'

    Write-Host '== Backup'
    Expect 'a backup into the save itself is refused' ((Run @{ Action = 'backup'; Primary = $primary; Backup = "$primary\b" }) -eq 2)
    Expect 'a backup while a named program runs is refused' ((Run @{ Action = 'backup'; Primary = $primary; Backup = $backup; Programs = @((Get-Process -Id $PID).ProcessName) }) -eq 2 -and (Said 'is running'))
    Expect 'a folder that is not there is refused' ((Run @{ Action = 'backup'; Primary = "$root\nothing"; Backup = $backup }) -eq 2)
    Expect 'folders inside each other are refused' ((Run @{ Action = 'backup'; Primary = $primary, "$primary\saves"; Backup = $backup }) -eq 2)
    Expect 'nothing was made by what was refused' (-not (Test-Path $backup))
    $open = [IO.File]::Open("$primary\settings.json", 'Open', 'ReadWrite', 'ReadWrite')
    Expect 'a save that somebody is writing is not backed up' ((Run @{ Action = 'backup'; Primary = $primary; Backup = "$root\busy" }) -eq 1)
    $open.Dispose()
    Expect 'the backup is made' ((Run @{ Action = 'backup'; Primary = $primary; Also = $mod; Backup = $backup }) -eq 0)
    Expect 'it is read back' ((Run @{ Action = 'verify'; Backup = $backup }) -eq 0 -and (Said '4 file(s)'))
    Expect 'it is never written over' ((Run @{ Action = 'backup'; Primary = $primary; Backup = $backup }) -eq 2)

    Copy-Item $backup "$root\damaged" -Recurse
    Put "$root\damaged\0\saves\slot2.sav" 'twO'
    Expect 'a damaged backup is found' ((Run @{ Action = 'verify'; Backup = "$root\damaged" }) -eq 1 -and (Said 'slot2.sav'))
    Expect 'nothing is restored from it' ((Run @{ Action = 'restore'; Backup = "$root\damaged"; Yes = $true }) -eq 1)

    Write-Host '== The disposable profile'
    Expect 'a profile inside the save is refused' ((Run @{ Action = 'stage'; Backup = $backup; Session = "$primary\session" }) -eq 2)
    Expect 'a profile from outside the backup is refused' ((Run @{ Action = 'stage'; Backup = $backup; Session = $session; DataFrom = "$root\game" }) -eq 2 -and -not (Test-Path $session))
    Expect 'it can start empty' ((Run @{ Action = 'stage'; Backup = $backup; Session = "$root\fresh" }) -eq 0 -and @(Get-ChildItem "$root\fresh\data").Count -eq 0)
    Expect 'it is copied out of the backup' ((Run @{ Action = 'stage'; Backup = $backup; Session = $session; DataFrom = $primary }) -eq 0 -and [IO.File]::ReadAllText("$session\data\saves\slot 1.sav") -eq 'one')
    Expect 'it is not made twice' ((Run @{ Action = 'stage'; Backup = $backup; Session = $session }) -eq 2)

    Write-Host '== The proof: everything that is missing is a no'
    $good = "data dir : $session\data`r`ncache dir: $session\cache`r`n"
    Config $good
    Expect 'not locked: no' ((Check) -eq 2 -and (Said 'is not locked'))
    Expect 'and nothing in the save was touched by asking' ((Run @{ Action = 'compare'; Backup = $backup }) -eq 0)
    Expect 'the lock is set and holds' ((Run @{ Action = 'lock'; Backup = $backup }) -eq 0)
    $wrote = $true; try { [IO.File]::WriteAllText("$primary\saves\slot2.sav", 'x') } catch { $wrote = $false }
    Expect 'a save cannot be written' (-not $wrote)
    $wrote = $true; try { [IO.File]::Delete("$primary\saves\slot2.sav") } catch { $wrote = $false }
    Expect 'nor deleted' (-not $wrote)
    $wrote = $true; try { [IO.File]::Move("$primary\saves\slot2.sav", "$primary\saves\slot3.sav") } catch { $wrote = $false }
    Expect 'nor renamed' (-not $wrote)
    $wrote = $true; try { [IO.File]::WriteAllText("$primary\empty\new.sav", 'x') } catch { $wrote = $false }
    Expect 'nor a new one made' (-not $wrote)
    Expect 'it can still be read' ([IO.File]::ReadAllText("$primary\saves\slot2.sav") -eq 'two')

    Expect 'with all of it: proven' ((Check) -eq 0 -and (Said 'PROVEN: ') -and (Test-Path "$session\proven.json"))
    Expect 'without the word about the copy of the game: no' ((Check @{ LawfulCopy = $false }) -eq 2)
    Expect 'a proof that fails later takes the earlier one back' (-not (Test-Path "$session\proven.json"))
    Expect 'without the output of the layer: no' ((Check @{ ConfigOutput = '' }) -eq 2)
    Config ''
    Expect 'an empty output: no' ((Check) -eq 2)
    Config "data dir : $primary`r`ncache dir: $session\cache`r`n"
    Expect 'the layer still uses the save: no' ((Check) -eq 2 -and (Said 'which is the primary save'))
    Config "$good`r`nsaves: $primary\saves`r`n"
    Expect 'it names the save beside the new folders: no' ((Check) -eq 2)
    Config "data dir : $session\data-old`r`ncache dir: $session\cache`r`n"
    Expect 'a folder that only begins the same: no' ((Check) -eq 2)
    Config "data dir : $session\data\..\..\player`r`ncache dir: $session\cache`r`n$good"
    Expect 'a path that climbs out: no' ((Check) -eq 2 -and (Said 'cannot be judged'))
    Config "$good`r`ngame: $root\game`r`n"
    Expect 'a folder nobody explained: no' ((Check) -eq 2 -and (Said 'it also names'))
    Expect 'the same one explained: proven' ((Check @{ Allow = "$root\game" }) -eq 0)
    Expect 'an explanation that covers the save: no' ((Check @{ Allow = $root }) -eq 2)
    Config (ConvertTo-Json @{ data = "$session\data"; cache = "$session/cache" })
    Expect 'the output may be JSON, with slashes either way' ((Check) -eq 0)
    $good > $config   # UTF-16, as Windows PowerShell writes it
    Expect 'or what ">" writes' ((Check) -eq 0)
    Config $good
    [IO.File]::SetLastWriteTime($config, (Get-Date).AddDays(-1))
    Expect 'an output from before: no' ((Check) -eq 2 -and (Said 'older than'))
    Config $good
    [void][IO.Directory]::CreateDirectory("$root\other saves")
    Expect 'a known place that was not backed up: no' ((Check @{ Known = $primary, "$root\other saves" }) -eq 2 -and (Said 'was not backed up'))
    Expect 'a session of another backup: no' ((Check @{ Session = "$root\fresh"; Backup = $backup; ConfigOutput = $config }) -eq 2)
    cmd /c mklink /J "$session\data\linked" "$primary" | Out-Null
    Expect 'a link out of the profile into the save: no' ((Check) -eq 2 -and (Said 'is a link'))
    [IO.Directory]::Delete("$session\data\linked")

    # A file with rights of its own does not take the lock from its folder.
    [void](Run @{ Action = 'unlock'; Backup = $backup })
    $file = "$primary\saves\slot2.sav"
    $acl = [IO.File]::GetAccessControl($file, 'Access')
    $acl.SetAccessRuleProtection($true, $true)
    [IO.File]::SetAccessControl($file, $acl)
    Expect 'a file that escapes the lock is found when locking' ((Run @{ Action = 'lock'; Backup = $backup }) -eq 2 -and (Said 'slot2.sav can be written'))
    Expect 'and when checking' ((Check) -eq 2)
    [void](Run @{ Action = 'unlock'; Backup = $backup })
    [IO.File]::Delete($file)   # made anew it has the rights of its folder again
    Put $file 'two'

    Write-Host '== Afterwards'
    Expect 'locked and proven again' ((Run @{ Action = 'lock'; Backup = $backup }) -eq 0 -and (Check) -eq 0)
    Expect 'a profile the game never wrote is pointed out' ((Run @{ Action = 'compare'; Backup = $backup; Session = $session }) -eq 0 -and (Said 'did not use it'))
    Put "$session\data\saves\slot 1.sav" 'played'
    [IO.File]::SetLastWriteTime("$session\data\saves\slot 1.sav", (Get-Date).AddMinutes(1))
    Put "$mod\saves\session.json" '{}'
    Expect 'the save is unchanged, the mod folder is reported, the profile was used' ((Run @{ Action = 'compare'; Backup = $backup; Session = $session }) -eq 0 -and (Said '1 file(s) written since') -and (Said 'session.json'))
    Expect 'nothing is restored into a locked folder' ((Run @{ Action = 'restore'; Backup = $backup; Yes = $true }) -eq 2 -and (Said 'unlock first'))
    Expect 'unlock' ((Run @{ Action = 'unlock'; Backup = $backup }) -eq 0)
    Put "$primary\saves\slot2.sav" 'changed'
    Put "$primary\saves\autosave.sav" 'new'
    [IO.File]::Delete("$primary\saves\slot 1.sav")
    Expect 'a change of the save is an error' ((Run @{ Action = 'compare'; Backup = $backup }) -eq 1 -and (Said '3 file(s) differ'))
    Expect 'restore first only says what it would do' ((Run @{ Action = 'restore'; Backup = $backup }) -eq 0 -and (Said 'nothing was changed') -and [IO.File]::ReadAllText("$primary\saves\slot2.sav") -eq 'changed')
    Expect 'one folder can be restored alone' ((Run @{ Action = 'restore'; Backup = $backup; Only = $mod; Yes = $true }) -eq 0 -and -not (Test-Path "$mod\saves\session.json") -and (Test-Path "$primary\saves\autosave.sav"))
    Expect 'restore' ((Run @{ Action = 'restore'; Backup = $backup; Yes = $true }) -eq 0)
    Expect 'all is as it was' ((Run @{ Action = 'compare'; Backup = $backup }) -eq 0 -and [IO.File]::ReadAllText("$primary\saves\slot 1.sav") -eq 'one')
    Expect 'what the restore replaced is kept' (@(Get-ChildItem "$backup-before-restore-*\0\saves\autosave.sav").Count -eq 1)
    Remove-Item $primary -Recurse -Force -Confirm:$false
    Expect 'a save that is gone entirely comes back' ((Run @{ Action = 'restore'; Backup = $backup; Yes = $true }) -eq 0 -and [IO.File]::ReadAllText("$primary\settings.json") -eq '{}')
} finally {
    # The lock must be off before the folder can go.
    if (Test-Path $backup) { [void](Run @{ Action = 'unlock'; Backup = $backup }) }
    if (Test-Path $root) { Remove-Item $root -Recurse -Force -Confirm:$false }
}

if ($script:failed.Count) { Write-Host "$($script:failed.Count) of $($script:count) checks failed"; exit 1 }
Write-Host "$($script:count) checks, 0 failed"
exit 0

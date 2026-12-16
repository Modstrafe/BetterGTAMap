# Runs every test that needs no game:
#
#   1. vmod_unit: the SDK and the shop's logic;
#   2. vmod_host: a stand-in for the layer loads the built mods from a folder,
#      maps a fake title and plays a whole session against it ("fresh"), then
#      a second one over the same folder ("restart": what was bought must stay);
#      the phone's screens are saved as pictures in build\stage;
#   3. what the run left on disk: the ownership record, the save backup, the logs;
#   4. vmod_host again with the data that ships, for a build in which nothing
#      is found yet: the menu works, nothing is sold, the title is not touched;
#   5. the probe: asked through its files, then made to record four steps,
#      and the recording read back with vmod_snap;
#   6. a new build without a new game (docs\kb\hot-reload.md): the shop is
#      stopped, unloaded and loaded again twenty times and what it left behind
#      is counted; the probe does the same with its `load`, `unload`, `reload`;
#      tools\reload.ps1 swaps the mod in a host that keeps running, and says
#      why not where there is no probe, no game, or no leave to write.
#
#   tools\test.ps1                      tests build\
#   tools\test.ps1 -BuildDir build-mingw
#   tools\test.ps1 -Quiet               for a PC somebody is working on: the two
#                                       checks that show a small window for a few
#                                       seconds, and the one that sets a keyboard
#                                       hook, are left out (as they are while the
#                                       game runs)
param(
    [string]$BuildDir = 'build',
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$build = Join-Path $root $BuildDir
$failed = @()

function Test-Step([string]$name, [bool]$ok) {
    if ($ok) { Write-Host "  [ok] $name" } else { Write-Host "  [FAIL] $name"; $script:failed += $name }
}

foreach ($file in 'vmod_unit.exe', 'vmod_host.exe', 'vmod_snap.exe', 'VodkaShop.dll', 'HelloVodka.dll', 'VodkaProbe.dll', 'larp-image-00000000fa4e7173.dll') {
    if (-not (Test-Path (Join-Path $build $file))) { throw "$file is missing in $build - run tools\build.ps1 first" }
}

Write-Host '== Unit tests'
& (Join-Path $build 'vmod_unit.exe')
Test-Step 'unit tests' ($LASTEXITCODE -eq 0)

# A mods folder laid out the way a player has it, with the test data.
$stage = Join-Path $build 'stage'
if (Test-Path $stage) { Remove-Item -Recurse -Force -Confirm:$false $stage }
$mods = Join-Path $stage 'mods'
New-Item -ItemType Directory -Force (Join-Path $mods 'VodkaShop\builds') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $mods 'HelloVodka') | Out-Null
Copy-Item (Join-Path $build 'VodkaShop.dll'), (Join-Path $build 'HelloVodka.dll') $mods
Copy-Item (Join-Path $root 'tests\data\shop.json'), (Join-Path $root 'tests\data\catalog.json') (Join-Path $mods 'VodkaShop')
Copy-Item (Join-Path $root 'tests\data\builds\*.json') (Join-Path $mods 'VodkaShop\builds')
Set-Content -Path (Join-Path $mods 'HelloVodka\hello.json') -Value '{ "title": { "min_size_mb": 0 } }' -Encoding ascii

# A stand-in for the layer's save folder: the mod must copy it and never change it.
$saves = Join-Path $stage 'layer\data\7952987A\saves'
New-Item -ItemType Directory -Force $saves | Out-Null
$save = Join-Path $saves 'slot0.sav'
Set-Content -Path $save -Value 'a stand-in for a save file' -Encoding ascii
$saveHash = (Get-FileHash $save -Algorithm SHA256).Hash
$env:VMOD_TEST_SAVES = Join-Path $stage 'layer\data'

$title = Join-Path $build 'larp-image-00000000fa4e7173.dll'
$hostExe = Join-Path $build 'vmod_host.exe'
$pictures = Join-Path $stage 'phone'

Write-Host '== A first session against the fake title'
& $hostExe $mods $title fresh $pictures
Test-Step 'first session' ($LASTEXITCODE -eq 0)

$helloLog = Join-Path $mods 'HelloVodka\HelloVodka.log'
$hello = ''
if (Test-Path $helloLog) { $hello = Get-Content $helloLog -Raw }
Test-Step 'HelloVodka found the title and scanned it' ($hello -match 'title found: build 00000000fa4e7173' -and $hello -match 'pattern scan:')

Write-Host '== A second session over the same folder'
& $hostExe $mods $title restart (Join-Path $stage 'phone-restart')
Test-Step 'second session' ($LASTEXITCODE -eq 0)

Write-Host '== What the sessions left on disk'
$record = Join-Path $mods 'VodkaShop\saves\test-slot.json'
$owned = @()
if (Test-Path $record) { $owned = @((Get-Content $record -Raw | ConvertFrom-Json).owned | ForEach-Object { $_.id }) }
Test-Step 'the ownership record holds the three purchases' (($owned -join ',') -eq 'car.alpha,prop.garage,gem.ring')
$copies = @(Get-ChildItem (Join-Path $mods 'VodkaShop\backups') -Recurse -Filter 'slot0.sav' -ErrorAction SilentlyContinue)
Test-Step 'each session copied the save folder aside first' ($copies.Count -eq 2)
$same = $true
foreach ($copy in $copies) { if ((Get-FileHash $copy.FullName -Algorithm SHA256).Hash -ne $saveHash) { $same = $false } }
Test-Step 'the copies match the original' ($same -and $copies.Count -gt 0)
Test-Step 'the original save file is unchanged' ((Get-FileHash $save -Algorithm SHA256).Hash -eq $saveHash)
Test-Step 'nothing else appeared in the save folder' (@(Get-ChildItem $saves -Recurse -File).Count -eq 1)

# The data that ships (mods\shop\data), against a title whose module carries
# the real build's name. Nothing of that build is found yet, so the mod must
# show its menu, refuse to sell and leave the title alone.
Write-Host '== The shipped data, for a build in which nothing is found yet'
$shipped = Join-Path $root 'mods\shop\data'
$locked = Join-Path $stage 'locked'
$lockedData = Join-Path $locked 'mods\VodkaShop'
New-Item -ItemType Directory -Force (Join-Path $lockedData 'builds') | Out-Null
Copy-Item (Join-Path $build 'VodkaShop.dll') (Join-Path $locked 'mods')
Copy-Item (Join-Path $shipped 'catalog.json'), (Join-Path $shipped 'theme.json') $lockedData
Copy-Item (Join-Path $shipped 'builds\*.json') (Join-Path $lockedData 'builds')
# The shipped settings, but with a title of any size and the test's save folder.
$settings = Get-Content (Join-Path $shipped 'shop.json') -Raw -Encoding UTF8
$edited = $settings -replace '"min_size_mb":\s*\d+,\s*"settle_ms":\s*\d+', '"min_size_mb": 0, "settle_ms": 100'
$edited = $edited -replace '"folders":\s*\[[^\]]*\]', '"folders": ["%VMOD_TEST_SAVES%"]'
Test-Step 'the shipped shop.json has the settings the test overrides' (($edited -match '"min_size_mb": 0, "settle_ms": 100') -and ($edited -match 'VMOD_TEST_SAVES'))
[System.IO.File]::WriteAllText((Join-Path $lockedData 'shop.json'), $edited, (New-Object System.Text.UTF8Encoding($false)))
$realBuild = @(Get-ChildItem (Join-Path $shipped 'builds') -Filter '*.json')[0].BaseName
$lockedTitle = Join-Path $locked "larp-image-$realBuild.dll"
Copy-Item $title $lockedTitle
# The editor's live preview (docs\LIVE-PREVIEW.md): the session checks the answer.
Set-Content -Path (Join-Path $lockedData 'preview.json') -Value '{ "format": 1, "seq": 41, "active": true, "id": "test-place", "position": [1, 2, 3], "go": 0, "props": [ { "key": "1", "model": "prop_test_01", "offset": [0, 0, 0], "heading": 0 } ] }' -Encoding ascii
# The editor's map scan (docs\MAP-SCAN.md): answered, and with no world nothing is scanned.
$scanCache = Join-Path $locked 'map'
$scanJson = '{ "format": 1, "seq": 7, "active": true, "cache": "' + ($scanCache -replace '\\', '\\') + '", "center": [1, 2], "radius": 300, "step": 2 }'
[System.IO.File]::WriteAllText((Join-Path $lockedData 'scan.json'), $scanJson, (New-Object System.Text.UTF8Encoding($false)))
& $hostExe (Join-Path $locked 'mods') $lockedTitle locked (Join-Path $locked 'phone')
Test-Step 'shipped data session' ($LASTEXITCODE -eq 0)
Test-Step 'preview-state.json is gone once the game is' (-not (Test-Path (Join-Path $lockedData 'preview-state.json')))
Test-Step 'scan-state.json is gone once the game is' (-not (Test-Path (Join-Path $lockedData 'scan-state.json')))
Test-Step 'no map tile was written without a world' (@(Get-ChildItem $scanCache -Filter 't_*.vmt' -ErrorAction SilentlyContinue).Count -eq 0)
Test-Step 'no ownership record was written' (-not (Test-Path (Join-Path $lockedData 'saves\*.json')))
# This title carries the name of the build whose Real Estate app the mod sells
# in, where a purchase takes the player's money: the saves must be copied aside
# before anything of that part starts, even if (as here) it then gets nowhere.
$lockedCopies = @(Get-ChildItem (Join-Path $lockedData 'backups') -Recurse -Filter 'slot0.sav' -ErrorAction SilentlyContinue)
Test-Step 'the saves were copied aside for the build the mod sells in' ($lockedCopies.Count -eq 1 -and (Get-FileHash $lockedCopies[0].FullName -Algorithm SHA256).Hash -eq $saveHash)
$lockedLog = @(Get-Content (Join-Path $lockedData 'VodkaShop.log') -ErrorAction SilentlyContinue)
$copiedAt = [array]::FindIndex([string[]]$lockedLog, [Predicate[string]]{ param($line) $line -match 'save backup: \d+ save folder\(s\) copied' })
$worldAt = [array]::FindIndex([string[]]$lockedLog, [Predicate[string]]{ param($line) $line -match '\] (world|estate): ' })
Test-Step 'and before the part that can change the game started' ($copiedAt -ge 0 -and $worldAt -gt $copiedAt)
Test-Step 'the save file is still unchanged' ((Get-FileHash $save -Algorithm SHA256).Hash -eq $saveHash)

# The probe, a developer's tool: alone in a mods folder, asked through its files.
Write-Host '== The probe'
$probeMods = Join-Path $stage 'probe\mods'
New-Item -ItemType Directory -Force (Join-Path $probeMods 'VodkaProbe') | Out-Null
Copy-Item (Join-Path $build 'VodkaProbe.dll') $probeMods
# No sound in a test, no demand on the disk's free room, and the stand-in for
# the game's window does not have to be the window in front.
Set-Content -Path (Join-Path $probeMods 'VodkaProbe\probe.json') -Value '{ "title": { "min_size_mb": 0 }, "rec": { "sound": false, "min_free_gb": 0, "need_foreground": false } }' -Encoding ascii
Set-Content -Path (Join-Path $probeMods 'VodkaProbe\session.txt') -Value @('# the steps of a recording', 'step one', 'step two', 'step three', 'step four') -Encoding ascii
# The part that shows windows (a small one in a corner, for a few seconds) is
# left out while the game runs: nothing of a test goes over somebody's game.
$gameRuns = [bool](Get-Process vodka -ErrorAction SilentlyContinue)
if ($Quiet -or $gameRuns) {
    Write-Host $(if ($gameRuns) { '  the game is running: the checks that show windows are left out' } else { '  -Quiet: the checks that show windows are left out' })
    & $hostExe $probeMods $title probe
} else {
    & $hostExe $probeMods $title probe screen
}
Test-Step 'probe session' ($LASTEXITCODE -eq 0)
# The same recording through the tool that reads one with the game closed.
$recording = @(Get-ChildItem (Join-Path $probeMods 'VodkaProbe\rec') -Directory -ErrorAction SilentlyContinue | Sort-Object Name)[-1]
$read = ''
if ($recording) { $read = (& (Join-Path $build 'vmod_snap.exe') $recording.FullName snaps 'flag 1,3 2,4 i64' | Out-String) }
Test-Step 'vmod_snap reads the recording' ($recording -and $LASTEXITCODE -eq 0 -and $read -match 'step three' -and $read -match '111000 \(0x[0-9A-F]+\) -> 222000')

# A new build of a mod without a new game (docs\kb\hot-reload.md). Each part
# has a mods folder of its own, and a limit on its time on top of the host's
# own: a mod that does not let go of the game hangs, and a hang must fail.
function New-ModsFolder([string]$name, [bool]$withProbe, [bool]$lab) {
    $folder = Join-Path $stage "$name\mods"
    New-Item -ItemType Directory -Force (Join-Path $folder 'VodkaShop\builds') | Out-Null
    Copy-Item (Join-Path $build 'VodkaShop.dll') $folder
    Copy-Item (Join-Path $root 'tests\data\shop.json'), (Join-Path $root 'tests\data\catalog.json') (Join-Path $folder 'VodkaShop')
    Copy-Item (Join-Path $root 'tests\data\builds\*.json') (Join-Path $folder 'VodkaShop\builds')
    if ($withProbe) {
        New-Item -ItemType Directory -Force (Join-Path $folder 'VodkaProbe') | Out-Null
        Copy-Item (Join-Path $build 'VodkaProbe.dll') $folder
        Set-Content -Path (Join-Path $folder 'VodkaProbe\probe.json') -Value '{ "title": { "min_size_mb": 0 }, "rec": { "sound": false, "min_free_gb": 0, "need_foreground": false } }' -Encoding ascii
        # What tools\install.ps1 -Probe -Lab leaves: the probe may swap mods.
        if ($lab) { Set-Content -Path (Join-Path $folder 'VodkaProbe\lab.on') -Value 'on, for a test' -Encoding ascii }
    }
    return $folder
}

# Starts a program whose output goes to a file; the handle is asked for at
# once, or PowerShell 5.1 forgets the exit code.
function Start-Limited([string]$file, [string[]]$arguments, [string]$log) {
    $process = Start-Process $file -ArgumentList $arguments -NoNewWindow -PassThru -RedirectStandardOutput $log -RedirectStandardError "$log.err"
    $null = $process.Handle
    return $process
}

# Its exit code, or -1 after stopping it because it took too long.
function Wait-Limited($process, [int]$seconds, [string]$log) {
    $code = -1
    if ($process.WaitForExit($seconds * 1000)) { $code = $process.ExitCode } else { $process.Kill(); Write-Host "  stopped after $seconds s: it hangs" }
    if (Test-Path $log) { Get-Content $log -Encoding UTF8 | ForEach-Object { Write-Host $_ } }
    return $code
}

Write-Host '== A mod that is stopped, unloaded and loaded again while the game runs'
$reloadMods = New-ModsFolder 'reload' $false $false
$reloadArgs = @("`"$reloadMods`"", "`"$title`"", 'reload', '20')
# The keyboard hook is the system's: it is left out while somebody plays.
if ($Quiet -or (Get-Process vodka -ErrorAction SilentlyContinue)) { $reloadArgs += 'nokeys' }
$code = Wait-Limited (Start-Limited $hostExe $reloadArgs (Join-Path $stage 'reload.log')) 300 (Join-Path $stage 'reload.log')
Test-Step 'twenty reloads, nothing left behind' ($code -eq 0)

Write-Host '== The same through the probe: unload, load, reload'
$hotMods = New-ModsFolder 'hot' $true $true
$code = Wait-Limited (Start-Limited $hostExe @("`"$hotMods`"", "`"$title`"", 'hot', "`"$(Join-Path $build 'VodkaShop.dll')`"") (Join-Path $stage 'hot.log')) 300 (Join-Path $stage 'hot.log')
Test-Step 'the probe swaps the mod' ($code -eq 0)

# tools\reload.ps1 against a "game" that runs meanwhile. It is never run
# without -Mods here: its own choice is the real game's folder.
function Invoke-Reload([string[]]$arguments) {
    $log = Join-Path $stage 'reload-script.log'
    $all = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $PSScriptRoot 'reload.ps1')`"", '-NoBuild', '-BuildDir', $BuildDir) + $arguments
    $process = Start-Limited 'powershell.exe' $all $log
    $code = -1
    if ($process.WaitForExit(180000)) { $code = $process.ExitCode } else { $process.Kill() }
    $text = ''
    foreach ($file in $log, "$log.err") { if (Test-Path $file) { $text += [string](Get-Content $file -Raw) } }
    Write-Host ($text.TrimEnd() -replace '(?m)^', '    ')
    return @{ code = $code; text = $text }
}

function Start-Game([string]$folder, [string]$expected, [string]$log) {
    $process = Start-Limited $hostExe @("`"$folder`"", "`"$title`"", 'serve', $expected) $log
    $deadline = (Get-Date).AddSeconds(60)
    while (-not (Test-Path (Join-Path $folder 'host.ready')) -and -not $process.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 100 }
    return $process
}

function Stop-Game($process, [string]$folder, [string]$log) {
    Set-Content -Path (Join-Path $folder 'host.stop') -Value 'stop' -Encoding ascii
    return (Wait-Limited $process 120 $log)
}

Write-Host '== tools\reload.ps1 against a running game'
$serveMods = New-ModsFolder 'serve' $true $true
# The data it is to bring along: the test's, and one file the mod's folder lacks.
$serveData = Join-Path $stage 'serve\data'
Copy-Item (Join-Path $root 'tests\data') $serveData -Recurse
New-Item -ItemType Directory -Force (Join-Path $serveData 'images') | Out-Null
Set-Content -Path (Join-Path $serveData 'images\new.txt') -Value 'a stand-in for a picture' -Encoding ascii
$game = Start-Game $serveMods 'swapped' (Join-Path $stage 'serve.log')
$first = Invoke-Reload @('-Mods', "`"$serveMods`"", '-Data', "`"$serveData`"")
Test-Step 'reload.ps1 swaps the mod in the running game' ($first.code -eq 0 -and $first.text -match 'unloaded VodkaShop\.dll' -and $first.text -match 'loaded VodkaShop\.dll at 0x')
Test-Step 'and brings the data file that changed, and only that' ($first.text -match 'data: 1 file\(s\) changed' -and (Test-Path (Join-Path $serveMods 'VodkaShop\images\new.txt')))
$second = Invoke-Reload @('-Mods', "`"$serveMods`"", '-Data', "`"$serveData`"")
Test-Step 'a second time, with no data to bring' ($second.code -eq 0 -and $second.text -match 'loaded VodkaShop\.dll at 0x' -and $second.text -match 'data: 0 file\(s\) changed')
$code = Stop-Game $game $serveMods (Join-Path $stage 'serve.log')
Test-Step 'the game ran on with the new build' ($code -eq 0)
$late = Invoke-Reload @('-Mods', "`"$serveMods`"", '-TimeoutSec', '3')
Test-Step 'with no game running, reload.ps1 says that the probe does not answer' ($late.code -ne 0 -and $late.text -match 'the probe does not answer')

Write-Host '== tools\reload.ps1 where it must refuse'
$bare = Join-Path $stage 'bare\mods'
New-Item -ItemType Directory -Force $bare | Out-Null
$none = Invoke-Reload @('-Mods', "`"$bare`"")
Test-Step 'with no probe, reload.ps1 says so' ($none.code -ne 0 -and $none.text -match 'the probe is not there')
$offMods = New-ModsFolder 'serve-off' $true $false
$game = Start-Game $offMods 'same' (Join-Path $stage 'serve-off.log')
$off = Invoke-Reload @('-Mods', "`"$offMods`"")
Test-Step 'with writing off, reload.ps1 says so and swaps nothing' ($off.code -ne 0 -and $off.text -match 'writing is off' -and $off.text -notmatch 'unloaded')
$code = Stop-Game $game $offMods (Join-Path $stage 'serve-off.log')
Test-Step 'and the game kept the mod it had' ($code -eq 0)
Test-Step 'the save file is unchanged after all of it' ((Get-FileHash $save -Algorithm SHA256).Hash -eq $saveHash)

Write-Host '== VodkaBrakes in a made-up game with one car'
if (Test-Path (Join-Path $build 'brakes_host.exe')) {
    $brakes = Join-Path $stage 'brakes'
    New-Item -ItemType Directory -Force (Join-Path $brakes 'mods\VodkaBrakes'), (Join-Path $brakes 'game') | Out-Null
    Copy-Item (Join-Path $build 'VodkaBrakes.dll') (Join-Path $brakes 'mods')
    Copy-Item (Join-Path $build 'HelloVodka.dll') (Join-Path $brakes 'mods\VodkaShop.dll')  # a stand-in
    Copy-Item (Join-Path $build 'larp-image-00000000b4a4e500.dll') (Join-Path $brakes 'game')
    & (Join-Path $build 'brakes_host.exe') (Join-Path $brakes 'mods') (Join-Path $brakes 'game')
    Test-Step 'the car stops sooner, and only when it should' ($LASTEXITCODE -eq 0)
} else {
    Write-Host '  left out: built without MSVC'
}

$shots = @(Get-ChildItem $stage -Recurse -Filter 'phone*.png')
Test-Step 'the phone''s screens were saved as pictures' ($shots.Count -ge 10)
Write-Host "  pictures of the phone: $stage"

if ($failed.Count -gt 0) {
    Write-Host ("FAILED: " + ($failed -join '; '))
    exit 1
}
Write-Host 'All tests passed.'

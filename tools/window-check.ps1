# Uses the programs of a release the way a person does, in their real windows.
#
#   tools\window-check.ps1                       the release in dist\
#   tools\window-check.ps1 -Release <folder>     another one that is unpacked
#   tools\window-check.ps1 -Keep                 leave the made-up computer and the pictures
#
# The windows open on a desktop of their own that nobody sees, so whoever uses the
# computer is not disturbed. The buttons are found by name and pressed through the
# interface Windows has for screen readers. The pictures are those the Studio makes
# of itself (F12): nothing here looks at the screen.
#
# The setup and the Studio work in a made-up computer (--root): nothing is installed
# on this one, and no game is needed or started.
param(
    [string]$Release = '',
    [switch]$Keep,
    [string]$Inside = ''     # for itself: the folder to work in, once it runs on the other desktop
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
if (-not $Release) {
    $version = (Select-String -Path (Join-Path $root 'editor\Cargo.toml') -Pattern '^version = "([0-9.]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    $Release = Join-Path $dist "MapMaster-$version-win64"
}
$Release = (Resolve-Path $Release).Path

# ---------------------------------------------------------------------------
# On the desktop of whoever started it: only starts itself again on the other one.
if (-not $Inside) {
    Add-Type -TypeDefinition @'
using System; using System.ComponentModel; using System.Runtime.InteropServices; using System.Text;
public static class OtherDesktop {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Startup { public int size; public string reserved, desktop, title; public int x, y, w, h, cx, cy, fill, flags; public short show, more; public IntPtr bytes, input, output, error; }
    [StructLayout(LayoutKind.Sequential)]
    struct Started { public IntPtr process, thread; public int pid, tid; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcess(string program, StringBuilder line, IntPtr p, IntPtr t, bool inherit, int flags, IntPtr environment, string folder, ref Startup startup, out Started started);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out int code);
    [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr process, uint code);
    public static int Run(string line, uint ms) {
        const string name = "mapmaster-check";
        IntPtr desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        try {
            var startup = new Startup(); startup.size = Marshal.SizeOf(startup); startup.desktop = name;
            Started started;
            if (!CreateProcess(null, new StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, null, ref startup, out started)) throw new Win32Exception(Marshal.GetLastWin32Error());
            if (WaitForSingleObject(started.process, ms) != 0) { TerminateProcess(started.process, 99); return 99; }
            int code; GetExitCodeProcess(started.process, out code); return code;
        } finally { CloseDesktop(desktop); }
    }
}
'@
    $work = Join-Path $dist 'window-check'
    if (Test-Path $work) { Remove-Item -Recurse -Force -Confirm:$false $work }
    New-Item -ItemType Directory -Force $work | Out-Null
    $shell = (Get-Process -Id $PID).Path
    $code = [OtherDesktop]::Run("`"$shell`" -NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Release `"$Release`" -Inside `"$work`"", 600000)
    if (Test-Path "$work\log.txt") { Get-Content "$work\log.txt" -Encoding utf8 | Out-Host }
    if ($code -ne 0) { throw "the windows did not do what they should ($code); see $work" }
    if (-not $Keep) { Remove-Item -Recurse -Force -Confirm:$false $work }
    return
}

# ---------------------------------------------------------------------------
# On the other desktop
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Windows {
    delegate bool Each(IntPtr window, IntPtr more);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr more);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int most);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
    public static string Text(IntPtr window) { var b = new StringBuilder(500); GetWindowText(window, b, 500); return b.ToString(); }
    public static IntPtr Of(int process, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, l) => { int p; GetWindowThreadProcessId(w, out p); if (p == process && IsWindowVisible(w) && Text(w).StartsWith(title)) found = w; return true; }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int most);
    // Windows' own "save as" or "open": its title is in the language of Windows.
    public static IntPtr FileDialog(int process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, l) => { int p; GetWindowThreadProcessId(w, out p); var b = new StringBuilder(80); GetClassName(w, b, 80); if (p == process && IsWindowVisible(w) && b.ToString() == "#32770") found = w; return true; }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr w, string text);
    public static void Fill(IntPtr field, string text) {
        SendMessage(field, 0x0C, IntPtr.Zero, text);
        IntPtr around = GetParent(field); int id = GetDlgCtrlID(field);
        SendMessage(around, 0x111, (IntPtr)((0x300 << 16) | id), field);   // "it was changed", as typing would say
    }
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr window);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr dialog, int id);
    public static void Accept(IntPtr dialog) { PostMessage(GetDlgItem(dialog, 1), 0xF5, IntPtr.Zero, IntPtr.Zero); }
    public static void Close(IntPtr window) { PostMessage(window, 0x10, IntPtr.Zero, IntPtr.Zero); }
    public static void Key(IntPtr window, int key, int scan) {
        PostMessage(window, 0x100, (IntPtr)key, (IntPtr)(1 | (scan << 16)));
        PostMessage(window, 0x101, (IntPtr)key, (IntPtr)unchecked((int)(0xC0000001u | ((uint)scan << 16))));
    }
}
'@
$Element = [System.Windows.Automation.AutomationElement]
$Below = [System.Windows.Automation.TreeScope]::Descendants
$log = Join-Path $Inside 'log.txt'
$utf8 = New-Object System.Text.UTF8Encoding($false)
function Say([string]$text) { [System.IO.File]::AppendAllText($log, "$text`r`n", $utf8) }

function Wait-For([string]$waitingFor, [scriptblock]$waitIs, [int]$waitSeconds = 20) {
    # The blocks see these names, so they are not names a block would use.
    $waitEnd = (Get-Date).AddSeconds($waitSeconds)
    do {
        $found = & $waitIs
        if ($found) { return $found }
        Start-Sleep -Milliseconds 150
    } while ((Get-Date) -lt $waitEnd)
    throw "waited $waitSeconds s for: $waitingFor"
}
function Start-Window([string]$program, [string[]]$with, [string]$title) {
    $line = ($with | ForEach-Object { "`"$_`"" }) -join ' '
    $p = if ($line) { Start-Process $program -ArgumentList $line -WorkingDirectory $Inside -PassThru } else { Start-Process $program -WorkingDirectory $Inside -PassThru }
    $null = $p.Handle
    $script:running = $p
    $script:window = Wait-For "the window `"$title`"" { $w = [Windows]::Of($p.Id, $title); if ($w -ne [IntPtr]::Zero) { $w } }
}
function Get-Title { [Windows]::Text($script:window) }
function Find-Named([string]$name, [string]$kind = '') { Find-All $name $kind | Select-Object -First 1 }
function Find-All([string]$name, [string]$kind = '') {
    $all = $Element::FromHandle($script:window).FindAll($Below, (New-Object System.Windows.Automation.PropertyCondition($Element::NameProperty, $name)))
    foreach ($e in $all) { if (-not $kind -or $e.Current.ControlType.ProgrammaticName -eq "ControlType.$kind") { $e } }
}
function Find-Like([string]$text, [string]$kind = '') {
    foreach ($e in $Element::FromHandle($script:window).FindAll($Below, [System.Windows.Automation.Condition]::TrueCondition)) { if ($e.Current.Name -like $text -and (-not $kind -or $e.Current.ControlType.ProgrammaticName -eq "ControlType.$kind")) { return $e } }
}
function Press([string]$name) {
    $e = Wait-For "the button `"$name`"" { $e = Find-Named $name 'Button'; if ($e -and $e.Current.IsEnabled) { $e } }
    Press-It $e
}
function Press-It($e) {
    $pattern = $null
    if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) { $pattern.Invoke() }
    elseif ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$pattern)) { $pattern.Toggle() }
    else { throw "`"$($e.Current.Name)`" cannot be pressed" }
    Start-Sleep -Milliseconds 250
}
# One of several with the same name, or a name of which only the beginning is known.
function Press-Like([string]$like) { $e = Wait-For "the button `"$like`"" { $e = Find-Like $like 'Button'; if ($e -and $e.Current.IsEnabled) { $e } }; Press $e.Current.Name }
function Choose([string]$list, [string]$thing) {
    $e = Wait-For "the list `"$list`"" { Find-Named $list 'ComboBox' }
    $were = @(Find-All $thing 'Button').Count
    # A list opens by the keyboard: focus and the space bar.
    $e.SetFocus()
    Wait-For "the focus on `"$list`"" { (Find-Named $list 'ComboBox').Current.HasKeyboardFocus } | Out-Null
    [Windows]::Key($script:window, 0x20, 0x39)
    # The list that opened comes last; the same name may be elsewhere in the window.
    $it = Wait-For "`"$thing`" in the list" { $all = @(Find-All $thing 'Button'); if ($all.Count -gt $were) { $all[-1] } }
    Press-It $it
}
# Windows' own window for a file: 1001 is the name in "save", 1148 in "open",
# 1152 in "choose a folder", and 1 the button.
function Answer-File([string]$path) {
    $dialog = Wait-For 'the window that asks for a file' { $w = [Windows]::FileDialog($script:running.Id); if ($w -ne [IntPtr]::Zero) { $w } }
    $field = Wait-For 'the field for the file name' {
        $Element::FromHandle($dialog).FindAll($Below, (New-Object System.Windows.Automation.PropertyCondition($Element::ClassNameProperty, 'Edit'))) | Where-Object { $_.Current.AutomationId -in '1001', '1148', '1152' } | Select-Object -First 1
    }
    Start-Sleep -Milliseconds 500
    [Windows]::Fill([IntPtr]$field.Current.NativeWindowHandle, $path)
    Start-Sleep -Milliseconds 300
    [Windows]::Accept($dialog)
    Wait-For 'the window for a file to close' { -not [Windows]::IsWindow($dialog) } | Out-Null
}
function Wait-Text([string]$like) { Wait-For "the text `"$like`"" { Find-Like $like } | Out-Null }
function Wait-Ended { Wait-For 'the end of the program' { $script:running.HasExited } | Out-Null; if ($script:running.ExitCode -ne 0) { throw "ended with $($script:running.ExitCode)" } }
function Show-Names { foreach ($e in $Element::FromHandle($script:window).FindAll($Below, [System.Windows.Automation.Condition]::TrueCondition)) { Say "    $($e.Current.ControlType.ProgrammaticName.Substring(12)): $($e.Current.Name)" } }
$pictures = Join-Path $Inside 'config\pictures'
function Save-Picture {
    $n = @(Get-ChildItem $pictures -ErrorAction SilentlyContinue).Count
    [Windows]::Key($script:window, 0x7B, 0x58)
    Wait-For 'a picture of the window' { @(Get-ChildItem $pictures -ErrorAction SilentlyContinue).Count -gt $n } | Out-Null
}

$env:VODKAEDIT_CONFIG_DIR = Join-Path $Inside 'config'
$env:VODKAEDIT_MAP_DIR = Join-Path $Inside 'map'
# Nothing that was read from a game on this computer before, so it goes as on a new one.
$env:VODKA_CACHE_DIR = Join-Path $Inside 'cache'
foreach ($name in 'VODKA_READER', 'VODKA_GAME_DIR', 'VODKA_PROP_MODELS', 'VODKA_ROOMS', 'VODKA_VEHICLES', 'VODKA_WORLD_SCENE') { Remove-Item "env:$name" -ErrorAction SilentlyContinue }
try {
    # ---- A made-up computer with a game of a size the release knows
    $pc = Join-Path $Inside 'pc'
    $game = Join-Path $pc 'Drive\Grand Theft Auto VI\game'
    $layer = Join-Path $pc 'Drive\layer'
    New-Item -ItemType Directory -Force $game, $layer, $env:VODKAEDIT_CONFIG_DIR, $env:VODKAEDIT_MAP_DIR | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $layer 'vodka.exe'), 'not a program')
    [System.IO.File]::WriteAllText((Join-Path $game 'levels.rpf'), 'made up')
    $file = [System.IO.File]::Create((Join-Path $game 'game_scarlett_master.exe'))
    $file.SetLength((Get-Content (Join-Path $Release 'release.json') -Raw | ConvertFrom-Json).game_builds[0].program_bytes)
    $file.Dispose()
    $setup = Join-Path $Release 'MapMasterSetup.exe'
    $studio = Join-Path $pc 'LocalAppData\Programs\MapMaster\VodkaEdit.exe'
    $mod = Join-Path $layer 'mods\VodkaShop'
    $places = Join-Path $mod 'premises'

    # ---- The setup
    Start-Window $setup @('--window', '--root', $pc) 'MapMaster'
    Press 'Install'
    Wait-For 'the Studio and the mod in their places' { (Test-Path $studio) -and (Test-Path (Join-Path $layer 'mods\VodkaShop.dll')) } | Out-Null
    Wait-For 'the button "Open MapMaster Studio"' { Find-Named 'Open MapMaster Studio' } | Out-Null
    Press 'Close'
    Wait-Ended
    Say 'setup: installed by its window'

    # ---- A place from a template, and what happens to it when the window is closed
    Start-Window $studio @() 'MapMaster Studio'
    Wait-Text 'Choose the mod folder'
    Press 'Browse...'
    Answer-File $mod
    Wait-For 'the folder in the field' { (Find-Named 'Folder of the mod' 'Edit').GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value -eq $mod } | Out-Null
    Press 'Open'
    Wait-Text 'No premises selected'
    Press 'New from template...'
    Press-Like 'Workshop yard*'
    Wait-For 'a title that says "unsaved"' { (Get-Title) -like '*(1 unsaved)*' } | Out-Null
    [Windows]::Close($script:window)
    Wait-Text 'Unsaved changes'
    Press 'Cancel'
    Start-Sleep -Milliseconds 500
    if ($script:running.HasExited) { throw 'the Studio closed although the answer was "Cancel"' }
    Say 'studio: a template, and closing with changes asks first'
    if (@(Get-ChildItem $places -Filter *.json -ErrorAction SilentlyContinue).Count) { throw 'something was written before it was saved' }
    # A thing from the library, taken back and put there again; then a room of one's own.
    $things = { [int]((Find-Like 'Contents (*').Current.Name -replace '\D') }
    $before = & $things
    Press 'Metal barrel'
    Wait-For 'one thing more' { (& $things) -eq $before + 1 } | Out-Null
    Press 'Undo'
    Wait-For 'the thing to be gone' { (& $things) -eq $before } | Out-Null
    Press 'Redo'
    Wait-For 'the thing to be back' { (& $things) -eq $before + 1 } | Out-Null
    Press 'Build a room...'
    Choose 'Walls' 'Tyre shelf'
    Choose 'Floor' 'Metal workbench'
    Press 'Put it here'
    Press-Like 'Build it: * objects'
    $all = Wait-For 'the room' { $n = & $things; if ($n -gt $before + 1) { $n } }
    Say "studio: a thing from the library, undo, redo, a room of $($all - $before - 1) pieces"
    Press 'Save all'
    $saved = Wait-For 'the file of the place' { Get-ChildItem $places -Filter *.json -ErrorAction SilentlyContinue | Select-Object -First 1 }
    Wait-For 'a title without "unsaved"' { (Get-Title) -notlike '*unsaved*' } | Out-Null
    $place = Get-Content $saved.FullName -Raw -Encoding utf8 | ConvertFrom-Json
    if ($place.props.Count -ne $all) { throw "the window shows $all things and the file has $($place.props.Count)" }
    Save-Picture
    Say "studio: saved $($saved.Name) with $($place.props.Count) props"

    # ---- A package of it, put into the mod's folder, switched off and taken out again
    $package = Join-Path $Inside 'made here.mmgta'
    Press-Like 'Export*'
    Press 'Write the file...'
    Answer-File $package
    Wait-For 'the package' { (Test-Path $package) -and (Get-Item $package).Length } | Out-Null
    Press 'Look at it in "Packages"'
    # The place itself is in this folder, so the mod would have it twice.
    Wait-Text 'ID conflict.*'
    if ((Find-Named 'Install' 'Button').Current.IsEnabled) { throw 'a place could be put in twice' }
    Press 'Cancel'
    Press 'Back to the editor'
    Say "studio: package written ($((Get-Item $package).Length) bytes), refused where the place itself is"
    # The next version, with one thing more.
    Press 'Road cone'
    Wait-For 'one thing more' { (& $things) -eq $all + 1 } | Out-Null
    Press 'Save all'
    Wait-For 'a title without "unsaved"' { (Get-Title) -notlike '*unsaved*' } | Out-Null
    $newer = Join-Path $Inside 'made later.mmgta'
    Press-Like 'Export*'
    Wait-Text '1.0.0 went out last'
    Press 'Write the file...'
    Answer-File $newer
    Wait-For 'the newer package' { (Test-Path $newer) -and (Get-Item $newer).Length } | Out-Null
    Say 'studio: the next version written'
    [Windows]::Close($script:window)
    Wait-Ended

    # ---- A player with the mod and nothing else gets the package
    $player = Join-Path $pc 'Player\mods\VodkaShop'
    New-Item -ItemType Directory -Force (Split-Path -Parent $player) | Out-Null
    Copy-Item -Recurse $mod $player
    Get-ChildItem (Join-Path $player 'premises') -File | Remove-Item -Confirm:$false
    Start-Window $studio @($player) 'MapMaster Studio'
    Press 'Packages'
    Press 'Install...'
    Answer-File $package
    Wait-Text 'Checked: nothing in it is damaged*'
    Save-Picture
    Press 'Install'
    $installed = Wait-For 'the package in the mod' { Get-ChildItem $player -Recurse -Filter *.mmgta | Select-Object -First 1 }
    # What the mod would read: the packages that are switched on, by their content.
    $read = { @(Get-ChildItem $installed.DirectoryName -File -Filter *.mmgta | ForEach-Object { (Get-FileHash $_.FullName).Hash }) -join ' ' }
    $first, $second = (Get-FileHash $package).Hash, (Get-FileHash $newer).Hash
    if ($first -eq $second) { throw 'the newer package is the same file' }
    if ((& $read) -ne $first) { throw 'the package in the mod is not the one that was written' }
    Press 'Switch off'
    Wait-For 'the package to be switched off' { (& $read) -eq '' } | Out-Null
    Press 'Switch on'
    Wait-For 'the package to be switched on' { (& $read) -eq $first } | Out-Null
    Say 'studio: a player put the package in and switched it off and on'
    Press 'Install...'
    Answer-File $newer
    Wait-Text 'It is newer than the installed version 1.0.0*'
    Press 'Update'
    Wait-For 'the newer package in the mod, alone' { (& $read) -eq $second } | Out-Null
    Press 'Roll back to 1.0.0'
    Wait-For 'the older package in the mod, alone' { (& $read) -eq $first } | Out-Null
    Say 'studio: the player updated it and went back to the version before'
    Press 'Remove'
    Press 'Yes, take it out'
    Wait-For 'the package to be gone' { (& $read) -eq '' } | Out-Null
    Press 'Put back'
    Wait-For 'the package to be back' { (& $read) -eq $first } | Out-Null
    Say 'studio: the player took it out and put it back'
    [Windows]::Close($script:window)
    Wait-Ended

    # ---- It is there the next time, can be changed and the change be thrown away
    Start-Window $studio @() 'MapMaster Studio'
    Wait-For 'the folder of the last time' { (Get-Title) -like "*$mod*" } | Out-Null
    Press $place.name
    Press 'Duplicate'
    Wait-For 'a title that says "unsaved"' { (Get-Title) -like '*unsaved*' } | Out-Null
    [Windows]::Close($script:window)
    Press 'Discard changes'
    Wait-Ended
    if (@(Get-ChildItem $places -Filter *.json).Count -ne 1) { throw 'changes that were thrown away were written' }
    Say 'studio: remembers the folder, opens the place again, throws changes away when told to'

    # ---- A vehicle for sale, saved and opened again
    Start-Window $studio @() 'MapMaster Studio'
    Press-Like 'Vehicles (*'
    Press 'New'
    Wait-For 'a title that says "unsaved"' { (Get-Title) -like '*unsaved*' } | Out-Null
    Press 'Save all'
    $vehicle = Wait-For 'the file of the vehicle' { Get-ChildItem (Join-Path $mod 'vehicles') -Filter *.json -ErrorAction SilentlyContinue | Select-Object -First 1 }
    Wait-For 'a title without "unsaved"' { (Get-Title) -notlike '*unsaved*' } | Out-Null
    Save-Picture
    [Windows]::Close($script:window)
    Wait-Ended
    Start-Window $studio @() 'MapMaster Studio'
    Press 'Vehicles (1)'
    Press (Get-Content $vehicle.FullName -Raw -Encoding utf8 | ConvertFrom-Json).name
    [Windows]::Close($script:window)
    Wait-Ended
    Say "studio: a vehicle saved as $($vehicle.Name) and opened again"

    # ---- The setup takes away what it brought, and not what was made
    Start-Window $setup @('--window', '--root', $pc) 'MapMaster'
    Press 'Remove MapMaster...'
    Press 'Remove'
    Wait-For 'the Studio to be gone' { -not (Test-Path $studio) } | Out-Null
    Wait-For 'the last page' { -not (Find-Named 'Back') -and -not (Find-Like 'Working*') } | Out-Null
    Press 'Close'
    Wait-Ended
    if (Test-Path (Join-Path $layer 'mods\VodkaShop.dll')) { throw 'the Runtime is still there' }
    if (-not (Test-Path $saved.FullName) -or -not (Test-Path $vehicle.FullName)) { throw 'the setup removed what the user had made' }
    Say 'setup: removed by its window; what was made stayed'
    Say 'The windows did what they should.'
    exit 0
} catch {
    Say "FAILED: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    if ($script:running -and -not $script:running.HasExited) {
        try { Say "  title: $(Get-Title)"; Show-Names } catch { Say "  $($_.Exception.Message)" }
        try { if ($script:running.ProcessName -eq 'VodkaEdit') { Save-Picture } } catch { }
    }
    exit 1
} finally {
    # Only what was started here.
    if ($script:running -and -not $script:running.HasExited) { $script:running.Kill() }
}

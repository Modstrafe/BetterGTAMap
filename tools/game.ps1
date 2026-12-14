# Drives the game for a test with nobody at the keyboard: starts it the way
# the player does (the launcher's own Play button), looks at the screen,
# presses keys, closes it again.
#
#   tools\game.ps1 state                      what runs, where the game's window is
#   tools\game.ps1 start                      copy the saves aside, press Play, wait for the window
#   tools\game.ps1 front                      bring the game's window to the front
#   tools\game.ps1 world                      wait until the world is drawn (after the player was picked)
#   tools\game.ps1 shot FILE [X Y W H]        the game's window as a picture (a part of it at full size);
#                                             the window does not have to be in front
#   tools\game.ps1 shot FILE -Screen          the whole main screen instead (whatever is on it)
#   tools\game.ps1 key NAME [NAME ...]        press keys one after another (-HoldMs, -DelayMs)
#   tools\game.ps1 stop                       close the game's window, as the player does
#
# Nothing of VODKA or of the game is changed. The launcher is only told to
# play: its update buttons are never touched. `stop` closes only a game that
# `start` started. `key` and `front` take the PC over: keys go to whatever
# window is in front, so the game's window is brought there first. `state`,
# `world`, `shot` and `stop` leave the keyboard and the other windows alone.
param(
    [Parameter(Position = 0)][ValidateSet('state', 'start', 'stop', 'shot', 'key', 'front', 'world')][string]$Action = 'state',
    [Parameter(Position = 1, ValueFromRemainingArguments = $true)][string[]]$Rest,
    [int]$HoldMs = 120,   # shorter presses were missed by the game now and then
    [int]$DelayMs = 450,
    [int]$Width = 1280,
    [int]$TimeoutSec = 120,
    [switch]$Screen       # shot: the whole main screen, not the game's window
)
$ErrorActionPreference = 'Stop'
$install = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent   # the folder with vodka.exe
$runFile = Join-Path $env:TEMP 'vmod-game-run.json'

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class VmodGame {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr param);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder text, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref POINT point);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint type);
    [DllImport("user32.dll")] static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit, Size = 40)]
    struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; }

    public class Window {
        public IntPtr Handle; public string Class; public bool Framed;
        public RECT Outer; public int ClientX, ClientY, ClientW, ClientH;
    }

    /// The largest visible window of the process that is not one of the mods'.
    public static Window GameWindow(uint pid) {
        Window best = null;
        long bestArea = 0;
        EnumWindows((hwnd, param) => {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid || !IsWindowVisible(hwnd)) return true;
            var cls = new StringBuilder(128);
            GetClassNameW(hwnd, cls, 128);
            if (cls.ToString().StartsWith("Vmod")) return true;
            RECT client;
            if (!GetClientRect(hwnd, out client)) return true;
            long area = (long)client.Right * client.Bottom;
            if (area <= bestArea) return true;
            bestArea = area;
            var origin = new POINT();
            ClientToScreen(hwnd, ref origin);
            RECT outer;
            GetWindowRect(hwnd, out outer);
            long style = GetWindowLongPtr(hwnd, -16).ToInt64();
            best = new Window { Handle = hwnd, Class = cls.ToString(), Framed = (style & 0x00C40000L) != 0, Outer = outer,
                                ClientX = origin.X, ClientY = origin.Y, ClientW = client.Right, ClientH = client.Bottom };
            return true;
        }, IntPtr.Zero);
        return best;
    }

    /// Visible windows of the process whose class starts with "Vmod": the mods' own.
    public static List<string> ModWindows(uint pid) {
        var found = new List<string>();
        EnumWindows((hwnd, param) => {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid || !IsWindowVisible(hwnd)) return true;
            var cls = new StringBuilder(128);
            GetClassNameW(hwnd, cls, 128);
            if (!cls.ToString().StartsWith("Vmod")) return true;
            RECT outer;
            GetWindowRect(hwnd, out outer);
            found.Add(String.Format("{0} at {1},{2} {3}x{4}", cls, outer.Left, outer.Top, outer.Right - outer.Left, outer.Bottom - outer.Top));
            return true;
        }, IntPtr.Zero);
        return found;
    }

    static void Send(ushort vk, bool down, bool extended) {
        var input = new INPUT[1];
        input[0].type = 1;
        input[0].ki.wVk = vk;
        input[0].ki.wScan = (ushort)MapVirtualKeyW(vk, 0);
        input[0].ki.dwFlags = (down ? 0u : 2u) | (extended ? 1u : 0u);
        SendInput(1, input, Marshal.SizeOf(typeof(INPUT)));
    }

    public static void Key(ushort vk, int holdMs) {
        // The arrows and their neighbours are "extended" keys; without the
        // flag Windows takes them for the number pad's.
        bool extended = (vk >= 0x21 && vk <= 0x28) || vk == 0x2D || vk == 0x2E;
        Send(vk, true, extended);
        Thread.Sleep(holdMs);
        Send(vk, false, extended);
    }

    /// Windows lets a process bring a window to the front only if it had the
    /// last input; a tap of Alt is that input.
    public static bool Front(IntPtr hwnd) {
        if (GetForegroundWindow() == hwnd) return true;
        for (int attempt = 0; attempt < 3; ++attempt) {
            Key(0x12, 30);
            uint unused;
            uint theirs = GetWindowThreadProcessId(GetForegroundWindow(), out unused);
            uint ours = GetCurrentThreadId();
            AttachThreadInput(ours, theirs, true);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            AttachThreadInput(ours, theirs, false);
            Thread.Sleep(250);
            if (GetForegroundWindow() == hwnd) return true;
        }
        return false;
    }
}
'@

function Get-Game { Get-Process vodka -ErrorAction SilentlyContinue | Select-Object -First 1 }

function Get-GameWindow {
    $game = Get-Game
    if (-not $game) { return $null }
    [VmodGame]::GameWindow([uint32]$game.Id)
}

$keys = @{
    up = 0x26; down = 0x28; left = 0x25; right = 0x27; enter = 0x0D; space = 0x20; esc = 0x1B; backspace = 0x08
    tab = 0x09; ctrl = 0x11; shift = 0x10; delete = 0x2E; insert = 0x2D; home = 0x24; end = 0x23; pgup = 0x21; pgdn = 0x22
}
function Get-KeyCode([string]$name) {
    $n = $name.ToLowerInvariant()
    if ($keys.ContainsKey($n)) { return $keys[$n] }
    if ($n -match '^f([1-9]|1[0-2])$') { return 0x6F + [int]$Matches[1] }
    if ($n -match '^num([0-9])$') { return 0x60 + [int]$Matches[1] }
    if ($n -match '^[a-z0-9]$') { return [int][char]$n.ToUpperInvariant() }
    throw "Unknown key: $name"
}

switch ($Action) {
    'state' {
        $game = Get-Game
        $launcher = Get-Process vodka-launcher -ErrorAction SilentlyContinue | Select-Object -First 1
        "launcher: " + $(if ($launcher) { "running (pid $($launcher.Id))" } else { 'not running' })
        if (-not $game) { 'game: not running'; break }
        "game: running (pid $($game.Id), since $($game.StartTime.ToString('HH:mm:ss')), $([int]($game.WorkingSet64 / 1MB)) MB)"
        $w = Get-GameWindow
        if (-not $w) { 'window: none yet'; break }
        "window: class $($w.Class), inside $($w.ClientW)x$($w.ClientH) at $($w.ClientX),$($w.ClientY), " +
            $(if ($w.Framed) { 'FRAMED' } else { 'no frame' }) + ', ' +
            $(if ([VmodGame]::GetForegroundWindow() -eq $w.Handle) { 'in front' } else { 'not in front' })
        $mods = [VmodGame]::ModWindows([uint32]$game.Id)
        "windows of mods on screen: " + $(if ($mods.Count) { $mods -join '; ' } else { 'none' })
    }

    'start' {
        if (Get-Game) { throw 'The game is already running.' }
        # The saves, copied aside first: a running game writes them.
        $config = Get-Content (Join-Path $env:APPDATA 'app.skuza.vodka\launcher-config.json') -Raw | ConvertFrom-Json
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        foreach ($saves in @(Get-ChildItem $config.paths.dataDir -Directory | ForEach-Object { Join-Path $_.FullName 'saves' } | Where-Object { Test-Path $_ })) {
            $copy = Join-Path (Split-Path $saves -Parent) "saves-backup-auto-$stamp"
            Copy-Item $saves $copy -Recurse
            "saves copied to $copy"
        }

        $launcher = Get-Process vodka-launcher -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $launcher) {
            Start-Process (Join-Path $install 'vodka-launcher.exe') -WorkingDirectory $install
            foreach ($i in 1..30) {
                Start-Sleep -Seconds 1
                $launcher = Get-Process vodka-launcher -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
                if ($launcher) { break }
            }
            if (-not $launcher) { throw 'The launcher did not show a window.' }
            Start-Sleep -Seconds 4
        }
        # Its Play button, by the name the launcher's own page gives it. No
        # other button is looked for or pressed.
        Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($launcher.MainWindowHandle)
        $byId = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'topbar-launch')
        $play = $null
        foreach ($i in 1..10) {
            $play = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $byId)
            if ($play) { break }
            Start-Sleep -Seconds 1   # the page describes itself only once somebody has asked
        }
        if (-not $play) { throw 'The launcher''s Play button was not found.' }
        if ($play.Current.Name -ne 'Play' -or -not $play.Current.IsEnabled) { throw "The launcher's button says '$($play.Current.Name)' (enabled: $($play.Current.IsEnabled)); not pressed." }
        $play.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        'Play pressed'

        $game = $null
        foreach ($i in 1..40) {
            Start-Sleep -Milliseconds 500
            $game = Get-Game
            if ($game) { break }
        }
        if (-not $game) { throw 'The game did not start within 20 s.' }
        @{ pid = $game.Id; started = $game.StartTime.ToString('o') } | ConvertTo-Json | Set-Content $runFile -Encoding ascii
        "game started (pid $($game.Id))"
        $deadline = (Get-Date).AddSeconds($TimeoutSec)
        $w = $null
        while ((Get-Date) -lt $deadline -and (Get-Game)) {
            $w = Get-GameWindow
            if ($w -and -not $w.Framed) { break }
            Start-Sleep -Milliseconds 500
        }
        if (-not (Get-Game)) { throw 'The game ended while starting.' }
        if (-not $w) { throw "No window of the game within $TimeoutSec s." }
        # The first process seen can be a short-lived starter (13 Dec 2026: the
        # one recorded was gone, the game ran under another id and `stop`
        # refused it). The one that owns the window is the game.
        $game = Get-Game
        @{ pid = $game.Id; started = $game.StartTime.ToString('o') } | ConvertTo-Json | Set-Content $runFile -Encoding ascii
        "window: inside $($w.ClientW)x$($w.ClientH), " + $(if ($w.Framed) { 'STILL FRAMED' } else { 'no frame' })
    }

    'stop' {
        $game = Get-Game
        if (-not $game) { 'game: not running'; break }
        $run = if (Test-Path $runFile) { Get-Content $runFile -Raw | ConvertFrom-Json } else { $null }
        if (-not $run -or $run.pid -ne $game.Id -or $run.started -ne $game.StartTime.ToString('o')) {
            throw 'This game was not started by tools\game.ps1; it is left alone.'
        }
        $w = Get-GameWindow
        if (-not $w) { throw 'The game has no window to close.' }
        # What the window's own close button sends (WM_SYSCOMMAND, SC_CLOSE):
        # the layer then suspends the title and ends. A bare WM_CLOSE only
        # destroys the window; the layer then exits in a hurry and its frame
        # generation library crashed on the way out (2026-12-12).
        [void][VmodGame]::PostMessageW($w.Handle, 0x0112, [IntPtr]0xF060, [IntPtr]::Zero)
        foreach ($i in 1..60) {
            Start-Sleep -Milliseconds 500
            if (-not (Get-Game)) { break }
        }
        if (Get-Game) { throw 'The game is still running 30 s after its window was closed.' }
        Remove-Item $runFile -ErrorAction SilentlyContinue
        'game closed'
    }

    'shot' {
        if (-not $Rest -or -not $Rest[0]) { throw 'shot FILE [X Y W H]' }
        [void][VmodGame]::SetProcessDPIAware()
        $w = Get-GameWindow
        if ($Screen) {
            # Whatever is on the main screen: the launcher, or somebody's work.
            $w = $null
            $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
            $full = New-Object System.Drawing.Bitmap($b.Width, $b.Height)
            $g = [System.Drawing.Graphics]::FromImage($full)
            $g.CopyFromScreen($b.X, $b.Y, 0, 0, $full.Size)
            $g.Dispose()
        } else {
            if (-not $w) { throw 'The game has no window. (shot FILE -Screen takes the whole main screen instead.)' }
            # The window draws itself into the picture: it need not be in
            # front, and no other window can get into the picture.
            $full = New-Object System.Drawing.Bitmap($w.ClientW, $w.ClientH)
            $g = [System.Drawing.Graphics]::FromImage($full)
            $dc = $g.GetHdc()
            $printed = [VmodGame]::PrintWindow($w.Handle, $dc, 3)   # the client area, with what the GPU drew
            $g.ReleaseHdc($dc)
            $g.Dispose()
            if (-not $printed) { $full.Dispose(); throw 'The game''s window did not draw itself into the picture (PrintWindow failed).' }
        }
        $scale = [math]::Min(1.0, $Width / $full.Width)
        if ($Rest.Count -ge 5) {
            $part = New-Object System.Drawing.Rectangle([int]$Rest[1], [int]$Rest[2], [int]$Rest[3], [int]$Rest[4])
            $part.Intersect((New-Object System.Drawing.Rectangle(0, 0, $full.Width, $full.Height)))
            if ($part.Width -le 0 -or $part.Height -le 0) { $full.Dispose(); throw 'shot: X Y W H is outside the picture.' }
            $cut = $full.Clone($part, $full.PixelFormat)
            $full.Dispose()
            $full = $cut
            $scale = 1.0
        }
        $cw = $full.Width; $ch = $full.Height
        $out = $full
        if ($scale -lt 1.0) {
            $out = New-Object System.Drawing.Bitmap([int]($cw * $scale), [int]($ch * $scale))
            $g = [System.Drawing.Graphics]::FromImage($out)
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.DrawImage($full, 0, 0, $out.Width, $out.Height)
            $g.Dispose()
        }
        $file = [System.IO.Path]::GetFullPath($Rest[0])
        New-Item -ItemType Directory -Force (Split-Path $file -Parent) | Out-Null
        $format = if ($file -match '\.jpe?g$') { [System.Drawing.Imaging.ImageFormat]::Jpeg } else { [System.Drawing.Imaging.ImageFormat]::Png }
        $out.Save($file, $format)
        "$file ($($out.Width)x$($out.Height))" + $(if ($Screen) { ' - the whole main screen' } else { '' })
        if ($out -ne $full) { $out.Dispose() }
        $full.Dispose()
    }

    'world' {
        # The layer's log says every few seconds how much was drawn: the
        # loading pictures take a handful of draws a frame, the world thousands.
        $game = Get-Game
        if (-not $game) { throw 'The game is not running.' }
        $log = Join-Path $env:APPDATA 'app.skuza.vodka\logs\launcher.log'
        $since = $game.StartTime.ToUniversalTime()
        $deadline = (Get-Date).AddSeconds($TimeoutSec)
        $draws = 0
        while ((Get-Date) -lt $deadline -and (Get-Game)) {
            foreach ($line in @(Get-Content $log -Tail 200)) {
                if ($line -match '(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)\.\d+Z .*?(\d+) draws/frame') {
                    $at = [datetime]::ParseExact($Matches[1], 's', [cultureinfo]::InvariantCulture,
                        [System.Globalization.DateTimeStyles]'AssumeUniversal, AdjustToUniversal')
                    if ($at -ge $since) { $draws = [int]$Matches[2] }
                }
            }
            if ($draws -ge 1000) { break }
            Start-Sleep -Seconds 2
        }
        if (-not (Get-Game)) { throw 'The game ended while loading.' }
        if ($draws -lt 1000) { throw "The world is not drawn after $TimeoutSec s (last: $draws draws a frame)." }
        "the world is drawn ($draws draws a frame)"
    }

    'front' {
        $w = Get-GameWindow
        if (-not $w) { throw 'The game has no window.' }
        if (-not [VmodGame]::Front($w.Handle)) { throw 'The game''s window could not be brought to the front.' }
        'the game''s window is in front'
    }

    'key' {
        if (-not $Rest) { throw 'key NAME [NAME ...]' }
        $w = Get-GameWindow
        if (-not $w) { throw 'The game has no window.' }
        if (-not [VmodGame]::Front($w.Handle)) { throw 'The game''s window could not be brought to the front.' }
        foreach ($name in $Rest) {
            if ($name -match '^wait(\d+)$') { Start-Sleep -Milliseconds ([int]$Matches[1]); continue }
            # Somebody at the PC may have switched windows since the last key:
            # a key must never land in their window.
            if ([VmodGame]::GetForegroundWindow() -ne $w.Handle -and -not [VmodGame]::Front($w.Handle)) {
                throw "The game's window is no longer in front and could not be brought back: '$name' and the keys after it were not pressed."
            }
            [VmodGame]::Key([uint16](Get-KeyCode $name), $HoldMs)
            Start-Sleep -Milliseconds $DelayMs
        }
        "pressed: $($Rest -join ' ')"
    }
}

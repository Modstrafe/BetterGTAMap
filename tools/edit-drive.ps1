# Starts VodkaEdit and works in its window like a person: the real mouse and keys, pictures in between.
# For checks of the editor without a person at the PC (the PC cannot be used meanwhile: the mouse moves).
#
#   tools\edit-drive.ps1 -OutDir C:\some\folder -Steps "wait 3", "click 482 57", "shot top"
#
# Steps (one string each):
#   wait <s> | shot <name> | click <x> <y> [right|middle] | move <x> <y>
#   drag <x1> <y1> <x2> <y2> [left|right|middle] | scroll <x> <y> <notches>
#   hold <virtual key code, decimal> <s> | key <SendKeys text> | type <text>
#   snap <name>   copies preview.json and preview-state.json of the mod folder beside the pictures
#   gshot <name>  a picture of the game's window (tools\game.ps1 shot) and a copy of live.json
# Coordinates are inside the window's client area (1300 x 740 when it opens). Nothing is clicked unless
# the editor is in front and the point belongs to it. The pictures show the measured map: keep -OutDir
# outside the repository.
param(
    [Parameter(Mandatory = $true)][string[]]$Steps,
    [Parameter(Mandatory = $true)][string]$OutDir,
    [string]$Folder,   # the mod folder; default: mods\VodkaShop beside vodka.exe
    [string]$Exe,      # default: editor\target\release\VodkaEdit.exe
    [switch]$Keep,     # leave the editor open at the end
    [int]$StartWait = 8
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Folder) { $Folder = Join-Path (Split-Path $repo -Parent) 'mods\VodkaShop' }
if (-not $Exe) { $Exe = Join-Path $repo 'editor\target\release\VodkaEdit.exe' }
if (-not (Test-Path $Exe)) { throw "VodkaEdit is not built: $Exe (cargo build --release in editor\)" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class EdDrive {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, int data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
'@
$exe = $Exe
$p = Start-Process -FilePath $exe -ArgumentList "`"$Folder`"" -PassThru
function Front {
  $h = $p.MainWindowHandle
  if ([EdDrive]::GetForegroundWindow() -eq $h) { return $true }
  [EdDrive]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [EdDrive]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
  [void][EdDrive]::ShowWindow($h, 5); [void][EdDrive]::SetForegroundWindow($h)
  Start-Sleep -Milliseconds 400
  return ([EdDrive]::GetForegroundWindow() -eq $h)
}
function At([int]$x, [int]$y) {
  $pt = New-Object EdDrive+POINT; $pt.X = $x; $pt.Y = $y
  [void][EdDrive]::ClientToScreen($p.MainWindowHandle, [ref]$pt)
  if (-not (Front)) { throw "the editor is not in front; nothing was clicked" }
  $under = [EdDrive]::GetAncestor([EdDrive]::WindowFromPoint($pt), 2)
  if ($under -ne $p.MainWindowHandle) { throw "the point $x,$y is not on the editor's window; nothing was clicked" }
  [void][EdDrive]::SetCursorPos($pt.X, $pt.Y); Start-Sleep -Milliseconds 120
}
function Shot([string]$name) {
  $r = New-Object EdDrive+RECT; [void][EdDrive]::GetClientRect($p.MainWindowHandle, [ref]$r)
  [int]$w = $r.R - $r.L; [int]$h = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap -ArgumentList $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [void][EdDrive]::PrintWindow($p.MainWindowHandle, $dc, 3)
  $g.ReleaseHdc($dc); $g.Dispose()
  $file = Join-Path $OutDir "$name.png"; $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  "shot $file (${w}x${h})"
}
$buttons = @{ left = @(2, 4); right = @(8, 16); middle = @(32, 64) }
try {
  $deadline = (Get-Date).AddSeconds(20)
  while ((Get-Date) -lt $deadline) { $p.Refresh(); if ($p.HasExited) { throw "VodkaEdit ended with code $($p.ExitCode)" }; if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 300 }
  if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'no window within 20 s' }
  Start-Sleep -Seconds $StartWait
  foreach ($s in $Steps) {
    $a = $s.Trim() -split '\s+'
    switch ($a[0]) {
      'wait'   { Start-Sleep -Milliseconds ([int]([double]$a[1] * 1000)) }
      'shot'   { Shot $a[1] }
      'gshot'  { & (Join-Path $PSScriptRoot 'game.ps1') shot (Join-Path $OutDir "$($a[1]).png") | Out-Null; Copy-Item (Join-Path $Folder 'live.json') (Join-Path $OutDir "$($a[1])-live.json") -Force; "game shot $($a[1])" }
      'snap'   { foreach ($f in 'preview.json', 'preview-state.json') { $src = Join-Path $Folder $f; if (Test-Path $src) { Copy-Item $src (Join-Path $OutDir "$($a[1])-$f") -Force } else { "snap $($a[1]): no $f" } } }
      'move'   { At ([int]$a[1]) ([int]$a[2]) }
      'click'  { At ([int]$a[1]) ([int]$a[2]); $b = $buttons[$(if ($a.Count -gt 3) { $a[3] } else { 'left' })]
                 [EdDrive]::mouse_event($b[0], 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 70; [EdDrive]::mouse_event($b[1], 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 250 }
      'drag'   { $b = $buttons[$(if ($a.Count -gt 5) { $a[5] } else { 'left' })]
                 At ([int]$a[1]) ([int]$a[2]); [EdDrive]::mouse_event($b[0], 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80
                 foreach ($i in 1..12) { $x = [int]$a[1] + (([int]$a[3] - [int]$a[1]) * $i / 12); $y = [int]$a[2] + (([int]$a[4] - [int]$a[2]) * $i / 12)
                   $pt = New-Object EdDrive+POINT; $pt.X = [int]$x; $pt.Y = [int]$y; [void][EdDrive]::ClientToScreen($p.MainWindowHandle, [ref]$pt); [void][EdDrive]::SetCursorPos($pt.X, $pt.Y); Start-Sleep -Milliseconds 30 }
                 [EdDrive]::mouse_event($b[1], 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 250 }
      'scroll' { At ([int]$a[1]) ([int]$a[2]); $n = [int]$a[3]; $one = [Math]::Sign($n) * 120
                 foreach ($i in 1..[Math]::Abs($n)) { [EdDrive]::mouse_event(0x0800, 0, 0, $one, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 250 }
      'key'    { if (-not (Front)) { throw 'the editor is not in front; no key was sent' }; [System.Windows.Forms.SendKeys]::SendWait($a[1]); Start-Sleep -Milliseconds 200 }
      'hold'   { if (-not (Front)) { throw 'the editor is not in front; no key was sent' }; $vk = [byte][int]$a[1]
                 $sc = [byte][EdDrive]::MapVirtualKey($vk, 0)
                 [EdDrive]::keybd_event($vk, $sc, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds ([int]([double]$a[2] * 1000)); [EdDrive]::keybd_event($vk, $sc, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 150 }
      'type'   { if (-not (Front)) { throw 'the editor is not in front; no key was sent' }; [System.Windows.Forms.SendKeys]::SendWait(($a[1..($a.Count - 1)] -join ' ')); Start-Sleep -Milliseconds 200 }
      default  { throw "unknown step: $s" }
    }
    $p.Refresh(); if ($p.HasExited) { throw "VodkaEdit ended with code $($p.ExitCode) after step: $s" }
  }
  "steps done; memory $([int]($p.WorkingSet64 / 1MB)) MB, cpu $([Math]::Round($p.TotalProcessorTime.TotalSeconds, 1)) s"
} finally { if (-not $Keep -and -not $p.HasExited) { [void]$p.CloseMainWindow(); if (-not $p.WaitForExit(4000)) { $p.Kill() } } }

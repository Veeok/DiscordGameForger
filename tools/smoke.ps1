# Release smoke test (gate G6): launches the app, selects the first game, starts and
# stops a spoof via real mouse input, and checks that closing (or force-killing with
# $env:DGF_SMOKE_KILL=1) the app kills its stubs. Usage:
#   pwsh tools/smoke.ps1 -Exe target\release\DiscordGameForger.exe -Out $env:TEMP\dgf-smoke
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static IntPtr Find(uint pid, string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var t = new System.Text.StringBuilder(256); GetWindowText(h, t, 256);
      if (p == pid && t.ToString() == title) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
}
"@
New-Item -ItemType Directory -Force $Out | Out-Null
function Shot($hwnd, $name) {
  $r = New-Object W+RECT; [W]::GetWindowRect($hwnd, [ref]$r) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
  $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $Out $name)); $g.Dispose(); $bmp.Dispose()
}
function Click($hwnd, [double]$x, [double]$y) {
  $s = [W]::GetDpiForWindow($hwnd) / 96.0
  $p = New-Object W+POINT; $p.X = [int]($x * $s); $p.Y = [int]($y * $s)
  [W]::ClientToScreen($hwnd, [ref]$p) | Out-Null
  [W]::SetForegroundWindow($hwnd) | Out-Null; [W]::SetCursorPos($p.X, $p.Y) | Out-Null
  Start-Sleep -Milliseconds 100; [W]::SetCursorPos($p.X + 1, $p.Y) | Out-Null
  Start-Sleep -Milliseconds 100; [W]::SetCursorPos($p.X, $p.Y) | Out-Null
  Start-Sleep -Milliseconds 150; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 600
}

$proc = Start-Process -FilePath $Exe -PassThru
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $hwnd -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $hwnd = [W]::Find([uint32]$proc.Id, 'Discord Game Forger') }
if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
"dpi scale: $([W]::GetDpiForWindow($hwnd) / 96.0)"
# Topmost (HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE) so screenshots and clicks hit this window.
[W]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, 0, 0, 3) | Out-Null
Start-Sleep -Milliseconds 400; Shot $hwnd '1-loading.png'
Start-Sleep -Seconds 8; Shot $hwnd '2-loaded.png'

Click $hwnd 450 200    # empty area: activate the window first (synthetic input has no prior hover)
Click $hwnd 60 55      # first game row
Click $hwnd 621 25     # Start
Start-Sleep -Seconds 2; Shot $hwnd '3-running.png'
$stubs = Get-CimInstance Win32_Process | Where-Object { $_.ParentProcessId -eq $proc.Id }
"spawned: " + (($stubs | ForEach-Object { "$($_.Name) pid=$($_.ProcessId) cmd=[$($_.CommandLine)]" }) -join '; ')

Click $hwnd 546 25     # Toggle Log
Shot $hwnd '4-log.png'

if ($env:DGF_SMOKE_KILL) { Stop-Process -Id $proc.Id -Force; "force-killed app" } else { [W]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
$proc.WaitForExit(10000) | Out-Null
Start-Sleep -Milliseconds 500
"app exited: $($proc.HasExited)"
foreach ($s in $stubs) { "stub $($s.ProcessId) alive after close: $([bool](Get-Process -Id $s.ProcessId -ErrorAction SilentlyContinue))" }

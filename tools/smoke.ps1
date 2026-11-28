# Release smoke test (gate G6): launches the app, starts a spoof by KEYBOARD
# (Ctrl+F, text, Down, Enter), checks the stub process, then closes the window and
# verifies the stub died with it. Force-kill the app with $env:DGF_SMOKE_KILL=1 to
# check the job object's kill-on-close fallback. Usage:
#   pwsh tools/smoke.ps1 -Exe target\release\DiscordGameForger.exe -Out $env:TEMP\dgf-smoke
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
# Never leave an instance behind when a step fails.
trap {
  if ($script:proc -and -not $script:proc.HasExited) { Stop-Process -Id $script:proc.Id -Force }
  throw
}
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT value, int size);
  public static RECT VisibleRect(IntPtr h) {
    RECT r;
    if (DwmGetWindowAttribute(h, 9, out r, Marshal.SizeOf(typeof(RECT))) == 0 && r.R > r.L && r.B > r.T) { return r; }
    GetWindowRect(h, out r);
    return r;
  }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint attach, uint attachTo, bool on);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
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
  public static void ForceForeground(IntPtr h) {
    IntPtr fg = GetForegroundWindow();
    uint pid;
    uint fgThread = GetWindowThreadProcessId(fg, out pid);
    uint myThread = GetCurrentThreadId();
    if (fgThread != 0) { AttachThreadInput(myThread, fgThread, true); }
    SetForegroundWindow(h);
    BringWindowToTop(h);
    if (fgThread != 0) { AttachThreadInput(myThread, fgThread, false); }
  }
}
"@
New-Item -ItemType Directory -Force $Out | Out-Null
function Shot($hwnd, $name) {
  [W]::ForceForeground($hwnd) | Out-Null
  $r = [W]::VisibleRect($hwnd)
  $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
  for ($attempt = 0; $attempt -lt 25; $attempt++) {
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $g.Dispose()
    $first = $bmp.GetPixel([int]($bmp.Width / 2), [int]($bmp.Height / 2))
    $blank = $true
    foreach ($probe in @(@(4, 4), @(40, 12), @([int]($bmp.Width / 4), [int]($bmp.Height / 2)), @(8, ($bmp.Height - 8)))) {
      if ($bmp.GetPixel($probe[0], $probe[1]) -ne $first) { $blank = $false; break }
    }
    if (-not $blank) { break }
    Start-Sleep -Milliseconds 200
  }
  $bmp.Save((Join-Path $Out $name)); $bmp.Dispose()
}
function Send($hwnd, [string]$keys) {
  [W]::ForceForeground($hwnd) | Out-Null
  Start-Sleep -Milliseconds 120
  [System.Windows.Forms.SendKeys]::SendWait($keys)
  Start-Sleep -Milliseconds 400
}

$proc = Start-Process -FilePath $Exe -PassThru
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 60 -and $hwnd -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $hwnd = [W]::Find([uint32]$proc.Id, 'Discord Game Forger') }
if ($hwnd -eq [IntPtr]::Zero) { throw 'window not found' }
# Topmost (HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE) so screenshots hit this window.
[W]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, 0, 0, 3) | Out-Null
Start-Sleep -Milliseconds 400; Shot $hwnd '1-loading.png'
Start-Sleep -Seconds 8; Shot $hwnd '2-loaded.png'

Send $hwnd '^f'; Send $hwnd 'eraser'; Send $hwnd '{DOWN}'; Send $hwnd '{ENTER}'
Start-Sleep -Seconds 2; Shot $hwnd '3-running.png'
$stubs = Get-CimInstance Win32_Process | Where-Object { $_.ParentProcessId -eq $proc.Id }
if (-not $stubs) { throw 'no spoof stub was started by Enter' }
"spawned: " + (($stubs | ForEach-Object { "$($_.Name) pid=$($_.ProcessId) cmd=[$($_.CommandLine)]" }) -join '; ')

if ($env:DGF_SMOKE_KILL) { Stop-Process -Id $proc.Id -Force; "force-killed app" } else { [W]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
$proc.WaitForExit(10000) | Out-Null
Start-Sleep -Milliseconds 500
"app exited: $($proc.HasExited)"
foreach ($s in $stubs) { "stub $($s.ProcessId) alive after close: $([bool](Get-Process -Id $s.ProcessId -ErrorAction SilentlyContinue))" }

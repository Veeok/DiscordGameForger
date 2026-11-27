# Review evidence capture: screenshots of the main UI states plus startup, memory and CPU
# measurements of a release build. Drives the real window with synthetic input.
# Usage: pwsh tools/capture.ps1 -Exe target\release\DiscordGameForger.exe -Out <dir>
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class C {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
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
$metrics = [ordered]@{}
function Shot($name) {
  $r = New-Object C+RECT; [C]::GetWindowRect($script:hwnd, [ref]$r) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
  $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $Out $name)); $g.Dispose(); $bmp.Dispose()
}
function Click([double]$x, [double]$y) {
  $s = [C]::GetDpiForWindow($script:hwnd) / 96.0
  $p = New-Object C+POINT; $p.X = [int]($x * $s); $p.Y = [int]($y * $s)
  [C]::ClientToScreen($script:hwnd, [ref]$p) | Out-Null
  [C]::SetForegroundWindow($script:hwnd) | Out-Null
  [C]::SetCursorPos($p.X + 1, $p.Y) | Out-Null; Start-Sleep -Milliseconds 100
  [C]::SetCursorPos($p.X, $p.Y) | Out-Null; Start-Sleep -Milliseconds 150
  [C]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [C]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 500
}
function TypeText($text) { [System.Windows.Forms.SendKeys]::SendWait($text); Start-Sleep -Milliseconds 500 }
function Sample($label, $seconds) {
  $script:proc.Refresh(); $cpu0 = $script:proc.TotalProcessorTime; Start-Sleep -Seconds $seconds; $script:proc.Refresh()
  $cpu = ($script:proc.TotalProcessorTime - $cpu0).TotalMilliseconds
  $metrics["$label cpu_ms_per_s"] = [math]::Round($cpu / $seconds, 1)
  $metrics["$label working_set_mb"] = [math]::Round($script:proc.WorkingSet64 / 1MB, 1)
  $metrics["$label private_mb"] = [math]::Round($script:proc.PrivateMemorySize64 / 1MB, 1)
  $metrics["$label threads"] = $script:proc.Threads.Count
  $metrics["$label handles"] = $script:proc.HandleCount
}

$exeDir = Split-Path (Resolve-Path $Exe)
$log = Join-Path $exeDir 'logs\forger.log'
Remove-Item -Recurse -Force (Join-Path $exeDir 'bin\games') -ErrorAction SilentlyContinue
$sw = [Diagnostics.Stopwatch]::StartNew()
$script:proc = Start-Process -FilePath $Exe -PassThru
$script:hwnd = [IntPtr]::Zero
while ($script:hwnd -eq [IntPtr]::Zero -and $sw.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 20; $script:hwnd = [C]::Find([uint32]$proc.Id, 'Discord Game Forger') }
$metrics['window_visible_ms'] = $sw.ElapsedMilliseconds
[C]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, 0, 0, 3) | Out-Null
Shot '01-loading.png'
while (-not (Select-String -Path $log -Pattern 'Loaded \d+ detectable games' -Quiet -ErrorAction SilentlyContinue) -and $sw.Elapsed.TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50 }
$metrics['catalog_loaded_ms'] = $sw.ElapsedMilliseconds
Start-Sleep -Milliseconds 500; Shot '02-loaded.png'
Sample 'idle_after_load' 10

Click 450 200                      # activate window
Click 89 23; TypeText 'zzzz-no-match'; Shot '03-search-no-results.png'
Click 89 23; TypeText '^a{BACKSPACE}'; TypeText 'dokapon'
Click 60 55; Shot '04-selected-no-valid-path-game.png'
Click 621 25; Shot '05-no-valid-path-dialog.png'
Click 400 260                      # "No" sits near the dialog's bottom; fall back to Escape
[System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 400; Shot '06-after-dialog.png'
Click 89 23; TypeText '^a{BACKSPACE}'; TypeText 'where winds'
Click 60 55; Click 621 25; Start-Sleep -Seconds 2; Shot '07-running.png'
Sample 'one_spoof_running' 10
Click 546 25; Shot '08-log.png'
Click 546 25
$sw2 = [Diagnostics.Stopwatch]::StartNew()
[C]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
$proc.WaitForExit(15000) | Out-Null
$metrics['close_to_exit_ms'] = $sw2.ElapsedMilliseconds
$metrics['exe_bytes'] = (Get-Item $Exe).Length
$metrics | ConvertTo-Json | Set-Content (Join-Path $Out 'metrics.json')
Copy-Item $log (Join-Path $Out 'forger.log')
$metrics | Format-Table -AutoSize | Out-String

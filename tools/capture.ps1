# Review evidence capture: screenshots of the main UI states plus startup, memory and CPU
# measurements of a release build. The app is driven by KEYBOARD input (Ctrl+F, text,
# Down, Enter, Delete) so the capture does not depend on pixel coordinates; the only
# pointer-free extra is a UI Automation invoke for the Log tab.
# Usage: pwsh tools/capture.ps1 -Exe target\release\DiscordGameForger.exe -Out <dir>
param([string]$Exe, [string]$Out, [switch]$NativeUI, [switch]$PreserveData)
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
public static class C {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT value, int size);
  // The visible window rect: the window rect without the drop shadow around it.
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
  // SetForegroundWindow alone is refused while another process owns the focus;
  // attaching to its input queue lifts that restriction.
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
  # The visible window rect (no drop shadow). A window that has not painted yet
  # is uniformly white/blank, so the capture retries until it has content.
  [C]::ForceForeground($script:hwnd) | Out-Null
  for ($wait = 0; $wait -lt 50; $wait++) {
    $r = [C]::VisibleRect($script:hwnd)
    if (($r.R - $r.L) -gt 0 -and ($r.B - $r.T) -gt 0) { break }
    Start-Sleep -Milliseconds 100
  }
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
# Keys go to the focused window only, so the app is raised before every send.
function Send([string]$keys) {
  [C]::ForceForeground($script:hwnd) | Out-Null
  Start-Sleep -Milliseconds 120
  [System.Windows.Forms.SendKeys]::SendWait($keys)
  Start-Sleep -Milliseconds 450
}
# UI Automation invoke by accessible name, so no pixel coordinates are needed.
function Invoke-ByName([string]$name) {
  try {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($script:hwnd)
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $name)
    $node = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
    if ($null -eq $node) { return $false }
    # A selectable egui button may expose Toggle or SelectionItem instead of Invoke.
    foreach ($pattern in @(
        [System.Windows.Automation.InvokePattern]::Pattern,
        [System.Windows.Automation.TogglePattern]::Pattern,
            [System.Windows.Automation.SelectionItemPattern]::Pattern,
            [System.Windows.Automation.ExpandCollapsePattern]::Pattern)) {
      try {
        $p = $node.GetCurrentPattern($pattern)
        if ($pattern -eq [System.Windows.Automation.TogglePattern]::Pattern) { $p.Toggle() }
        elseif ($pattern -eq [System.Windows.Automation.SelectionItemPattern]::Pattern) { $p.Select() }
                elseif ($pattern -eq [System.Windows.Automation.ExpandCollapsePattern]::Pattern) { $p.Expand() }
                else { $p.Invoke() }
        Start-Sleep -Milliseconds 600
        return $true
      } catch { continue }
    }
    Write-Warning "no usable UI Automation pattern for '$name'"
    return $false
  } catch {
    Write-Warning "UI Automation invoke of '$name' failed: $($_.Exception.Message)"
    return $false
  }
}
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
if (-not $PreserveData) {
Remove-Item -Recurse -Force (Join-Path $exeDir 'bin\games') -ErrorAction SilentlyContinue
# A cold cache makes the first screenshot show the loading state (C37).
Remove-Item -Recurse -Force (Join-Path $exeDir 'cache') -ErrorAction SilentlyContinue
Remove-Item -Force $log -ErrorAction SilentlyContinue
}
$sw = [Diagnostics.Stopwatch]::StartNew()
$script:proc = Start-Process -FilePath $Exe -PassThru
$script:hwnd = [IntPtr]::Zero
while ($script:hwnd -eq [IntPtr]::Zero -and $sw.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 20; $script:hwnd = [C]::Find([uint32]$proc.Id, 'Discord Game Forger') }
$metrics['window_visible_ms'] = $sw.ElapsedMilliseconds
# Topmost (HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE) so screenshots catch this window.
[C]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, 0, 0, 3) | Out-Null
# The loading shot comes first; `Shot` raises the window and waits for paint.
Shot '01-loading.png'
while (-not (Select-String -Path $log -Pattern 'Loaded \d+ detectable games' -Quiet -ErrorAction SilentlyContinue) -and $sw.Elapsed.TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50 }
$metrics['catalog_loaded_ms'] = $sw.ElapsedMilliseconds
Start-Sleep -Milliseconds 500; Shot '02-loaded.png'
Sample 'idle_after_load' 10

if ($NativeUI) {
    Send '^k'; Send 'zzzz-no-match'; Shot '03-empty-list.png'
    Send '^k'; Send 'team fortress'; Shot '04-search.png'
    Send '{DOWN}'; Shot '05-selected-island.png'
    if (-not (Invoke-ByName 'Set session goal')) { throw 'Goal picker not accessible' }
    if (-not (Invoke-ByName '15 min')) { throw 'Goal preset not accessible' }
    Send '{ESC}'
    if (-not (Invoke-ByName 'Play')) { throw 'Play not accessible' }
    Start-Sleep -Seconds 2
    Shot '06-running-goal.png'
    Sample 'one_spoof_running' 10
    Send '^k'; Send 'counter-strike'; Send '{DOWN}'; Send '{ENTER}'
    Shot '07-two-running.png'
    if (-not (Invoke-ByName 'Running games')) { throw 'Running rail not accessible' }
    Shot '08-drawer.png'
    Send '{ESC}'
    if (-not (Invoke-ByName 'Settings')) { throw 'Settings not accessible' }
    if (-not (Invoke-ByName 'Light')) { throw 'Light appearance not accessible' }
    Shot '09-settings-light.png'
    if (-not (Invoke-ByName 'Dark')) { throw 'Dark appearance not accessible' }
    Shot '10-settings-dark.png'
    Send '{ESC}'
    if (Invoke-ByName 'Activity') { Shot '11-activity.png' }
    if (-not (Invoke-ByName 'Maximize')) { throw 'Maximize not accessible' }
    Shot '12-maximized.png'
} else {
# Empty search state.
Send '^f'; Send 'zzzz-no-match'; Shot '03-search-no-results.png'
# A game whose only executable Discord describes with a '~' name: no valid path.
Send '^f'; Send 'sword of fury'; Send '{DOWN}'; Shot '04-selected-no-valid-path-game.png'
Send '{ENTER}'; Start-Sleep -Milliseconds 300; Shot '05-no-valid-path-dialog.png'
Send '{ESC}'; Start-Sleep -Milliseconds 300; Shot '06-after-dialog.png'
# Start a spoof with the keyboard and leave it running.
Send '^f'; Send 'team fortress'; Send '{DOWN}'; Send '{ENTER}'; Start-Sleep -Seconds 2; Shot '07-running.png'
Sample 'one_spoof_running' 10
if (Invoke-ByName 'Log') { Shot '08-log.png' } else { Write-Warning 'Log tab not reachable; 08-log.png skipped' }
# Esc leaves the search box (and clears it), then Delete stops the selected row.
Send '{ESC}'; Send '{DELETE}'; Start-Sleep -Milliseconds 800; Shot '09-stopped.png'
}

$sw2 = [Diagnostics.Stopwatch]::StartNew()
[C]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
$proc.WaitForExit(15000) | Out-Null
$metrics['close_to_exit_ms'] = $sw2.ElapsedMilliseconds
$metrics['exe_bytes'] = (Get-Item $Exe).Length
$metrics | ConvertTo-Json | Set-Content (Join-Path $Out 'metrics.json')
Copy-Item $log (Join-Path $Out 'forger.log') -ErrorAction SilentlyContinue
$metrics | Format-Table -AutoSize | Out-String

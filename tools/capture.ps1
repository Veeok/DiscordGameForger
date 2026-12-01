# Review evidence capture: screenshots of the main UI states plus startup, memory and CPU
# measurements of a release build. The app is driven by KEYBOARD input (Ctrl+F, text,
# Down, Enter, Delete) so the capture does not depend on pixel coordinates; the only
# pointer-free extra is a UI Automation invoke for controls that have no shortcut.
# Usage: pwsh tools/capture.ps1 -Exe target\release\DiscordGameForger.exe -Out <dir>
#
# -Parity captures the six prototype parity states of docs/superpowers/plans/
# 2026-11-30-native-ui-parity.md for BOTH themes into <Out>\<theme>\ (the theme is
# forced through preferences.json before each launch, see crates/forger-app/src/prefs.rs
# and ForgerApp::on_exit for the location). The UI today is still the pre-parity
# rendering, so these shots record the current state, not a passing comparison.
param([string]$Exe, [string]$Out, [switch]$NativeUI, [switch]$PreserveData, [switch]$Parity)
$ErrorActionPreference = 'Stop'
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
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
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
if (-not $Exe -or -not $Out) { throw 'Usage: pwsh tools/capture.ps1 -Exe <exe> -Out <dir> [-NativeUI|-Parity] [-PreserveData]' }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "no executable at '$Exe'" }
$script:proc = $null
$script:hwnd = [IntPtr]::Zero
$script:shotDir = $Out
$script:savedCursor = $null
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
  # Park the pointer on empty title-bar space: a leftover hover would otherwise
  # paint a tooltip or a hover fill that the prototype render does not have.
  if (-not $script:savedCursor) {
    $script:savedCursor = New-Object 'C+POINT'
    [C]::GetCursorPos([ref]$script:savedCursor) | Out-Null
  }
  [C]::SetCursorPos($r.L + 150, $r.T + 8) | Out-Null
  Start-Sleep -Milliseconds 150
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
  $path = Join-Path $script:shotDir $name
  $bmp.Save($path); $bmp.Dispose()
  Write-Host "captured $path"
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

# --- Teardown -----------------------------------------------------------------
# A parity run starts and stops a spoof, so the app and every stub it copied into
# bin\ must be gone when the script ends - also when a step throws.
function Close-App {
  if (-not $script:proc) { return }
  if (-not $script:proc.HasExited) {
    if ($script:hwnd -ne [IntPtr]::Zero) {
      [C]::PostMessage($script:hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    }
    if (-not $script:proc.WaitForExit(10000)) {
      Stop-Process -Id $script:proc.Id -Force -ErrorAction SilentlyContinue
      $script:proc.WaitForExit(5000) | Out-Null
    }
  }
  $script:proc = $null
  $script:hwnd = [IntPtr]::Zero
}
# The spoof stub runs from a copy under <root>\bin; with a fallback data root that
# folder sits in LocalAppData instead of next to the executable.
function Stop-Spoofs {
  if (-not $script:binDir) { return }
  $roots = @($script:binDir)
  $fallback = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'DiscordGameForger\bin'
  if (Test-Path -LiteralPath $fallback) { $roots += $fallback }
  foreach ($process in @(Get-Process -ErrorAction SilentlyContinue)) {
    try { $path = $process.Path } catch { continue }
    if (-not $path) { continue }
    foreach ($root in $roots) {
      if ($path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
        Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        Write-Host "stopped spoof process $($process.ProcessName) ($($process.Id))"
        break
      }
    }
  }
}

$exeDir = Split-Path (Resolve-Path $Exe)
$script:binDir = Join-Path $exeDir 'bin'
$log = Join-Path $exeDir 'logs\forger.log'

# Force the theme and the default portrait window before launch. preferences.json
# lives next to the cache folder (crates/forger-app/src/main.rs run()). Every other
# field is left out on purpose: the shots then show the app's real defaults, so the
# settings switches match the reference render instead of this tool's wishes.
function Write-Prefs([string]$theme) {
  [ordered]@{
    theme        = $theme
    window_size  = @(400, 640)
    panel_widths = @(300, 256)
  } | ConvertTo-Json | Set-Content -Path (Join-Path $exeDir 'preferences.json') -Encoding utf8
}
function Start-App {
  $script:proc = Start-Process -FilePath $Exe -PassThru
  $script:hwnd = [IntPtr]::Zero
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($script:hwnd -eq [IntPtr]::Zero -and $sw.Elapsed.TotalSeconds -lt 15) {
    Start-Sleep -Milliseconds 20
    $script:hwnd = [C]::Find([uint32]$script:proc.Id, 'Discord Game Forger')
  }
  if ($script:hwnd -eq [IntPtr]::Zero) { throw "the 'Discord Game Forger' window did not appear within 15 s" }
  # Topmost (HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE) so screenshots catch this window.
  [C]::SetWindowPos($script:hwnd, [IntPtr](-1), 0, 0, 0, 0, 3) | Out-Null
}
# The catalog load logs one line, so a fresh log makes the wait unambiguous. The
# log is cleared *before* launch: the logger rotates an existing file on startup
# and would keep writing to a handle the script had just deleted.
function Reset-Log {
  Remove-Item -Force $log, (Join-Path $exeDir 'logs\forger.prev.log') -ErrorAction SilentlyContinue
}
# The cache is kept: parity states are about the loaded UI, not the loading skeleton.
function Wait-Catalog {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt 30) {
    if ((Test-Path -LiteralPath $log) -and (Select-String -Path $log -Pattern 'Loaded \d+ detectable games' -Quiet)) {
      Start-Sleep -Milliseconds 500
      return
    }
    Start-Sleep -Milliseconds 50
  }
  throw "no 'Loaded ... detectable games' line in $log within 30 s; the data root may have fallen back to LocalAppData"
}

# The six states of the parity plan, in the order the prototype renders them. Every
# control is reached by keyboard or by its accessible name; no pixel coordinates.
function Capture-Parity([string]$theme) {
  $script:shotDir = Join-Path $Out $theme
  New-Item -ItemType Directory -Force $script:shotDir | Out-Null
  Write-Prefs $theme
  Reset-Log
  Start-App
  try {
    Wait-Catalog
    # p1: the brief's search, the first match selected. Esc clears the query again,
    # as in the reference render, and leaves the selection and the island in place.
    Send '^k'; Send '100 asian cats'; Send '{DOWN}'; Send '{ESC}'
    Shot 'p1-portrait-selected.png'
    # p2: Settings, which has no keyboard shortcut.
    if (-not (Invoke-ByName 'Settings')) { throw 'no control named Settings is reachable through UI Automation' }
    Shot 'p2-settings.png'
    Send '{ESC}'
    # p3: started with Enter from the island's shortcut, so the toast is still up.
    # Closing Settings gives focus back to its button, where Enter would reopen it,
    # so the empty search box takes the keyboard first.
    Send '^k'
    Send '{ENTER}'
    Start-Sleep -Milliseconds 800
    Shot 'p3-playing-toast.png'
    # The next two states show no toast; it lives 2.2 s (state::NOTICE_TTL).
    Start-Sleep -Seconds 3
    # p4: the running drawer, opened from the rail.
    if (-not (Invoke-ByName 'Expand running games, 1 running')) { throw 'no control named Expand running games, 1 running is reachable through UI Automation' }
    Shot 'p4-running-drawer.png'
    # p5: drawer closed again, Activity expanded.
    Send '{ESC}'
    if (-not (Invoke-ByName 'Activity')) { throw 'no control named Activity is reachable through UI Automation' }
    Shot 'p5-rail-and-activity.png'
    # p6: the session-goal menu. Activity is closed first so the menu is captured
    # over the list rather than over an unrelated panel.
    if (-not (Invoke-ByName 'Activity')) { throw 'no control named Activity is reachable through UI Automation' }
    if (-not (Invoke-ByName 'Set session goal')) { throw 'no control named Set session goal is reachable through UI Automation' }
    Shot 'p6-goal-menu.png'
  } finally {
    Close-App
    Stop-Spoofs
  }
}

try {
  if ($Parity) {
    # The cache is kept so the catalog loads from disk instead of the network.
    foreach ($theme in @('dark', 'light')) {
      Write-Host "parity capture: $theme"
      Capture-Parity $theme
    }
    "parity capture: $((Get-ChildItem -Recurse -Path $Out -Filter *.png).Count) screenshots under $Out"
    return
  }

  if (-not $PreserveData) {
  Remove-Item -Recurse -Force (Join-Path $exeDir 'bin\games') -ErrorAction SilentlyContinue
  # A cold cache makes the first screenshot show the loading state (C37).
  Remove-Item -Recurse -Force (Join-Path $exeDir 'cache') -ErrorAction SilentlyContinue
  Remove-Item -Force $log -ErrorAction SilentlyContinue
  # Saved goals and window size from an earlier run would change the flow's controls.
  Remove-Item -Force (Join-Path $exeDir 'preferences.json') -ErrorAction SilentlyContinue
  }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-App
  $metrics['window_visible_ms'] = $sw.ElapsedMilliseconds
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
      if (-not (Invoke-ByName 'Expand running games, 2 running')) { throw 'Running rail not accessible' }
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
} finally {
  Close-App
  Stop-Spoofs
  # Leave the operator's pointer where it was before the capture.
  if ($script:savedCursor) { [C]::SetCursorPos($script:savedCursor.X, $script:savedCursor.Y) | Out-Null }
}

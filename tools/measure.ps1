# Launch-only performance measurement: starts the app (never a game), and reports
# the exe size, the time until the window is actually visible (eframe creates it
# hidden until the first frame is painted), and idle private memory and CPU once
# the game list has loaded. The data folder next to the exe is kept, so runs are
# warm (cached game list and icons) and comparable.
#
# Usage: pwsh tools/measure.ps1 -Exe target/release/DiscordGameForger.exe [-Runs 3]
param([Parameter(Mandatory = $true)][string]$Exe, [int]$Runs = 3, [int]$SettleSeconds = 10, [int]$SampleSeconds = 10)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class M {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static IntPtr Visible(uint pid, string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h)) return true;
      var t = new System.Text.StringBuilder(256); GetWindowText(h, t, 256);
      if (t.ToString() == title) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
}
"@
if (Get-Process DiscordGameForger -ErrorAction SilentlyContinue) { throw 'Close Discord Game Forger first: only one instance can run.' }
$log = Join-Path (Split-Path $Exe) 'logs\forger.log'
$bytes = (Get-Item -LiteralPath $Exe).Length
$results = @()
for ($run = 1; $run -le $Runs; $run++) {
  Remove-Item -LiteralPath $log -Force -ErrorAction SilentlyContinue
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $proc = Start-Process -FilePath $Exe -PassThru
  try {
    $hwnd = [IntPtr]::Zero
    while ($hwnd -eq [IntPtr]::Zero -and $sw.Elapsed.TotalSeconds -lt 20) {
      $hwnd = [M]::Visible([uint32]$proc.Id, 'Discord Game Forger')
      if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 5 }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'the window never became visible' }
    $firstPaint = [math]::Round($sw.Elapsed.TotalMilliseconds)
    while (-not (Select-String -LiteralPath $log -Pattern 'Loaded \d+ detectable games' -Quiet -ErrorAction SilentlyContinue)) {
      if ($sw.Elapsed.TotalSeconds -gt 60) { throw 'the game list did not load within 60 s' }
      Start-Sleep -Milliseconds 50
    }
    $loaded = [math]::Round($sw.Elapsed.TotalMilliseconds)
    Start-Sleep -Seconds $SettleSeconds
    $proc.Refresh(); $cpu0 = $proc.TotalProcessorTime
    Start-Sleep -Seconds $SampleSeconds
    $proc.Refresh()
    $row = [ordered]@{
      run = $run
      exe_bytes = $bytes
      first_paint_ms = $firstPaint
      list_loaded_ms = $loaded
      idle_private_mb = [math]::Round($proc.PrivateMemorySize64 / 1MB, 1)
      idle_cpu_ms_per_s = [math]::Round((($proc.TotalProcessorTime - $cpu0).TotalMilliseconds) / $SampleSeconds, 2)
      threads = $proc.Threads.Count
    }
    $results += [pscustomobject]$row
    $row | ConvertTo-Json -Compress
  } finally {
    if (-not $proc.HasExited) {
      $h = [M]::Visible([uint32]$proc.Id, 'Discord Game Forger')
      if ($h -ne [IntPtr]::Zero) { [M]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
      if (-not $proc.WaitForExit(10000)) { Stop-Process -Id $proc.Id -Force }
    }
  }
}
$median = { param($name) ($results | Sort-Object $name)[[int][math]::Floor(($results.Count - 1) / 2)].$name }
[ordered]@{
  median = $true; exe_bytes = $bytes
  first_paint_ms = & $median 'first_paint_ms'; list_loaded_ms = & $median 'list_loaded_ms'
  idle_private_mb = & $median 'idle_private_mb'; idle_cpu_ms_per_s = & $median 'idle_cpu_ms_per_s'; threads = & $median 'threads'
} | ConvertTo-Json -Compress

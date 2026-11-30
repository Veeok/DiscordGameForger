# Parity contact sheet: every state present in both folders, prototype reference on the
# left and the native capture of the same state on the right, one labelled row per state,
# all rows stacked into a single PNG.
#
# Both images of a pair are drawn 1:1 in device pixels (one shared scale), so a size or
# density difference between the reference and the native window stays visible instead of
# being stretched away by an independent fit.
#
# A reference render may carry the theme in its file name (p2-settings-dark.png) while a
# capture folder is already per theme (dark\p2-settings.png). An exact file name wins;
# otherwise a trailing -dark/-light is dropped when that base name exists.
#
# Usage: pwsh tools/compare.ps1 -Native <dir> -Reference <dir> -Out <png>
param(
  [Parameter(Mandatory = $true)][string]$Native,
  [Parameter(Mandatory = $true)][string]$Reference,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

# Geometry of the sheet, in device pixels.
$pad = 12
$gap = 16
$labelHeight = 18
$separatorWidth = 1
$background = [System.Drawing.Color]::FromArgb(245, 245, 246)
$labelInk = [System.Drawing.Color]::FromArgb(32, 32, 36)
$separatorInk = [System.Drawing.Color]::FromArgb(176, 176, 182)

$refDir = (Resolve-Path -LiteralPath $Reference).Path
$natDir = (Resolve-Path -LiteralPath $Native).Path
$nativeByName = @{}
foreach ($file in Get-ChildItem -LiteralPath $natDir -Filter *.png -File) {
  $nativeByName[$file.Name.ToLowerInvariant()] = $file.FullName
}

$pairs = @()
$matched = @{}
foreach ($file in @(Get-ChildItem -LiteralPath $refDir -Filter *.png -File | Sort-Object Name)) {
  $key = $file.Name.ToLowerInvariant()
  $nativePath = $null
  if ($nativeByName.ContainsKey($key)) {
    $nativePath = $nativeByName[$key]
  } else {
    $base = $key -replace '-(dark|light)\.png$', '.png'
    if ($base -ne $key -and $nativeByName.ContainsKey($base)) { $nativePath = $nativeByName[$base] }
  }
  if ($nativePath) {
    $pairs += [pscustomobject]@{ Name = $file.Name; ReferencePath = $file.FullName; NativePath = $nativePath }
    $matched[$nativePath] = $true
  } else {
    Write-Warning "no native capture named '$($file.Name)' in $natDir"
  }
}
foreach ($name in $nativeByName.Keys) {
  $path = $nativeByName[$name]
  if (-not $matched.ContainsKey($path)) {
    Write-Warning "no reference render for '$([System.IO.Path]::GetFileName($path))' in $refDir"
  }
}
if ($pairs.Count -eq 0) {
  throw "No PNG file name appears in both '$refDir' and '$natDir'; nothing to compare."
}

# Load every image once, then size the sheet from the largest pair.
# Not $reference/$native: those collate with the -Reference/-Native parameters
# (PowerShell names are case-insensitive) and the [string] cast would eat the image.
$rows = @()
foreach ($pair in $pairs) {
  $refImage = [System.Drawing.Image]::FromFile($pair.ReferencePath)
  $natImage = [System.Drawing.Image]::FromFile($pair.NativePath)
  $rows += [pscustomobject]@{
    Name          = $pair.Name
    ReferencePath = $pair.ReferencePath
    NativePath    = $pair.NativePath
    Reference     = $refImage
    Native        = $natImage
    Width         = [math]::Max($refImage.Width, $natImage.Width)
    Height        = [math]::Max($refImage.Height, $natImage.Height)
  }
}

$columnWidth = [int]($rows | Measure-Object -Property Width -Maximum).Maximum
$labels = @()
foreach ($row in $rows) {
  $nativeName = [System.IO.Path]::GetFileName($row.NativePath)
  $heading = if ($nativeName -eq $row.Name) { $row.Name } else { '{0}  |  {1}' -f $row.Name, $nativeName }
  $labels += '{0}    reference {1}x{2} (left)   |   native {3}x{4} (right)' -f `
    $heading, $row.Reference.Width, $row.Reference.Height, $row.Native.Width, $row.Native.Height
}

$sheet = $null
$font = $null
try {
  try {
    $font = New-Object System.Drawing.Font 'Segoe UI', 8
  } catch {
    $font = New-Object System.Drawing.Font 'Arial', 8
  }
  # Measure the labels on a throwaway surface so a long name widens the sheet
  # instead of being clipped at the right column.
  $labelWidth = 0
  $probe = New-Object System.Drawing.Bitmap 1, 1
  try {
    $probeGraphics = [System.Drawing.Graphics]::FromImage($probe)
    try {
      foreach ($label in $labels) {
        $size = $probeGraphics.MeasureString($label, $font)
        $labelWidth = [math]::Max($labelWidth, $size.Width)
      }
    } finally { $probeGraphics.Dispose() }
  } finally { $probe.Dispose() }

  $sheetWidth = [int][math]::Max(2 * $pad + 2 * $columnWidth + $separatorWidth, $labelWidth + 2 * $pad)
  $sheetHeight = [int](2 * $pad)
  foreach ($row in $rows) { $sheetHeight += $labelHeight + $row.Height + $gap }
  $sheetHeight -= $gap

  $sheet = New-Object System.Drawing.Bitmap $sheetWidth, $sheetHeight
  $g = [System.Drawing.Graphics]::FromImage($sheet)
  try {
    $g.Clear($background)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $brush = New-Object System.Drawing.SolidBrush $labelInk
    $separator = New-Object System.Drawing.SolidBrush $separatorInk
    $rightX = $pad + $columnWidth + $separatorWidth
    $y = $pad
    for ($i = 0; $i -lt $rows.Count; $i++) {
      $row = $rows[$i]
      $g.DrawString($labels[$i], $font, $brush, [single]$pad, [single]($y + 2))
      $g.FillRectangle($separator, $pad + $columnWidth, $y, $separatorWidth, $labelHeight + $row.Height)
      $y += $labelHeight
      $g.DrawImage($row.Reference, $pad, $y, $row.Reference.Width, $row.Reference.Height)
      $g.DrawImage($row.Native, $rightX, $y, $row.Native.Width, $row.Native.Height)
      $y += $row.Height + $gap
    }
    $brush.Dispose()
    $separator.Dispose()
  } finally {
    $g.Dispose()
  }

  $outPath = [System.IO.Path]::GetFullPath($Out)
  $outDir = [System.IO.Path]::GetDirectoryName($outPath)
  if ($outDir) { New-Item -ItemType Directory -Force $outDir | Out-Null }
  $sheet.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
  if ($sheet) { $sheet.Dispose() }
  if ($font) { $font.Dispose() }
  foreach ($row in $rows) { $row.Reference.Dispose(); $row.Native.Dispose() }
}
'{0} pairs -> {1} ({2}x{3})' -f $pairs.Count, $outPath, $sheetWidth, $sheetHeight

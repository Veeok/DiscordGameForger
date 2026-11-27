#Requires -Version 7.0
<#
.SYNOPSIS
    Builds the release executable and packages it for distribution.

.DESCRIPTION
    Run with `pwsh tools/package.ps1` from the repository root (paths are resolved
    from this script's location, so any working directory works).

    Produces:
      dist\DiscordGameForger-<version>-x86_64-windows\
          DiscordGameForger.exe
          README.md
          CHANGELOG.md
          SHA256SUMS.txt          sha256sum format, hash of DiscordGameForger.exe
      dist\DiscordGameForger-<version>-x86_64-windows.zip
      dist\SHA256SUMS.txt        sha256sum format, hash of the zip
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Invoke-Checked {
    param(
        [Parameter(Mandatory)][string]$Command,
        [Parameter(Mandatory)][string[]]$Arguments
    )
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Command $($Arguments -join ' ') failed with exit code $LASTEXITCODE"
    }
}

function Get-Sha256 {
    param([Parameter(Mandatory)][string]$Path)
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Write-ChecksumFile {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string[]]$Lines
    )
    # sha256sum format: lowercase hex, two spaces, file name, newline-terminated.
    [System.IO.File]::WriteAllText($Path, (($Lines -join "`n") + "`n"), [System.Text.UTF8Encoding]::new($false))
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $repoRoot
try {
    Write-Host "Reading forger-app version..."
    $metadataJson = & cargo metadata --format-version 1 --no-deps
    if ($LASTEXITCODE -ne 0) {
        throw "cargo metadata failed with exit code $LASTEXITCODE"
    }
    $metadata = $metadataJson | ConvertFrom-Json
    $package = @($metadata.packages) | Where-Object { $_.name -eq 'forger-app' } | Select-Object -First 1
    if (-not $package) {
        throw "cargo metadata did not list a package named 'forger-app'"
    }
    $version = [string]$package.version
    if (-not $version) {
        throw "forger-app has no version"
    }
    Write-Host "Version: $version"

    Write-Host "Building forger-app (release)..."
    Invoke-Checked -Command 'cargo' -Arguments @('build', '--release', '--locked', '-p', 'forger-app')

    $exe = Join-Path $repoRoot 'target\release\DiscordGameForger.exe'
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw "release executable not found: $exe"
    }
    foreach ($doc in 'README.md', 'CHANGELOG.md') {
        if (-not (Test-Path -LiteralPath (Join-Path $repoRoot $doc) -PathType Leaf)) {
            throw "missing $doc at the repository root"
        }
    }

    $name = "DiscordGameForger-$version-x86_64-windows"
    $dist = Join-Path $repoRoot 'dist'
    $packageDir = Join-Path $dist $name
    $zipPath = Join-Path $dist "$name.zip"

    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    if (Test-Path -LiteralPath $packageDir) {
        Remove-Item -LiteralPath $packageDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $packageDir -Force | Out-Null

    Copy-Item -LiteralPath $exe -Destination (Join-Path $packageDir 'DiscordGameForger.exe')
    Copy-Item -LiteralPath (Join-Path $repoRoot 'README.md') -Destination $packageDir
    Copy-Item -LiteralPath (Join-Path $repoRoot 'CHANGELOG.md') -Destination $packageDir

    $packagedExe = Join-Path $packageDir 'DiscordGameForger.exe'
    $exeHash = Get-Sha256 -Path $packagedExe
    Write-ChecksumFile -Path (Join-Path $packageDir 'SHA256SUMS.txt') -Lines @("$exeHash  DiscordGameForger.exe")

    if (Test-Path -LiteralPath $zipPath) {
        Remove-Item -LiteralPath $zipPath -Force
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $packageDir,
        $zipPath,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $true)
    if (-not (Test-Path -LiteralPath $zipPath -PathType Leaf)) {
        throw "zip archive was not created: $zipPath"
    }

    $zipReader = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $entries = @($zipReader.Entries | ForEach-Object { $_.FullName })
    } finally {
        $zipReader.Dispose()
    }
    if ($entries.Count -eq 0) {
        throw "zip archive is empty: $zipPath"
    }
    $expected = @(
        "$name/DiscordGameForger.exe",
        "$name/README.md",
        "$name/CHANGELOG.md",
        "$name/SHA256SUMS.txt"
    )
    foreach ($entry in $expected) {
        if ($entries -notcontains $entry) {
            throw "zip archive is missing $entry"
        }
    }
    if ($entries | Where-Object { $_ -like '*\*' }) {
        throw "zip archive contains backslash separators"
    }

    $zipHash = Get-Sha256 -Path $zipPath
    Write-ChecksumFile -Path (Join-Path $dist 'SHA256SUMS.txt') -Lines @("$zipHash  $name.zip")

    if ((Get-Sha256 -Path $packagedExe) -ne $exeHash) {
        throw "sha256 of the packaged executable changed unexpectedly"
    }
    if ((Get-Sha256 -Path $zipPath) -ne $zipHash) {
        throw "sha256 of the archive changed unexpectedly"
    }

    $exeSize = (Get-Item -LiteralPath $packagedExe).Length
    $zipSize = (Get-Item -LiteralPath $zipPath).Length
    Write-Host ''
    Write-Host "Packaged $name"
    Write-Host ("  exe   {0} bytes  sha256 {1}" -f $exeSize, $exeHash)
    Write-Host ("  zip   {0} bytes  sha256 {1}" -f $zipSize, $zipHash)
    Write-Host ("  out   {0}" -f $dist)
    Write-Host ("  out   {0}" -f $zipPath)
} finally {
    Pop-Location
}

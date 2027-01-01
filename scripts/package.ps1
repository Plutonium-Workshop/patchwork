# Builds the Patchwork release binary and, when Inno Setup 6 is available, compiles
# installer\patchwork.iss into a Windows installer in dist\.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package.ps1 -SkipBuild
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package.ps1 -NoInstaller

param(
    [switch]$SkipBuild,
    [switch]$NoInstaller
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Read the version from Cargo.toml so the installer name follows the crate version.
$version = '0.1.0'
$cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $version = $Matches[1]
}

$exe = Join-Path $root 'target\release\patchwork.exe'

if (-not $SkipBuild) {
    Write-Host "Building release binary (cargo build --release)..."
    & cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }
}

if (-not (Test-Path $exe)) {
    throw "Release binary not found: $exe. Run this script without -SkipBuild first."
}

if ($NoInstaller) {
    Write-Host "Release binary ready: $exe"
    exit 0
}

$icon = Join-Path $root 'assets\icon.ico'
if (-not (Test-Path $icon)) {
    Write-Host "assets\icon.ico is missing; generating icon assets with scripts\make-icon.ps1 ..."
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'make-icon.ps1')
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $icon)) {
        throw "Icon generation failed; cannot compile the installer without assets\icon.ico."
    }
}

# Locate Inno Setup's command line compiler.
$iscc = $null
$cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
if ($cmd) {
    $iscc = $cmd.Source
}
if (-not $iscc) {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
        'C:\Program Files\Inno Setup 6\ISCC.exe'
    )
    foreach ($candidate in $candidates) {
        if (Test-Path $candidate) {
            $iscc = $candidate
            break
        }
    }
}

if (-not $iscc) {
    Write-Host ""
    Write-Host "Inno Setup 6 (ISCC.exe) was not found."
    Write-Host "Release binary: $exe"
    Write-Host "Install Inno Setup 6 from https://jrsoftware.org/isdl.php and run this script again"
    Write-Host "to compile installer\patchwork.iss into dist\Patchwork-Setup-$version.exe."
    exit 2
}

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null

Write-Host "Compiling installer with $iscc ..."
& $iscc "/DMyAppVersion=$version" (Join-Path $root 'installer\patchwork.iss')
if ($LASTEXITCODE -ne 0) {
    throw "ISCC failed with exit code $LASTEXITCODE"
}

$installer = Join-Path $dist "Patchwork-Setup-$version.exe"
if (Test-Path $installer) {
    $info = Get-Item $installer
    Write-Host ("Installer created: {0} ({1:N0} bytes)" -f $installer, $info.Length)
} else {
    Write-Host "ISCC finished. Files in dist\:"
    Get-ChildItem $dist | ForEach-Object { Write-Host "  $($_.FullName)" }
}

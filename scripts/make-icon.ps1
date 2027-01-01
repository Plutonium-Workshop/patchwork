# Regenerates the Patchwork mark assets from assets\brandmark\pwblacklogo.png and
# assets\brandmark\pwblack.png (horizontal website wordmark):
#   assets\logo-mark.png       (512x512, transparent background, used in the app UI)
#   assets\icon-256.png        (256x256, transparent background, window/taskbar icon)
#   assets\icon.ico            (16-256 px multi-size Windows icon, used by the installer)
#   assets\wordmark-light.png  (transparent wordmark for dark backgrounds, sign-in screen)
#   assets\wordmark-dark.png   (transparent wordmark for light backgrounds, sign-in screen)
#
# The actual image work is done by examples\mkicon.rs so it does not depend on
# System.Drawing or any PowerShell imaging module. Requires a Rust toolchain.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host "Generating Patchwork icon and wordmark assets from assets\brandmark\ ..."
& cargo run --quiet --example mkicon
if ($LASTEXITCODE -ne 0) {
    throw "cargo run --example mkicon failed with exit code $LASTEXITCODE"
}

$expected = @('assets\logo-mark.png', 'assets\icon-256.png', 'assets\icon.ico', 'assets\wordmark-light.png', 'assets\wordmark-dark.png')
foreach ($file in $expected) {
    $path = Join-Path $root $file
    if (-not (Test-Path $path)) {
        throw "Expected asset was not created: $file"
    }
    $info = Get-Item $path
    Write-Host ("  {0}  ({1:N0} bytes)" -f $file, $info.Length)
}
Write-Host "Icon assets are up to date."

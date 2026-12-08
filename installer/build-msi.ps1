#!/usr/bin/env pwsh
# Build BANU-MUSIC.msi — a real Windows installer for the desktop app.
#
#   pwsh installer/build-msi.ps1 -PayloadDir dist/BANU-MUSIC-windows -Version 0.3.0
#
# WiX v3 (candle/light) comes from the .NET global tool manifest, so the build
# is the same on a GitHub runner as on a laptop. The MSI carries banu.exe, the
# catalog and the demo audio, and installs the WebView2 runtime when missing
# (see install-webview2.js).
[CmdletBinding()]
param(
    [string]$PayloadDir = "dist/BANU-MUSIC-windows",
    [string]$Version = "0.3.0",
    [string]$Out = "dist/BANU-MUSIC.msi"
)

$ErrorActionPreference = "Stop"

# MSI requires "x.x.x[.x]" with integers 0..65534 — reject anything else early
# with a clear message instead of letting candle fail on a cryptic CNDL0108.
if ($Version -notmatch '^\d+(\.\d+){1,3}$') {
    throw "Version '$Version' is not a valid MSI version (expected x.x.x, e.g. 0.3.0)"
}
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repo = Split-Path -Parent $here

if (-not (Test-Path (Join-Path $PayloadDir "banu.exe"))) {
    throw "payload missing: $PayloadDir\banu.exe (run the release build first)"
}
foreach ($needed in @("data\catalog.json", "data\genre_demo.json", "media\demo\demo01.wav")) {
    if (-not (Test-Path (Join-Path $PayloadDir $needed))) {
        throw "payload missing: $PayloadDir\$needed"
    }
}

# WiX v3 (candle/light) must be on PATH. Note: the "wix" dotnet tool is WiX v4+
# and ships a single `wix.exe`, *not* candle/light — it cannot build this file.
$missing = @()
foreach ($exe in @("candle.exe", "light.exe")) {
    if (-not (Get-Command $exe -ErrorAction SilentlyContinue)) { $missing += $exe }
}
if ($missing.Count -gt 0) {
    $dirs = ($env:PATH -split ';' | Where-Object { $_ -match 'wix' }) -join "`n  "
    # Exit 2 = "toolchain incomplete", as distinct from a .wxs error (candle fails with 10+).
    Write-Host "TOOLCHAIN INCOMPLETE: missing $($missing -join ', ')"
    Write-Host "WiX-ish dirs on PATH:`n  $dirs"
    Write-Host "candidate paths:"
    foreach ($p in @("$env:ProgramFiles(x86)\WiX Toolset v3.14\bin", "$env:ProgramFiles\WiX Toolset v3.14\bin",
                     "$env:WIX\bin", "$env:USERPROFILE\.dotnet\tools")) {
        Write-Host "  $p -> exists=$(Test-Path $p)"
    }
    exit 2
}

$wixobj = Join-Path $env:TEMP "banu.wixobj"
$wixpdb = Join-Path $env:TEMP "banu.wixpdb"
New-Item -ItemType Directory -Force (Split-Path -Parent $Out) | Out-Null

Write-Host "candle: $Version -> $PayloadDir"
# -ext on *candle* as well: extension elements (util:CloseApplication) are
# resolved at compile time; passing it only to light is the classic CNDL0200.
& candle.exe -nologo `
    -ext WixUtilExtension `
    -dVersion="$Version" `
    -dPayloadDir="$PayloadDir" `
    -dScriptDir="$here" `
    -out "$wixobj" `
    (Join-Path $here "banu.wxs")
if ($LASTEXITCODE -ne 0) { throw "candle failed ($LASTEXITCODE)" }

Write-Host "light: -> $Out"
& light.exe -nologo `
    -ext WixUtilExtension `
    -cultures:en-us `
    -out "$Out" `
    -pdbout "$wixpdb" `
    "$wixobj"
if ($LASTEXITCODE -ne 0) { throw "light failed ($LASTEXITCODE)" }

$size = [math]::Round((Get-Item $Out).Length / 1MB, 1)
$sha = (Get-FileHash $Out -Algorithm SHA256).Hash.ToLower()
Write-Host ""
Write-Host "OK  $Out  ($size MB)"
Write-Host "sha256 $sha"

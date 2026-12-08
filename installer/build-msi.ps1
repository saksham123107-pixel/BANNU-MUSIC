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

# WiX v3 via dotnet tool (no chocolatey, no machine-wide install needed).
if (-not (Get-Command candle.exe -ErrorAction SilentlyContinue)) {
    dotnet tool install --global wix --version 3.14.1 2>$null | Out-Null
    $toolPath = Join-Path $env:USERPROFILE ".dotnet\tools"
    $env:PATH = "$toolPath;$env:PATH"
}
foreach ($exe in @("candle.exe", "light.exe")) {
    if (-not (Get-Command $exe -ErrorAction SilentlyContinue)) {
        throw "$exe not found. Install WiX v3: dotnet tool install --global wix --version 3.14.1"
    }
}

$wixobj = Join-Path $env:TEMP "banu.wixobj"
$wixpdb = Join-Path $env:TEMP "banu.wixpdb"
New-Item -ItemType Directory -Force (Split-Path -Parent $Out) | Out-Null

Write-Host "candle: $Version -> $PayloadDir"
& candle.exe -nologo `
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

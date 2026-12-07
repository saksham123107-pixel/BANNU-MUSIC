# BANU MUSIC — Windows launcher.
#
#   powershell -ExecutionPolicy Bypass -File scripts\serve-windows.ps1
#
# Starts the Rust engine on this PC and opens the player window (Edge or
# Chrome in app mode: no tabs, no address bar — it looks and feels native).
param(
    [int]$Port = 8080,
    [switch]$BrowserMode
)

$root = Split-Path -Parent $PSScriptRoot
Push-Location $root

$exe = Join-Path $root "target\release\banu-server.exe"
if (-not (Test-Path $exe)) {
    Write-Host "Building the engine (first run only)…" -ForegroundColor Cyan
    cargo build --release -p banu-server
    if ($LASTEXITCODE -ne 0) { Write-Error "build failed"; exit 1 }
}

Write-Host "Starting BANU MUSIC on http://127.0.0.1:$Port" -ForegroundColor Green
$server = Start-Process -FilePath $exe -ArgumentList "--port", "$Port", "--root", "$root" -PassThru -NoNewWindow

# Wait for /api/health, then open the window.
for ($i = 0; $i -lt 60; $i++) {
    try {
        Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$Port/api/health" -TimeoutSec 1 | Out-Null
        break
    } catch { Start-Sleep -Milliseconds 250 }
}

$url = "http://127.0.0.1:$Port/web/"
if ($BrowserMode) {
    Start-Process $url
} else {
    $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
    $chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
    if (Test-Path $edge) {
        Start-Process $edge -ArgumentList "--app=$url", "--window-size=1280,820"
    } elseif (Test-Path $chrome) {
        Start-Process $chrome -ArgumentList "--app=$url", "--window-size=1280,820"
    } else {
        Start-Process $url
    }
}

Write-Host "Press Enter to stop the engine." -ForegroundColor Yellow
Read-Host | Out-Null
Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
Pop-Location

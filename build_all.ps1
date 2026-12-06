# Native Rust build for GTA6Launcher.exe and GTA6Launcher_Setup.exe (zero PyInstaller!)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$nativeDir = Join-Path $root 'native'
$distDir = Join-Path $root 'dist'
$payload = Join-Path $root 'payload.zip'

Set-Location $root
New-Item -ItemType Directory -Force $distDir | Out-Null

Stop-Process -Name 'GTA6Launcher', 'GTA6Launcher_Setup' -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

# Ensure payload.zip exists as placeholder before building GTA6Launcher (required by include_bytes! in setup_main.rs)
if (-not (Test-Path $payload)) {
    Compress-Archive -Path (Join-Path $root 'assets\icon.ico') -DestinationPath $payload -Force
}

Write-Host "=== [1/3] Compiling native Rust GTA6Launcher.exe ===" -ForegroundColor Cyan
Push-Location $nativeDir
cargo build --release --bin GTA6Launcher
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "Failed to build GTA6Launcher.exe" }
Pop-Location

Copy-Item (Join-Path $nativeDir 'target\release\GTA6Launcher.exe') (Join-Path $distDir 'GTA6Launcher.exe') -Force

Write-Host "=== [2/3] Packing payload.zip ===" -ForegroundColor Cyan
if (Test-Path $payload) { Remove-Item $payload -Force }
Compress-Archive -Path @(
    (Join-Path $distDir 'GTA6Launcher.exe'),
    (Join-Path $root 'assets\icon.ico')
) -DestinationPath $payload -CompressionLevel Optimal -Force

Write-Host "=== [3/3] Compiling native Rust GTA6Launcher_Setup.exe ===" -ForegroundColor Cyan
Push-Location $nativeDir
cargo build --release --bin GTA6Launcher_Setup
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "Failed to build GTA6Launcher_Setup.exe" }
Pop-Location

Copy-Item (Join-Path $nativeDir 'target\release\GTA6Launcher_Setup.exe') (Join-Path $distDir 'GTA6Launcher_Setup.exe') -Force

Write-Host ""
Write-Host "DONE (Native Rust)!" -ForegroundColor Green
Get-ChildItem "$distDir\*.exe" | Select-Object Name, @{N='SizeMB';E={[math]::Round($_.Length/1MB, 2)}}, LastWriteTime

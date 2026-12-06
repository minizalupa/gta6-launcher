# Сборка GTA6Launcher.exe и установщика GTA6Launcher_Setup.exe
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root

Stop-Process -Name 'GTA6Launcher', 'GTA6Launcher_Setup' -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

$excludes = @(
    '--exclude-module', 'PyQt5',
    '--exclude-module', 'PyQt6',
    '--exclude-module', 'PySide2',
    '--exclude-module', 'PySide6',
    '--exclude-module', 'qtpy',
    '--exclude-module', 'gi',
    '--exclude-module', 'gtk',
    '--exclude-module', 'wx',
    '--exclude-module', 'tkinter',
    '--exclude-module', 'matplotlib',
    '--exclude-module', 'numpy',
    '--exclude-module', 'scipy',
    '--exclude-module', 'pandas',
    '--exclude-module', 'PIL'
)

Write-Host "=== [1/3] Сборка GTA6Launcher.exe ===" -ForegroundColor Cyan
pyinstaller --noconfirm --clean --onefile --windowed `
    --name "GTA6Launcher" `
    --icon "$root\assets\icon.ico" `
    --add-data "$root\ui\index.html;ui" `
    --add-data "$root\assets\hero.jpg;assets" `
    --add-data "$root\assets\icon.png;assets" `
    --add-data "$root\assets\icon.ico;assets" `
    --hidden-import "pypresence" `
    @excludes `
    "$root\launcher.py"

if ($LASTEXITCODE -ne 0) { throw "Ошибка сборки GTA6Launcher.exe" }

Write-Host "=== [2/3] Упаковка payload.zip для инсталлера ===" -ForegroundColor Cyan
$payload = Join-Path $root 'payload.zip'
if (Test-Path $payload) { Remove-Item $payload -Force }
Compress-Archive -Path @(
    (Join-Path $root 'dist\GTA6Launcher.exe'),
    (Join-Path $root 'assets\icon.ico')
) -DestinationPath $payload -Force

Write-Host "=== [3/3] Сборка установщика GTA6Launcher_Setup.exe ===" -ForegroundColor Cyan
pyinstaller --noconfirm --clean --onefile --windowed `
    --name "GTA6Launcher_Setup" `
    --icon "$root\assets\icon.ico" `
    --add-data "$root\ui\installer.html;ui" `
    --add-data "$root\assets\hero.jpg;assets" `
    --add-data "$root\assets\icon.png;assets" `
    --add-data "$root\assets\icon.ico;assets" `
    --add-data "$payload;." `
    @excludes `
    "$root\installer.py"

if ($LASTEXITCODE -ne 0) { throw "Ошибка сборки GTA6Launcher_Setup.exe" }

Write-Host ""
Write-Host "ГОТОВО!" -ForegroundColor Green
Get-ChildItem "$root\dist\*.exe" | Select-Object Name, @{N='SizeMB';E={[math]::Round($_.Length/1MB, 2)}}, LastWriteTime

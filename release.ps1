# Автоматический выпуск новой версии на GitHub Releases
# Пример: .\release.ps1 -Version "1.0.1" -Notes "Улучшен интерфейс и FPS"
param(
    [Parameter(Mandatory=$true)][string]$Version,
    [string]$Notes = "Обновление GTA VI Launcher"
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root

$verClean = $Version.TrimStart('v', 'V')
$tag = "v$verClean"

Write-Host "=== Обновляю version.py -> $verClean ===" -ForegroundColor Cyan
$verFile = Join-Path $root 'version.py'
(Get-Content $verFile -Raw) -replace 'APP_VERSION\s*=\s*"[^"]*"', "APP_VERSION = `"$verClean`"" |
    Set-Content -Path $verFile -Encoding UTF8 -NoNewline

Write-Host "=== Пересобираю лаунчер и установщик ===" -ForegroundColor Cyan
& (Join-Path $root 'build_all.ps1')

Write-Host "=== Коммит и пуш в GitHub ===" -ForegroundColor Cyan
git add -A
git commit -m "Release $tag"
git push origin main

Write-Host "=== Публикация Release $tag ===" -ForegroundColor Cyan
gh release create $tag `
    (Join-Path $root 'dist\GTA6Launcher_Setup.exe') `
    (Join-Path $root 'dist\GTA6Launcher.exe') `
    --title "GTA VI Launcher $tag" `
    --notes $Notes

Write-Host "Релиз $tag опубликован!" -ForegroundColor Green

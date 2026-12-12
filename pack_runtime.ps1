# Packs clean patched NVIDIA Larp Runtime into dist\LarpRuntime_NVIDIA.zip
# Strictly excludes data/ (saves), cache/, logs/, *.bak*, and game-dir.txt
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$src = 'C:\GTA6_Emu\larp-runtime\x\Larp'
$stage = Join-Path $root 'build\runtime_stage'
$outZip = Join-Path $root 'dist\LarpRuntime_NVIDIA.zip'

if (-not (Test-Path (Join-Path $src 'bin\larp.exe'))) {
    throw "Patched larp.exe not found at $src\bin\larp.exe"
}

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $stage 'bin') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $root 'dist') | Out-Null

# Clean runtime files only
$binFiles = @('larp.exe', 'icon.ico', 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')
foreach ($f in $binFiles) {
    $p = Join-Path $src "bin\$f"
    if (Test-Path $p) { Copy-Item $p (Join-Path $stage "bin\$f") -Force }
}

$binDirs = @('D3D12', 'dlss', 'fsr', 'xess', 'shader-replace')
foreach ($d in $binDirs) {
    $p = Join-Path $src "bin\$d"
    if (Test-Path $p) { Copy-Item $p (Join-Path $stage "bin\$d") -Recurse -Force }
}

$rootFiles = @('options.ini', 'controls.example.ini', 'BUILD.txt')
foreach ($f in $rootFiles) {
    $p = Join-Path $src $f
    if (Test-Path $p) { Copy-Item $p (Join-Path $stage $f) -Force }
}

if (Test-Path $outZip) { Remove-Item $outZip -Force }
Write-Host "Compressing LarpRuntime_NVIDIA.zip..." -ForegroundColor Cyan
Compress-Archive -Path "$stage\*" -DestinationPath $outZip -CompressionLevel Optimal -Force
Remove-Item $stage -Recurse -Force

$sz = [math]::Round((Get-Item $outZip).Length / 1MB, 2)
Write-Host "PACKED: $outZip ($sz MB)" -ForegroundColor Green

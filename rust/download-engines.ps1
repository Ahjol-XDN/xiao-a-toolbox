# download-engines.ps1 — 下载 FFmpeg / Pandoc 引擎到 src-tauri/resources/engines
# 用法: .\download-engines.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$engines = Join-Path $root "src-tauri\resources\engines"
$tmp = Join-Path $env:TEMP "xiaoa-engines-dl"

Write-Host "=== 下载转换引擎 ===" -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $engines, $tmp | Out-Null

Add-Type -AssemblyName System.IO.Compression.FileSystem

function Get-FirstDir($path) {
    $d = Get-ChildItem $path -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($d) { return $d.FullName }
    return $null
}

# ── FFmpeg ──
$ffDir = Join-Path $engines "ffmpeg\bin"
if (Test-Path (Join-Path $ffDir "ffmpeg.exe")) {
    Write-Host "[1/2] FFmpeg 已存在，跳过" -ForegroundColor Gray
} else {
    Write-Host "[1/2] 下载 FFmpeg..." -ForegroundColor Gray
    $zip = Join-Path $tmp "ffmpeg.zip"
    Invoke-WebRequest -Uri "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip" -OutFile $zip -UseBasicParsing
    Write-Host "  解压中..." -ForegroundColor Gray
    $extractDir = Join-Path $tmp "ffmpeg-x"
    if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $extractDir)
    # 兼容不同 zip 布局：优先顶层目录下的 bin，否则递归查找
    $binDir = $null
    $top = Get-FirstDir $extractDir
    if ($top -and (Test-Path (Join-Path $top "bin\ffmpeg.exe"))) {
        $binDir = Join-Path $top "bin"
    } else {
        $binDir = (Get-ChildItem $extractDir -Recurse -Filter "ffmpeg.exe" -ErrorAction SilentlyContinue | Select-Object -First 1).DirectoryName
    }
    if (-not $binDir) { throw "解压后未找到 ffmpeg.exe" }
    New-Item -ItemType Directory -Force -Path $ffDir | Out-Null
    Copy-Item (Join-Path $binDir "ffmpeg.exe") $ffDir -Force
    Copy-Item (Join-Path $binDir "ffprobe.exe") $ffDir -Force
    Write-Host "  [OK] FFmpeg 就绪 ($binDir)" -ForegroundColor Green
}

# ── Pandoc ──
$pandocDir = Join-Path $engines "pandoc"
if (Test-Path (Join-Path $pandocDir "pandoc.exe")) {
    Write-Host "[2/2] Pandoc 已存在，跳过" -ForegroundColor Gray
} else {
    Write-Host "[2/2] 下载 Pandoc..." -ForegroundColor Gray
    $zip = Join-Path $tmp "pandoc.zip"
    Invoke-WebRequest -Uri "https://github.com/jgm/pandoc/releases/download/3.2.1/pandoc-3.2.1-windows-x86_64.zip" -OutFile $zip -UseBasicParsing
    Write-Host "  解压中..." -ForegroundColor Gray
    $extractDir = Join-Path $tmp "pandoc-x"
    if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $extractDir)
    $pdExe = (Get-ChildItem $extractDir -Recurse -Filter "pandoc.exe" -ErrorAction SilentlyContinue | Select-Object -First 1).FullName
    if (-not $pdExe) { throw "解压后未找到 pandoc.exe" }
    New-Item -ItemType Directory -Force -Path $pandocDir | Out-Null
    Copy-Item $pdExe $pandocDir -Force
    Write-Host "  [OK] Pandoc 就绪" -ForegroundColor Green
}

Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "`n=== 引擎下载完成 ===" -ForegroundColor Cyan
Write-Host "位置: $engines" -ForegroundColor Gray
Get-ChildItem $engines -Recurse -File | ForEach-Object { Write-Host "  $($_.FullName.Substring($engines.Length + 1))  ($([math]::Round($_.Length/1MB,1)) MB)" -ForegroundColor Gray }

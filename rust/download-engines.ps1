# download-engines.ps1 — 下载 FFmpeg / Pandoc 引擎到 src-tauri/resources/engines
# 用法: .\download-engines.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$engines = Join-Path $root "src-tauri\resources\engines"
$tmp = Join-Path $env:TEMP "xiaoa-engines-dl"

Write-Host "=== 下载转换引擎 ===" -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $engines, $tmp | Out-Null

Add-Type -AssemblyName System.IO.Compression.FileSystem

# ── FFmpeg ──
$ffDir = Join-Path $engines "ffmpeg\bin"
if (Test-Path (Join-Path $ffDir "ffmpeg.exe")) {
    Write-Host "[1/2] FFmpeg 已存在，跳过" -ForegroundColor Gray
} else {
    Write-Host "[1/2] 下载 FFmpeg..." -ForegroundColor Gray
    $zip = Join-Path $tmp "ffmpeg.zip"
    Invoke-WebRequest -Uri "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip" -OutFile $zip -UseBasicParsing
    Write-Host "  解压中..." -ForegroundColor Gray
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, Join-Path $tmp "ffmpeg-x")
    $extracted = Get-ChildItem (Join-Path $tmp "ffmpeg-x") -Directory | Select-Object -First 1
    New-Item -ItemType Directory -Force -Path $ffDir | Out-Null
    Copy-Item (Join-Path $extracted.FullName "bin\ffmpeg.exe") $ffDir -Force
    Copy-Item (Join-Path $extracted.FullName "bin\ffprobe.exe") $ffDir -Force
    Write-Host "  [OK] FFmpeg 就绪" -ForegroundColor Green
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
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, Join-Path $tmp "pandoc-x")
    $extracted = Get-ChildItem (Join-Path $tmp "pandoc-x") -Directory | Select-Object -First 1
    New-Item -ItemType Directory -Force -Path $pandocDir | Out-Null
    Copy-Item (Join-Path $extracted.FullName "pandoc.exe") $pandocDir -Force
    Write-Host "  [OK] Pandoc 就绪" -ForegroundColor Green
}

Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "`n=== 引擎下载完成 ===" -ForegroundColor Cyan
Write-Host "位置: $engines" -ForegroundColor Gray

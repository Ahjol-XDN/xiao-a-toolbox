# download-engines.ps1 — 下载 FFmpeg / Pandoc 引擎到 src-tauri/resources/engines
# 用法: .\download-engines.ps1
#
# FFmpeg 走 npmmirror CDN（国内速度快）；脚本会自动回退 GitHub 直连。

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

# ── FFmpeg（npmmirror CDN，失败回退 GitHub）──
$ffDir = Join-Path $engines "ffmpeg\bin"
if (Test-Path (Join-Path $ffDir "ffmpeg.exe")) {
    Write-Host "[1/2] FFmpeg 已存在，跳过" -ForegroundColor Gray
} else {
    Write-Host "[1/2] 下载 FFmpeg (npmmirror CDN)..." -ForegroundColor Gray
    $ffOk = $false
    foreach ($pair in @(
        @("https://registry.npmmirror.com/-/binary/ffmpeg-static/b6.1.1/ffmpeg-win32-x64.gz",
          "https://registry.npmmirror.com/-/binary/ffmpeg-static/b6.1.1/ffprobe-win32-x64.gz"),
        @("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip", $null)
    )) {
        try {
            if ($pair[1] -eq $null) {
                # GitHub zip 布局
                $zip = Join-Path $tmp "ffmpeg.zip"
                Invoke-WebRequest -Uri $pair[0] -OutFile $zip -UseBasicParsing -TimeoutSec 600
                $extractDir = Join-Path $tmp "ffmpeg-x"
                if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
                [IO.Compression.ZipFile]::ExtractToDirectory($zip, $extractDir)
                $top = Get-FirstDir $extractDir
                $binDir = if ($top -and (Test-Path (Join-Path $top "bin\ffmpeg.exe"))) {
                    Join-Path $top "bin"
                } else {
                    (Get-ChildItem $extractDir -Recurse -Filter "ffmpeg.exe" -ErrorAction SilentlyContinue |
                        Select-Object -First 1).DirectoryName
                }
                New-Item -ItemType Directory -Force -Path $ffDir | Out-Null
                Copy-Item (Join-Path $binDir "ffmpeg.exe") $ffDir -Force
                Copy-Item (Join-Path $binDir "ffprobe.exe") $ffDir -Force
            } else {
                # npmmirror gz 布局
                $ffGz = Join-Path $tmp "ffmpeg.gz"
                $fpGz = Join-Path $tmp "ffprobe.gz"
                Invoke-WebRequest -Uri $pair[0] -OutFile $ffGz -UseBasicParsing -TimeoutSec 600
                Invoke-WebRequest -Uri $pair[1] -OutFile $fpGz -UseBasicParsing -TimeoutSec 600
                New-Item -ItemType Directory -Force -Path $ffDir | Out-Null
                foreach ($g in @(@($ffGz, "ffmpeg.exe"), @($fpGz, "ffprobe.exe"))) {
                    $fs = [IO.File]::OpenRead($g[0])
                    $gz = New-Object IO.Compression.GzipStream($fs, [IO.Compression.CompressionMode]::Decompress)
                    $out = [IO.File]::Create((Join-Path $ffDir $g[1]))
                    $gz.CopyTo($out)
                    $out.Close(); $gz.Close(); $fs.Close()
                }
            }
            $ffOk = $true
            Write-Host "  [OK] FFmpeg 就绪" -ForegroundColor Green
            break
        } catch {
            Write-Host "  源失败 ($($pair[0].Substring(0,40))...)，尝试下一个" -ForegroundColor Yellow
        }
    }
    if (-not $ffOk) { throw "FFmpeg 下载全部失败" }
}

# ── Pandoc（GitHub 直连）──
$pandocDir = Join-Path $engines "pandoc"
if (Test-Path (Join-Path $pandocDir "pandoc.exe")) {
    Write-Host "[2/2] Pandoc 已存在，跳过" -ForegroundColor Gray
} else {
    Write-Host "[2/2] 下载 Pandoc..." -ForegroundColor Gray
    $zip = Join-Path $tmp "pandoc.zip"
    Invoke-WebRequest -Uri "https://github.com/jgm/pandoc/releases/download/3.2.1/pandoc-3.2.1-windows-x86_64.zip" -OutFile $zip -UseBasicParsing -TimeoutSec 600
    Write-Host "  解压中..." -ForegroundColor Gray
    $extractDir = Join-Path $tmp "pandoc-x"
    if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $extractDir)
    $pdExe = (Get-ChildItem $extractDir -Recurse -Filter "pandoc.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1).FullName
    if (-not $pdExe) { throw "解压后未找到 pandoc.exe" }
    New-Item -ItemType Directory -Force -Path $pandocDir | Out-Null
    Copy-Item $pdExe $pandocDir -Force
    Write-Host "  [OK] Pandoc 就绪" -ForegroundColor Green
}

Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "`n=== 引擎下载完成 ===" -ForegroundColor Cyan
Write-Host "位置: $engines" -ForegroundColor Gray
Get-ChildItem $engines -Recurse -File | ForEach-Object {
    Write-Host "  $($_.FullName.Substring($engines.Length + 1))  ($([math]::Round($_.Length/1MB,1)) MB)" -ForegroundColor Gray
}

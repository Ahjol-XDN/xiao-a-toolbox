# build-portable.ps1 — 小A工具箱 RS (Tauri 2) 便携版打包脚本
# 用法: .\build-portable.ps1 [-Slim] [-Clean]

param(
    [switch]$Slim,     # 精简版（不含 pandoc 文档引擎）
    [switch]$Clean     # 打包前清理编译缓存
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

Write-Host "========================================" -ForegroundColor Cyan
Write-Host "   小A工具箱 RS 便携版打包 (Tauri 2)" -ForegroundColor Cyan
if ($Slim) { Write-Host "   [精简版模式]" -ForegroundColor Yellow }
Write-Host "========================================" -ForegroundColor Cyan

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# --- 1. 清理旧产物 ---
if ($Clean) {
    Write-Host "[1/6] 清理缓存..." -ForegroundColor Gray
    Remove-Item -Recurse -Force "$root\web\dist" -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force "$root\src-tauri\target" -ErrorAction SilentlyContinue
}

# --- 2. 前端构建 ---
Write-Host "[2/6] 前端构建 (Vite)..." -ForegroundColor Gray
Push-Location "$root\web"
cmd /c "npm run build:vite" 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) {
    Write-Host "[ERROR] 前端编译失败!" -ForegroundColor Red
    Pop-Location
    exit 1
}
Pop-Location

# --- 3. Rust 构建 ---
Write-Host "[3/6] Rust 构建 (release)..." -ForegroundColor Gray
Push-Location "$root\src-tauri"
$buildArgs = @("cargo", "build", "--release")
cmd /c "cargo build --release" 2>&1 | Select-Object -Last 5
if ($LASTEXITCODE -ne 0) {
    Write-Host "[ERROR] Rust 编译失败!" -ForegroundColor Red
    Pop-Location
    exit 1
}
Pop-Location

# --- 4. 组装便携目录 ---
Write-Host "[4/6] 组装便携目录..." -ForegroundColor Gray
$dist = "$root\dist\win-unpacked"
Remove-Item -Recurse -Force $dist -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $dist | Out-Null

# exe（release 产物）
$exe = Get-ChildItem "$root\src-tauri\target\release" -Filter "xiao-a-toolbox-rs.exe" | Select-Object -First 1
if (-not $exe) {
    Write-Host "[ERROR] 未找到构建产物 exe" -ForegroundColor Red
    exit 1
}
Copy-Item $exe.FullName "$dist\XiaoAToolboxRS.exe" -Force

# 依赖的 DLL（release 构建的依赖在同级目录）
Get-ChildItem "$root\src-tauri\target\release" -Filter "*.dll" | ForEach-Object {
    Copy-Item $_.FullName "$dist\$($_.Name)" -Force
}

# WebView2Loader.dll（tauri 依赖，如构建目录没有则从系统查找）
$loader = Get-ChildItem "$root\src-tauri\target\release" -Filter "WebView2Loader.dll" | Select-Object -First 1
if (-not $loader) {
    $sysLoader = Get-ChildItem "C:\Windows\System32" -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($sysLoader) { Copy-Item $sysLoader.FullName "$dist\WebView2Loader.dll" -Force }
}

# 前端静态资源
New-Item -ItemType Directory -Force -Path "$dist\web" | Out-Null
Copy-Item "$root\web\dist\*" "$dist\web" -Recurse -Force

# 引擎资源
New-Item -ItemType Directory -Force -Path "$dist\engines" | Out-Null
if (Test-Path "$root\src-tauri\resources\engines") {
    Copy-Item "$root\src-tauri\resources\engines\*" "$dist\engines" -Recurse -Force
    if ($Slim) {
        Remove-Item -Recurse -Force "$dist\engines\pandoc" -ErrorAction SilentlyContinue
        Write-Host "  - 移除 pandoc 引擎 (精简版)" -ForegroundColor Gray
    }
} else {
    Write-Host "  [WARN] engines/ 不存在，请先运行引擎下载（见 README）" -ForegroundColor Yellow
}

# --- 5. 注入图标 ---
Write-Host "[5/6] 注入应用图标..." -ForegroundColor Gray
$tmpExe = "$env:TEMP\toolbox_rs_tmp.exe"
Copy-Item "$dist\XiaoAToolboxRS.exe" $tmpExe -Force
$rcedit = Get-ChildItem "$env:LOCALAPPDATA" -Filter "rcedit-x64.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $rcedit) {
    # 兜底：直接下载 rcedit
    $rceditDir = "$env:TEMP\rcedit"
    New-Item -ItemType Directory -Force -Path $rceditDir | Out-Null
    Invoke-WebRequest -Uri "https://github.com/electron/rcedit/releases/download/v2.0.0/rcedit-x64.exe" -OutFile "$rceditDir\rcedit-x64.exe" -UseBasicParsing
    $rcedit = "$rceditDir\rcedit-x64.exe"
}
if (Test-Path $rcedit) {
    & $rcedit $tmpExe --set-icon "$root\src-tauri\icons\icon.ico" | Out-Null
    Move-Item $tmpExe "$dist\XiaoAToolboxRS.exe" -Force
    Write-Host "  [OK] 图标已注入" -ForegroundColor Green
} else {
    Remove-Item $tmpExe -Force -ErrorAction SilentlyContinue
    Write-Host "  [SKIP] rcedit 未找到" -ForegroundColor Yellow
}

# --- 6. 压缩 ---
Write-Host "[6/6] 压缩打包..." -ForegroundColor Cyan
$ver = "2.1.2"
$label = if ($Slim) { "slim" } else { "full" }
$zipName = "XiaoAToolboxRS-v${ver}-${label}-portable.zip"
$zipPath = "$root\dist\$zipName"

$sevenZip = "C:\Program Files\7-Zip\7z.exe"
if (Test-Path $sevenZip) {
    & $sevenZip a -tzip -mx9 "$zipPath" "$dist\*" | Out-Null
} else {
    Compress-Archive -Path "$dist\*" -DestinationPath $zipPath -Force
}

$zipSize = if (Test-Path $zipPath) { [math]::Round((Get-Item $zipPath).Length / 1MB, 1) } else { 0 }

Write-Host "========================================" -ForegroundColor Green
Write-Host "   打包完成!" -ForegroundColor Green
Write-Host "   文件: dist\$zipName" -ForegroundColor White
Write-Host "   大小: ${zipSize} MB" -ForegroundColor White
Write-Host "========================================" -ForegroundColor Green

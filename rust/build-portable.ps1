# build-portable.ps1 - XiaoA Toolbox RS (Tauri 2) portable build
# Usage: .\build-portable.ps1 [-Slim] [-Clean]

param(
    [switch]$Slim,     # slim build without pandoc
    [switch]$Clean     # clean before build
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

Write-Host "========================================" -ForegroundColor Cyan
Write-Host "   XiaoA Toolbox RS portable build" -ForegroundColor Cyan
if ($Slim) { Write-Host "   [slim mode]" -ForegroundColor Yellow }
Write-Host "========================================" -ForegroundColor Cyan

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# --- 1. clean ---
if ($Clean) {
    Write-Host "[1/6] Clean..." -ForegroundColor Gray
    Remove-Item -Recurse -Force "$root\web\dist" -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force "$root\src-tauri\target\release" -ErrorAction SilentlyContinue
}

# --- 2. frontend ---
Write-Host "[2/6] Frontend build (Vite)..." -ForegroundColor Gray
Push-Location "$root\web"
$ErrorActionPreference = "Continue"
cmd /c "npm run build:vite 2>&1" | Out-Null
$npmCode = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($npmCode -ne 0) {
    Write-Host "[ERROR] frontend build failed" -ForegroundColor Red
    Pop-Location
    exit 1
}
Pop-Location

# --- 3. rust ---
Write-Host "[3/6] Rust build (release)..." -ForegroundColor Gray
Push-Location "$root\src-tauri"
$ErrorActionPreference = "Continue"
cmd /c "cargo build --release 2>&1" | Select-Object -Last 3 | ForEach-Object { Write-Host "   $_" -ForegroundColor DarkGray }
$cargoCode = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($cargoCode -ne 0) {
    Write-Host "[ERROR] rust build failed" -ForegroundColor Red
    Pop-Location
    exit 1
}
Pop-Location

# --- 4. assemble ---
Write-Host "[4/6] Assemble portable dir..." -ForegroundColor Gray
$dist = "$root\dist\win-unpacked"
Remove-Item -Recurse -Force $dist -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $dist | Out-Null

$exe = Get-ChildItem "$root\src-tauri\target\release" -Filter "xiao-a-toolbox-rs.exe" | Select-Object -First 1
if (-not $exe) {
    Write-Host "[ERROR] exe not found" -ForegroundColor Red
    exit 1
}
Copy-Item $exe.FullName "$dist\XiaoAToolboxRS.exe" -Force

Get-ChildItem "$root\src-tauri\target\release" -Filter "*.dll" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName "$dist\$($_.Name)" -Force
}
$loader = Get-ChildItem "$root\src-tauri\target\release" -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $loader) {
    $sysLoader = Get-ChildItem "C:\Windows\System32" -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($sysLoader) { Copy-Item $sysLoader.FullName "$dist\WebView2Loader.dll" -Force }
}

# engines next to exe
New-Item -ItemType Directory -Force -Path "$dist\engines" | Out-Null
if (Test-Path "$root\src-tauri\resources\engines") {
    Copy-Item "$root\src-tauri\resources\engines\*" "$dist\engines" -Recurse -Force
    if ($Slim) {
        Remove-Item -Recurse -Force "$dist\engines\pandoc" -ErrorAction SilentlyContinue
        Write-Host "  - removed pandoc (slim)" -ForegroundColor Gray
    }
} else {
    Write-Host "  [WARN] engines missing, run download-engines.ps1 first" -ForegroundColor Yellow
}

# --- 5. icon ---
Write-Host "[5/6] Inject icon..." -ForegroundColor Gray
$tmpExe = "$env:TEMP\toolbox_rs_tmp.exe"
Copy-Item "$dist\XiaoAToolboxRS.exe" $tmpExe -Force
$rcedit = Get-ChildItem "$env:LOCALAPPDATA" -Filter "rcedit-x64.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $rcedit) {
    $rceditDir = "$env:TEMP\rcedit"
    New-Item -ItemType Directory -Force -Path $rceditDir | Out-Null
    try {
        Invoke-WebRequest -Uri "https://github.com/electron/rcedit/releases/download/v2.0.0/rcedit-x64.exe" -OutFile "$rceditDir\rcedit-x64.exe" -UseBasicParsing
        $rcedit = "$rceditDir\rcedit-x64.exe"
    } catch {
        Write-Host "  [SKIP] rcedit unavailable" -ForegroundColor Yellow
    }
}
if ($rcedit -and (Test-Path $rcedit)) {
    & $rcedit $tmpExe --set-icon "$root\src-tauri\icons\icon.ico" | Out-Null
    Move-Item $tmpExe "$dist\XiaoAToolboxRS.exe" -Force
    Write-Host "  [OK] icon injected" -ForegroundColor Green
} else {
    Remove-Item $tmpExe -Force -ErrorAction SilentlyContinue
}

# --- 6. zip ---
Write-Host "[6/6] Compress..." -ForegroundColor Cyan
$ver = "2.1.2"
$label = if ($Slim) { "slim" } else { "full" }
$zipName = "XiaoAToolboxRS-v${ver}-${label}-portable.zip"
$zipPath = "$root\dist\$zipName"
Remove-Item $zipPath -Force -ErrorAction SilentlyContinue

$sevenZip = "C:\Program Files\7-Zip\7z.exe"
if (Test-Path $sevenZip) {
    & $sevenZip a -tzip -mx9 "$zipPath" "$dist\*" | Out-Null
} else {
    Compress-Archive -Path "$dist\*" -DestinationPath $zipPath -Force
}

$zipSize = if (Test-Path $zipPath) { [math]::Round((Get-Item $zipPath).Length / 1MB, 1) } else { 0 }

Write-Host "========================================" -ForegroundColor Green
Write-Host "   Build complete!" -ForegroundColor Green
Write-Host "   File: dist\$zipName" -ForegroundColor White
Write-Host "   Size: ${zipSize} MB" -ForegroundColor White
Write-Host "========================================" -ForegroundColor Green

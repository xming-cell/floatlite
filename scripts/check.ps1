param(
    [switch]$SkipInstall,
    [switch]$FrontendOnly,
    [switch]$RustOnly,
    [switch]$Fast
)

$ErrorActionPreference = 'Continue'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

if ($FrontendOnly -and $RustOnly) {
    Write-Host 'ERROR: -FrontendOnly 与 -RustOnly 不能同时使用' -ForegroundColor Red
    exit 2
}

$failed = $false
function Invoke-Step {
    param([string]$Name, [scriptblock]$Action)
    Write-Host "== $Name" -ForegroundColor Cyan
    & $Action *>&1 | ForEach-Object { Write-Host "$_" }
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED: $Name (exit $LASTEXITCODE)" -ForegroundColor Red
        $script:failed = $true
    }
}

$runFrontend = -not $RustOnly
$runRust = -not $FrontendOnly

if ($runFrontend) {
    if (-not $SkipInstall) {
        Invoke-Step '前端依赖（frozen lockfile）' { pnpm --dir frontend install --frozen-lockfile }
    }
    Invoke-Step '前端类型检查' { pnpm --dir frontend typecheck }
    if (-not $Fast) {
        Invoke-Step '前端构建（单文件 HTML）' { pnpm --dir frontend build }
    }
}

if ($runRust) {
    if (-not (Test-Path 'frontend\dist\index.html')) {
        Write-Host 'FAILED: 缺少 frontend\dist\index.html（build.rs / include_str! 需要它）' -ForegroundColor Red
        Write-Host '请先运行：pnpm --dir frontend build' -ForegroundColor Red
        exit 1
    }
    Invoke-Step 'Rust 格式' { cargo fmt --check }
    Invoke-Step 'Rust clippy' { cargo clippy --all-targets -- -D warnings }
    Invoke-Step 'Rust 测试' { cargo test }
    if (-not $Fast) {
        Invoke-Step 'Rust release 构建' { cargo build --release }
    }
}

if ($failed) {
    Write-Host 'CHECK FAILED' -ForegroundColor Red
    exit 1
}
if ($Fast) {
    Write-Host 'FAST OK' -ForegroundColor Green
} elseif ($FrontendOnly) {
    Write-Host 'FRONTEND OK' -ForegroundColor Green
} elseif ($RustOnly) {
    Write-Host 'RUST OK' -ForegroundColor Green
} else {
    Write-Host 'CHECK OK' -ForegroundColor Green
}
exit 0
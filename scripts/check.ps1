$ErrorActionPreference = 'Continue'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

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

Invoke-Step '前端依赖（frozen lockfile）' { pnpm --dir frontend install --frozen-lockfile }
Invoke-Step '前端类型检查' { pnpm --dir frontend typecheck }
Invoke-Step '前端构建（单文件 HTML）' { pnpm --dir frontend build }
Invoke-Step 'Rust 格式' { cargo fmt --check }
Invoke-Step 'Rust clippy' { cargo clippy --all-targets -- -D warnings }
Invoke-Step 'Rust 测试' { cargo test }
Invoke-Step 'Rust release 构建' { cargo build --release }

if ($failed) {
    Write-Host 'CHECK FAILED' -ForegroundColor Red
    exit 1
}
Write-Host 'CHECK OK' -ForegroundColor Green
exit 0

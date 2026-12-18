#requires -Version 5.1
<#
.SYNOPSIS
  用真实 AI 配置启动隔离数据目录的 FloatLite 测试实例。
.DESCRIPTION
  复制真实 config.json（不含密钥）到临时数据目录，仅对本次启动的进程覆盖 LOCALAPPDATA。
  密钥仍由应用从 Windows 凭据管理器读取；脚本不读取、不复制、不打印密钥。
  启动前要求没有正在运行的 floatlite 进程（单实例互斥）。
#>
param(
    [string]$TestRoot = (Join-Path $env:TEMP 'FloatLite-test'),
    [string]$ExePath = '',
    [string]$ExtraArgs = '',
    [switch]$Keep,
    [switch]$NoLaunch
)
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent $PSScriptRoot
$realConfig = Join-Path $env:LOCALAPPDATA 'FloatLite\config.json'
if (-not (Test-Path -LiteralPath $realConfig)) {
    throw "未找到真实配置：$realConfig（先在应用配置页保存过 AI 配置）"
}
if (-not $ExePath) {
    $ExePath = Join-Path $repo 'target\release\floatlite.exe'
}
if (-not (Test-Path -LiteralPath $ExePath)) {
    throw "未找到 release 可执行文件：$ExePath（先运行 scripts\check.ps1 或 cargo build --release）"
}

$running = @(Get-Process -Name floatlite -ErrorAction SilentlyContinue)
if (-not $NoLaunch -and $running.Count -gt 0) {
    $ids = ($running | ForEach-Object { $_.Id }) -join ', '
    throw "已有 floatlite 进程在运行（PID: $ids）。请先从托盘退出 FloatLite 或停止 dev 实例后再启动隔离测试。"
}

$testData = Join-Path $TestRoot 'FloatLite'
if (-not $Keep -and (Test-Path -LiteralPath $testData)) {
    Remove-Item -LiteralPath $testData -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $testData | Out-Null
Copy-Item -LiteralPath $realConfig -Destination (Join-Path $testData 'config.json') -Force

$cfg = Get-Content -LiteralPath $realConfig -Raw -Encoding UTF8 | ConvertFrom-Json
Write-Host "真实配置已复制到隔离目录（不含密钥）: base_url=$($cfg.base_url) model=$($cfg.model)"
Write-Host "测试数据目录: $testData"
Write-Host "测试日志: $(Join-Path $testData 'logs\floatlite.log')"
Write-Host "测试历史: $(Join-Path $testData 'history')"

if ($NoLaunch) {
    Write-Host 'NoLaunch: 已准备测试目录，未启动应用。'
    return
}

$oldLocalAppData = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = $TestRoot
    if ($ExtraArgs) {
        $proc = Start-Process -FilePath $ExePath -ArgumentList $ExtraArgs -WorkingDirectory $repo -PassThru
    } else {
        $proc = Start-Process -FilePath $ExePath -WorkingDirectory $repo -PassThru
    }
} finally {
    $env:LOCALAPPDATA = $oldLocalAppData
}

Write-Host "已启动隔离测试实例: PID=$($proc.Id) exe=$ExePath"
Write-Host '注意: 不要在测试界面保存新密钥（凭据管理器条目全局唯一，会覆盖真实密钥）。'
Write-Host '停止: 托盘退出，或 Stop-Process -Name floatlite（会结束所有 floatlite 进程）。'
Write-Host "查看日志: Get-Content '$(Join-Path $testData 'logs\floatlite.log')' -Tail 20 -Encoding UTF8"

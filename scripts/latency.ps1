param(
    [int]$Iterations = 5,
    [int]$ThresholdMs = 150,
    [string]$Exe = 'target\release\floatlite.exe',
    [int]$TimeoutMs = 5000,
    [string]$WindowClass = 'FloatLiteQuick',
    [switch]$Direct,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

if (-not (Test-Path $Exe)) {
    Write-Host "找不到 $Exe，请先构建（check.ps1 或 cargo build --release）" -ForegroundColor Red
    exit 2
}
if (Get-Process -Name 'floatlite' -ErrorAction SilentlyContinue) {
    Write-Host '检测到已有 floatlite 进程在运行。latency.ps1 会启动自己的实例；请先退出已有实例。' -ForegroundColor Red
    exit 2
}

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class FloatLiteNative {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowW(string lpClassName, string lpWindowName);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostThreadMessageW(uint idThread, uint Msg, uint wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);

    [DllImport("winmm.dll")]
    public static extern uint timeBeginPeriod(uint uPeriod);

    [DllImport("winmm.dll")]
    public static extern uint timeEndPeriod(uint uPeriod);
}
"@

$WM_HOTKEY = 0x0312
$HOTKEY_ID = 1
$VK_CONTROL = 0x11
$VK_SHIFT = 0x10
$VK_SPACE = 0x20
$KEYEVENTF_KEYUP = 0x0002

[void][FloatLiteNative]::timeBeginPeriod(1)
$proc = $null
$pollSleepMs = 1

function Get-PanelVisible {
    $hwnd = [FloatLiteNative]::FindWindowW($WindowClass, [NullString]::Value)
    if ($hwnd -eq [IntPtr]::Zero) { return $false }
    return [FloatLiteNative]::IsWindowVisible($hwnd)
}

function Send-Hotkey {
    if ($Direct) {
        $ctrl = [FloatLiteNative]::FindWindowW('FloatLiteControl', 'FloatLite')
        if ($ctrl -eq [IntPtr]::Zero) { throw '找不到 FloatLiteControl 窗口' }
        $ownerPid = [uint32]0
        $tid = [FloatLiteNative]::GetWindowThreadProcessId($ctrl, [ref]$ownerPid)
        if (-not [FloatLiteNative]::PostThreadMessageW($tid, $WM_HOTKEY, [uint32]$HOTKEY_ID, [IntPtr]::Zero)) {
            throw 'PostThreadMessageW 失败'
        }
        return
    }
    [FloatLiteNative]::keybd_event($VK_CONTROL, 0, 0, [UIntPtr]::Zero)
    [FloatLiteNative]::keybd_event($VK_SHIFT, 0, 0, [UIntPtr]::Zero)
    [FloatLiteNative]::keybd_event($VK_SPACE, 0, 0, [UIntPtr]::Zero)
    [FloatLiteNative]::keybd_event($VK_SPACE, 0, $KEYEVENTF_KEYUP, [UIntPtr]::Zero)
    [FloatLiteNative]::keybd_event($VK_SHIFT, 0, $KEYEVENTF_KEYUP, [UIntPtr]::Zero)
    [FloatLiteNative]::keybd_event($VK_CONTROL, 0, $KEYEVENTF_KEYUP, [UIntPtr]::Zero)
}

$results = New-Object System.Collections.Generic.List[double]
try {
    $proc = Start-Process -FilePath (Resolve-Path $Exe) -PassThru
    $deadline = [DateTime]::UtcNow.AddMilliseconds($TimeoutMs)
    $orb = [IntPtr]::Zero
    while ([DateTime]::UtcNow -lt $deadline) {
        $orb = [FloatLiteNative]::FindWindowW('FloatLiteOrb', [NullString]::Value)
        if ($orb -ne [IntPtr]::Zero) { break }
        [System.Threading.Thread]::Sleep($pollSleepMs)
    }
    if ($orb -eq [IntPtr]::Zero) { throw "等待悬浮球窗口超时（${TimeoutMs} ms）" }
    [System.Threading.Thread]::Sleep(300)
    if (Get-PanelVisible) { throw "启动后不应当已经有面板" }
    for ($i = 0; $i -lt $Iterations; $i++) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        Send-Hotkey
        $opened = $false
        while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
            if (Get-PanelVisible) { $opened = $true; break }
            [System.Threading.Thread]::Sleep($pollSleepMs)
        }
        if (-not $opened) { throw "第 $($i + 1) 次：等待面板可见超时（${TimeoutMs} ms）" }
        $results.Add([math]::Round($sw.Elapsed.TotalMilliseconds, 1))
        Send-Hotkey
        $closed = $false
        $closeWatch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($closeWatch.ElapsedMilliseconds -lt $TimeoutMs) {
            if (-not (Get-PanelVisible)) { $closed = $true; break }
            [System.Threading.Thread]::Sleep($pollSleepMs)
        }
        if (-not $closed) { throw "第 $($i + 1) 次：等待面板关闭超时（${TimeoutMs} ms）" }
        [System.Threading.Thread]::Sleep(150)
    }
} finally {
    if ($proc -and -not $proc.HasExited) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    }
    [void][FloatLiteNative]::timeEndPeriod(1)
}

$sorted = @($results | Sort-Object)
$count = $sorted.Count
if ($count % 2 -eq 1) {
    $median = $sorted[[int](($count - 1) / 2)]
} else {
    $median = ($sorted[$count / 2 - 1] + $sorted[$count / 2]) / 2
}
$p90Index = [math]::Min($count - 1, [int][math]::Ceiling(0.9 * $count) - 1)
$p90 = $sorted[$p90Index]
$median = [math]::Round($median, 1)
$p90 = [math]::Round($p90, 1)
$pass = $median -le $ThresholdMs
$mode = if ($Direct) { "direct" } else { "hotkey" }
$report = [ordered]@{
    iterations_ms = @($results)
    first_ms = $results[0]
    median_ms = $median
    p90_ms = $p90
    threshold_ms = $ThresholdMs
    mode = $mode
    pass = $pass
}
if ($Json) {
    $report | ConvertTo-Json -Compress
} else {
    Write-Host ("mode = {0}; iterations_ms = {1}" -f $mode, (($results | ForEach-Object { $_ }) -join ", "))
    Write-Host ("first_ms = {0}; median_ms = {1}; p90_ms = {2}; threshold_ms = {3}" -f $results[0], $median, $p90, $ThresholdMs)
    if ($pass) {
        Write-Host 'LATENCY OK' -ForegroundColor Green
    } else {
        Write-Host 'LATENCY FAILED' -ForegroundColor Red
    }
}
if ($pass) { exit 0 } else { exit 1 }
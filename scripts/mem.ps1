param([string]$Name = 'floatlite')

# 汇总所有 floatlite 进程（常驻壳与 --panel 子进程）及其 msedgewebview2 后代的内存。
$roots = @(Get-Process -Name $Name -ErrorAction SilentlyContinue)
if ($roots.Count -eq 0) {
    Write-Output "$Name is not running"
    exit 1
}
$all = Get-CimInstance Win32_Process
$ids = [System.Collections.Generic.HashSet[int]]::new()
foreach ($r in $roots) { [void]$ids.Add($r.Id) }
do {
    $added = $false
    foreach ($p in $all) {
        $parent = [int]$p.ParentProcessId
        $procId = [int]$p.ProcessId
        if ($ids.Contains($parent) -and -not $ids.Contains($procId)) {
            [void]$ids.Add($procId)
            $added = $true
        }
    }
} while ($added)
$rows = foreach ($procId in $ids) { Get-Process -Id $procId -ErrorAction SilentlyContinue }
$rows | Sort-Object Id | Format-Table Id, ProcessName, @{n='WorkingSetMB';e={[math]::Round($_.WorkingSet64 / 1MB, 2)}}, @{n='PrivateMB';e={[math]::Round($_.PrivateMemorySize64 / 1MB, 2)}} -AutoSize
$ws = ($rows | Measure-Object WorkingSet64 -Sum).Sum
$priv = ($rows | Measure-Object PrivateMemorySize64 -Sum).Sum
$webviews = ($rows | Where-Object { $_.ProcessName -like 'msedgewebview2*' }).Count
Write-Output ("processes={0} webview2={1} working_set_total={2} MB private_total={3} MB" -f $rows.Count, $webviews, [math]::Round($ws / 1MB, 2), [math]::Round($priv / 1MB, 2))

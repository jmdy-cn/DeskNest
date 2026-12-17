param([string]$ProcessName = "DeskNest", [int]$Seconds = 15)
$ErrorActionPreference = "Stop"
$processes = @(Get-Process -Name $ProcessName) + @(Get-Process -Name Everything -ErrorAction SilentlyContinue)
$start = @{}
foreach ($p in $processes) { $start[$p.Id] = $p.CPU }
$watch = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds $Seconds
foreach ($p in $processes) { $p.Refresh() }
$elapsed = $watch.Elapsed.TotalSeconds
$perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process
$gpu = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -ErrorAction SilentlyContinue
foreach ($p in $processes) {
    $row = $perf | Where-Object IDProcess -EQ $p.Id
    $adapters = $gpu | Where-Object Name -Like "pid_$($p.Id)_*"
    if (!$row) { continue }
    [PSCustomObject]@{
        Process = $p.ProcessName
        PID = $p.Id
        SampleSeconds = [math]::Round($elapsed, 2)
        CPUSeconds = $p.CPU - $start[$p.Id]
        PrivateWorkingSetMiB = [math]::Round($row.WorkingSetPrivate / 1MB, 2)
        PrivateBytesMiB = [math]::Round($row.PrivateBytes / 1MB, 2)
        DedicatedGpuMiB = if ($adapters) { [math]::Round(($adapters | Measure-Object DedicatedUsage -Sum).Sum / 1MB, 2) }
        SharedGpuMiB = if ($adapters) { [math]::Round(($adapters | Measure-Object SharedUsage -Sum).Sum / 1MB, 2) }
        ReadBytesPerSecond = $row.IOReadBytesPersec
        WriteBytesPerSecond = $row.IOWriteBytesPersec
        Handles = $row.HandleCount
        Threads = $row.ThreadCount
    }
}

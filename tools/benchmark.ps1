# PowerShell 7. Uses the release executable in a separate, disposable data tree.
param([ValidateRange(1,300)][int]$Seconds=10)
$ErrorActionPreference="Stop"
$root = Split-Path -Parent $PSScriptRoot
if (Get-Process DeskNest,DNBench -ErrorAction SilentlyContinue) { throw "Exit DeskNest before measuring." }
$dir = New-Item -ItemType Directory -Path (Join-Path $root "target/benchmark-$([guid]::NewGuid())")
$exe = Join-Path $dir.FullName "DNBench.exe"
Copy-Item -LiteralPath (Join-Path $root "target/release/desknest.exe") -Destination $exe
$big = (New-Item -ItemType Directory -Path (Join-Path $dir.FullName "samples")).FullName
for ($i=0; $i -lt 10000; $i++) {
    [IO.File]::Create((Join-Path $big ("sample-{0:d5}.txt" -f $i))).Dispose()
}
$previous = $env:DESKNEST_HOME
try {
    foreach ($scenario in "empty","three","folded","six","settings") {
        $env:DESKNEST_HOME = (New-Item -ItemType Directory -Path (Join-Path $dir.FullName $scenario)).FullName
        $count = switch ($scenario) { "empty" {1} "settings" {1} "six" {6} default {3} }
        $boxes = @(for ($i=0; $i -lt $count; $i++) {
            $id = $i+1
            $mapping = if ($count -gt 1 -and $i -eq 0) { $big } else { $null }
            if (!$mapping) { [void][IO.Directory]::CreateDirectory((Join-Path $env:DESKNEST_HOME "Storage/$id")) }
            @{id=$id;name="Test $id";mapping=$mapping;x=[int](1480-[math]::Floor($i/2)*615);y=40+($i%2)*510
              width=394;height=318;folded=($scenario -eq "folded");order=@()}
        })
        @{boxes=$boxes;next=$count+1;dark=$true;opacity=94;icon=36;gap=12;cache=128} |
            ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM (Join-Path $env:DESKNEST_HOME "layout.json")
        $options=@{FilePath=$exe;PassThru=$true;WindowStyle="Hidden"}
        if ($scenario -eq "settings") { $options.ArgumentList="--settings" }
        $p=Start-Process @options
        try {
            Start-Sleep -Seconds 5
            if ($p.HasExited) { throw "Benchmark instance exited." }
            $rows = & (Join-Path $PSScriptRoot "measure.ps1") -ProcessName DNBench -Seconds $Seconds
            $app = $rows | Where-Object PID -EQ $p.Id
            if (!$app -or $app.PrivateBytesMiB -lt 10) { throw "No active GPUI sample, check the test layout." }
            $rows | ConvertTo-Json | Set-Content (Join-Path $dir.FullName "$scenario.json")
            $app | Select-Object @{Name="Scenario";Expression={$scenario}},*
        } finally {
            if (!$p.HasExited) { Stop-Process -InputObject $p; $p.WaitForExit() }
        }
    }
} finally {
    $env:DESKNEST_HOME=$previous
    Write-Host "Results and fixtures: $dir"
}

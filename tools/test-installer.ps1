# Exercise the same NSIS script with a fresh product ID, never the installed app.
param([string]$MakeNSIS = "makensis.exe")
$ErrorActionPreference = "Stop"
$build = & "$PSScriptRoot/installer.ps1" -MakeNSIS $MakeNSIS -TestBuild
$id = $build.Id
if ($id -notmatch '^DeskNest-QA-[a-f0-9-]{36}$') { throw "Unexpected test ID" }
$folder = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) "Programs\$id"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$id"
$link = Join-Path ([Environment]::GetFolderPath('Programs')) "$id.lnk"
$testRun = "HKCU:\Software\$id"
$exe = Join-Path $folder "DeskNest.exe"
$uninstall = Join-Path $folder "Uninstall.exe"
foreach ($path in $folder,$link,$key,$testRun) {
    if (Test-Path -LiteralPath $path) { throw "Unexpected pre-existing test path" }
}
function Invoke-SetupTestProcess([string]$File) {
    $p = Start-Process -FilePath $File -ArgumentList '/S' -WindowStyle Hidden -PassThru
    if (!$p.WaitForExit(30000)) { throw "Test process timed out" }
    return $p.ExitCode
}
if ((Invoke-SetupTestProcess $build.Path) -ne 0) { throw "Install failed for $id" }
if ((Get-ItemPropertyValue -LiteralPath $key -Name InstallLocation) -ne $folder) { throw "Wrong install location" }
if (!(Test-Path -LiteralPath $link)) { throw "Missing shortcut" }
foreach ($file in "DeskNest.exe","LICENSE","THIRD-PARTY.txt","USER_GUIDE.md") {
    $a = Get-FileHash -LiteralPath (Join-Path $folder $file)
    $b = Get-FileHash -LiteralPath (Join-Path $build.Payload $file)
    if ($a.Hash -ne $b.Hash) { throw "Payload mismatch for $file" }
}
$marker = Join-Path $folder "user-data.txt"
[IO.File]::WriteAllText($marker, $id)
if ((Invoke-SetupTestProcess $build.Path) -eq 0) { throw "Duplicate install accepted" }
New-Item -Path $testRun | Out-Null
Set-ItemProperty -LiteralPath $testRun -Name $id -Value 'another-copy.exe'
if ((Invoke-SetupTestProcess $uninstall) -ne 0) { throw "Uninstaller launch failed" }
for ($i=0; $i -lt 100 -and (Test-Path -LiteralPath $uninstall); $i++) {
    Start-Sleep -Milliseconds 100
}
foreach ($path in $exe,$link,$key,$uninstall) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall left $path" }
}
if ([IO.File]::ReadAllText($marker) -cne $id) { throw "Unexpected data change" }
if ((Invoke-SetupTestProcess $build.Path) -eq 0) { throw "Unmanaged folder accepted" }
if ([IO.File]::ReadAllText($marker) -cne $id) { throw "Existing file changed" }
Remove-Item -LiteralPath $marker
[IO.Directory]::Delete($folder, $false)
if ((Get-ItemPropertyValue -LiteralPath $testRun -Name $id) -cne 'another-copy.exe') {
    throw "Startup entry for a different installation changed"
}
if ((Invoke-SetupTestProcess $build.Path) -ne 0) { throw "Reinstall failed" }
Set-ItemProperty -LiteralPath $testRun -Name $id -Value ('"' + $exe + '"')
if ((Invoke-SetupTestProcess $uninstall) -ne 0) { throw "Second uninstall failed" }
for ($i=0; $i -lt 100 -and (Test-Path -LiteralPath $folder); $i++) {
    Start-Sleep -Milliseconds 100
}
if ((Test-Path -LiteralPath $folder) -or ((Get-Item -LiteralPath $testRun).GetValueNames() -contains $id)) {
    throw "Uninstall left an empty install tree or a matching startup entry"
}
Remove-Item -LiteralPath $testRun
Write-Host "Verified payload, shortcut, duplicate refusal, uninstall, retained user data and startup ownership."

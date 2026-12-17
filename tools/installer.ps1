# PowerShell 7. Build the installer from the exact reviewed portable payload.
param(
    [string]$MakeNSIS = "makensis.exe",
    [switch]$TestBuild
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $metadata = cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed" }
    $version = ($metadata.packages | Where-Object name -EQ "desknest").version
    $archive = Join-Path $root "dist/DeskNest-$version-win-x64.zip"
    $work = New-Item -ItemType Directory -Path "target/installer-$([guid]::NewGuid())"
    $icons = @(Get-ChildItem -LiteralPath target/package/release/build/desknest -Recurse -File -Filter desknest.ico)
    if (!$icons) { throw "Run tools/package.ps1 first" }
    $icon = ($icons | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        foreach ($file in "DeskNest.exe","LICENSE","THIRD-PARTY.txt","docs/USER_GUIDE.md") {
            $entry = $zip.GetEntry($file)
            if (!$entry) { throw "Missing archive entry $file" }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $work.FullName $entry.Name))
        }
    } finally {
        $zip.Dispose()
    }
    $output = Join-Path $root "dist/DeskNest-$version-setup-x64.exe"
    $options = @("/V2","/WX","/INPUTCHARSET","UTF8","/DVERSION=$version",
                 "/DPAYLOAD=$($work.FullName)","/DAPP_ICON=$icon")
    if ($TestBuild) {
        $id = "DeskNest-QA-$([guid]::NewGuid())"
        $options += "/DPRODUCT_ID=$id"
        $output = Join-Path $work.FullName "$id.exe"
    }
    & $MakeNSIS @options "/DOUTPUT=$output" (Join-Path $root "tools/DeskNest.nsi") | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "Installer build failed" }
    if ($TestBuild) {
        return [pscustomobject]@{Id=$id; Path=$output; Payload=$work.FullName}
    }
    $hashes = Get-FileHash -Algorithm SHA256 -LiteralPath $output,$archive
    $hashes | ForEach-Object {
        "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"
    } | Set-Content -Encoding ascii -LiteralPath dist/SHA256SUMS.txt
    Get-Content -LiteralPath dist/SHA256SUMS.txt
} finally {
    Pop-Location
}

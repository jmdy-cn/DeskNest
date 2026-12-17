# PowerShell 7. Distribute only explicit inputs, never a whole build tree.
$ErrorActionPreference = "Stop"
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    python -X utf8 tools/release_build.py
    if ($LASTEXITCODE -ne 0) { throw "Build failed" }
    python -X utf8 tools/notices.py
    if ($LASTEXITCODE -ne 0) { throw "License collection failed" }
    $metadata = cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Cannot read package metadata" }
    $version = ($metadata.packages | Where-Object name -EQ "desknest").version
    $archive = "dist/DeskNest-$version-win-x64.zip"
    $docs = @(
        "LICENSE", "README.md", "ARCHITECTURE.md", "CONTRIBUTING.md", "TESTING.md", "AGENTS.md",
        "docs/USER_GUIDE.md", "docs/MEASUREMENTS.md", "docs/DISTRIBUTION.md"
    )
    Copy-Item -LiteralPath target/package/release/desknest.exe -Destination dist/DeskNest.exe -Force
    New-Item -ItemType Directory -Force -Path dist/docs | Out-Null
    foreach ($file in $docs) {
        Copy-Item -LiteralPath $file -Destination "dist/$file" -Force
    }
    $staging = Join-Path $PWD "dist/$([guid]::NewGuid()).tmp"
    $zip = [IO.Compression.ZipFile]::Open($staging, 'Create')
    try {
        foreach ($file in @("DeskNest.exe", "THIRD-PARTY.txt") + $docs) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $zip, (Join-Path $PWD "dist/$file"), $file
            ) | Out-Null
        }
    } finally {
        $zip.Dispose()
    }
    Move-Item -LiteralPath $staging -Destination $archive -Force
    Get-FileHash -LiteralPath $archive
} finally {
    Pop-Location
}

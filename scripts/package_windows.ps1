# Package a self-contained x64 GUI executable. Never install it on the runner.
param([Parameter(Mandatory = $true)][string]$Binary)
$ErrorActionPreference = 'Stop'
$inputFile = Get-Item -LiteralPath $Binary
$metadata = cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE) { throw "Cargo metadata failed" }
$version = ($metadata.packages | Where-Object name -eq 'pulse_pad').version
if ($inputFile.VersionInfo.ProductVersion -ne $version) { throw "Executable version does not match Cargo" }
$reader = [IO.BinaryReader]::new([IO.File]::OpenRead($inputFile.FullName))
try {
    $reader.BaseStream.Position = 0x3c
    $pe = $reader.ReadUInt32()
    $reader.BaseStream.Position = $pe
    if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) { throw "Expected AMD64 PE" }
    $reader.BaseStream.Position = $pe + 24 + 68
    if ($reader.ReadUInt16() -ne 2) { throw "Expected the Windows GUI subsystem" }
} finally {
    $reader.Dispose()
}
$folder = New-Item -ItemType Directory -Force -Path target/windows
$asset = Join-Path $folder.FullName 'pulse_pad-windows-x86_64.exe'
Copy-Item -LiteralPath $inputFile.FullName -Destination $asset
python -B scripts/check_artifacts.py $asset
if ($LASTEXITCODE) { throw "Portable executable privacy check failed" }
$check = Start-Process -FilePath $asset -ArgumentList '--update-check' -PassThru
if (-not $check.WaitForExit(15000)) { $check.Kill(); throw "Window preflight timed out" }
if ($check.ExitCode -ne 0) { throw "Window preflight failed" }
Get-FileHash -Algorithm SHA256 -LiteralPath $asset

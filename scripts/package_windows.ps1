# Assemble the current-user installer. Only the disposable CI runner exercises installation.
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
$asset = Join-Path $folder.FullName 'PulsePad-windows-x64-setup.exe'
$compiler = Join-Path $folder.FullName 'compiler'
$bootstrap = Join-Path $folder.FullName 'inno.exe'
$hash = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'
$flags = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-','/NOCLOSEAPPLICATIONS','/NORESTARTAPPLICATIONS')
function Run-Installer($exe, $options) {
    $proc = Start-Process -FilePath $exe -ArgumentList $options -PassThru -Wait
    if ($proc.ExitCode -ne 0) { throw "Installer exited with $($proc.ExitCode)" }
}
function Sign-IfConfigured($file) {
    if ($env:PULSEPAD_SIGN_THUMBPRINT) {
        $cert = Get-Item "Cert:\CurrentUser\My\$env:PULSEPAD_SIGN_THUMBPRINT"
        $result = Set-AuthenticodeSignature -FilePath $file -Certificate $cert -HashAlgorithm SHA256
        if ($result.Status -ne 'Valid') { throw 'Authenticode signing failed' }
    }
}
Sign-IfConfigured $inputFile.FullName
python -B scripts/check_artifacts.py --kind pe $inputFile.FullName
if ($LASTEXITCODE) { throw 'PE privacy check failed' }
Invoke-WebRequest 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe' -OutFile $bootstrap
if ((Get-FileHash $bootstrap).Hash -ne $hash) { throw 'Inno Setup hash mismatch' }
Run-Installer $bootstrap ($flags + @('/CURRENTUSER','/NOICONS',('/DIR="'+$compiler+'"')))
& (Join-Path $compiler 'ISCC.exe') "/DAppVersion=$version" "/DBinary=$($inputFile.FullName)" packaging/windows/PulsePad.iss
if ($LASTEXITCODE) { throw 'Installer compilation failed' }
Sign-IfConfigured $asset
python -B scripts/check_artifacts.py $asset
if ($LASTEXITCODE) { throw 'Installer privacy check failed' }
# Inno stores display strings separately from the two numeric PE versions.
$info = [Diagnostics.FileVersionInfo]::GetVersionInfo($asset)
$product = [version]::new($info.ProductMajorPart, $info.ProductMinorPart, $info.ProductBuildPart, $info.ProductPrivatePart)
$file = [version]::new($info.FileMajorPart, $info.FileMinorPart, $info.FileBuildPart, $info.FilePrivatePart)
$expected = [version]"$version.0"
if ($product -ne $expected -or $file -ne $expected) {
    throw "Installer version mismatch (product $product, file $file, expected $expected)"
}
if ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Use an isolated GitHub-hosted Windows runner for installer validation'
}
if ($env:GITHUB_ACTIONS -eq 'true') {
    $dir = Join-Path $env:RUNNER_TEMP 'PulsePad install'
    $env:PULSE_PAD_CONFIG_DIR = Join-Path $env:RUNNER_TEMP 'install-data'
    New-Item -ItemType Directory -Force $env:PULSE_PAD_CONFIG_DIR | Out-Null
    $memo = Join-Path $env:PULSE_PAD_CONFIG_DIR 'memos.json'
    Set-Content $memo '{"tasks":[]}'
    $oldHash = (Get-FileHash $memo).Hash
    $app = Join-Path $dir 'PulsePad.exe'
    $record = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\com.pulsepad.app_is1'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'PulsePad.lnk'
    if ((Test-Path $record) -or (Test-Path $dir) -or (Test-Path $shortcut)) { throw 'Expected clean installation context' }
    foreach ($pass in 1,2) {
        Run-Installer $asset ($flags + @('/LANG=en',('/DIR="'+$dir+'"')))
        if (!(Test-Path $shortcut) -or (Get-ItemProperty $record).DisplayVersion -ne $version) { throw 'Missing install record or menu entry' }
        if ((Get-FileHash $app).Hash -ne (Get-FileHash $inputFile.FullName).Hash) { throw 'Installed program differs' }
        python -B scripts/check_artifacts.py --kind pe $app
        if ($LASTEXITCODE) { throw 'Installed executable privacy check failed' }
        foreach ($notice in 'LICENSE','OFL.txt','third-party.txt','THIRD_PARTY_NOTICES.md') {
            if (!(Test-Path (Join-Path $dir "licenses\$notice"))) { throw 'License missing' }
        }
        Run-Installer $app @('--update-check')
    }
    Run-Installer (Join-Path $dir 'unins000.exe') @('/VERYSILENT','/NORESTART')
    if ((Test-Path $app) -or (Test-Path $record) -or (Test-Path $shortcut) -or (Get-FileHash $memo).Hash -ne $oldHash) {
        throw 'Uninstall did not preserve data or left an entry behind'
    }
}
Get-FileHash -Algorithm SHA256 -LiteralPath $asset

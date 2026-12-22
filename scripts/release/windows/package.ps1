param(
    [Parameter(Mandatory)][ValidateSet('x64','arm64')][string]$Arch,
    [switch]$SkipBuild,
    [switch]$InstallSmokeTest
)
$ErrorActionPreference = 'Stop'
$out = Join-Path (Get-Location) '.nsh/out/windows'
if (!$SkipBuild) {
    & nsh package --target windows --out $out
    if ($LASTEXITCODE -ne 0) { throw 'NSH Windows packaging failed' }
}
$exe = Join-Path $out 'Dosend/Dosend.exe'
$iss = Join-Path $out 'Dosend.iss'
$setup = Join-Path $out 'Dosend-setup.exe'
$zip = Join-Path $out 'Dosend.zip'
foreach ($file in @($exe, $iss, $zip)) {
    if (!(Test-Path $file)) { throw "Missing NSH output: $file" }
}
& node scripts/release/common/inspect-binary.mjs windows $Arch $exe
if ($LASTEXITCODE -ne 0) { throw 'Unexpected executable architecture' }
& ./scripts/release/windows/set-version.ps1 -Executable $exe
& ./scripts/release/windows/runtime.ps1 -Executable $exe -Arch $Arch
$programFiles = [Environment]::GetFolderPath('ProgramFilesX86')
$compiler = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (!$compiler) {
    $compiler = @(
        (Join-Path $programFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (!(Test-Path $compiler)) { throw 'Inno Setup 6 is required' }
# Preserve NSH installation identity and upgrade behavior.
$version = (Get-Content nsh.json -Raw | ConvertFrom-Json).version
$numericVersion = ($version -split '-')[0] + '.0'
$text = Get-Content $iss -Raw
if ($text -notmatch '(?m)^AppPublisher=') {
    $text = $text -replace '(?m)^AppName=Dosend\r?$', ('AppName=Dosend' + [Environment]::NewLine + 'AppPublisher=DuongOnix')
}
if ($text -notmatch '(?m)^VersionInfoVersion=') {
    $metadata = @("VersionInfoVersion=$numericVersion", "VersionInfoProductVersion=$numericVersion",
        "VersionInfoTextVersion=$version", "VersionInfoProductTextVersion=$version",
        'VersionInfoCompany=DuongOnix') -join [Environment]::NewLine
    $text = $text -replace '(?m)^\[Setup\]\r?$', ('[Setup]' + [Environment]::NewLine + $metadata)
}
[IO.File]::WriteAllText($iss, $text, [Text.UTF8Encoding]::new($false))
$sign = ![string]::IsNullOrEmpty($env:WINDOWS_CERTIFICATE_BASE64)
if ($sign -ne ![string]::IsNullOrEmpty($env:WINDOWS_CERTIFICATE_PASSWORD)) {
    throw 'Configure both Windows signing secrets or neither'
}
$certificate = $null
$pfx = $null
$existingThumbprints = @()
try {
    if ($sign) {
        $existingThumbprints = @(Get-ChildItem Cert:\CurrentUser\My | ForEach-Object Thumbprint)
        $pfx = Join-Path ([IO.Path]::GetTempPath()) ("dosend-" + [guid]::NewGuid() + '.pfx')
        [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE_BASE64))
        $password = ConvertTo-SecureString $env:WINDOWS_CERTIFICATE_PASSWORD -AsPlainText -Force
        $imported = @(Import-PfxCertificate -FilePath $pfx -CertStoreLocation Cert:\CurrentUser\My -Password $password)
        $certificate = @($imported | Where-Object HasPrivateKey)
        if ($certificate.Count -ne 1) { throw 'Expected exactly one signing certificate with a private key' }
        $certificate = $certificate[0]
        if (!$certificate.HasPrivateKey) { throw 'Signing certificate has no private key' }
        $signTool = Get-ChildItem (Join-Path $programFiles 'Windows Kits\10\bin') -Filter signtool.exe -Recurse |
            Where-Object FullName -Match '\\x64\\signtool.exe$' | Sort-Object FullName -Descending | Select-Object -First 1
        if (!$signTool) { throw 'Windows SDK signtool.exe is missing' }
        function Invoke-DosendSigning([string]$File) {
            & $signTool.FullName sign /s My /sha1 $certificate.Thumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $File
            if ($LASTEXITCODE -ne 0) { throw 'Authenticode signing failed' }
            & $signTool.FullName verify /pa $File
            if ($LASTEXITCODE -ne 0) { throw 'Authenticode verification failed' }
        }
        Invoke-DosendSigning $exe
    }
    Compress-Archive -Path (Join-Path $out 'Dosend') -DestinationPath $zip -Force
    Push-Location $out
    try {
        & $compiler /Q ("/O" + $out) Dosend.iss
        if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed' }
    } finally { Pop-Location }
    if ($sign) { Invoke-DosendSigning $setup }
    foreach ($file in @($setup, $zip)) {
        if (!(Test-Path $file) -or (Get-Item $file).Length -eq 0) { throw "Invalid package: $file" }
    }
    if ((Get-Item $setup).VersionInfo.ProductVersion.Trim() -ne $version) { throw 'Installer version mismatch' }
    if ($InstallSmokeTest) {
        if (!$env:RUNNER_TEMP) { throw 'Installation smoke tests require a disposable CI runner' }
        $testDir = Join-Path $env:RUNNER_TEMP ("dosend-install-" + [guid]::NewGuid())
        $process = Start-Process $setup -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/NOICONS',('/DIR="' + $testDir + '"') -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw 'Installer smoke test failed' }
        if (!(Test-Path (Join-Path $testDir 'Dosend.exe')) -or !(Test-Path (Join-Path $testDir 'nsh/app.json'))) {
            throw 'Installed application resources are missing'
        }
        foreach ($dll in Get-ChildItem (Split-Path $exe) -Filter '*.dll') {
            $installed = Join-Path $testDir $dll.Name
            if (!(Test-Path $installed) -or
                (Get-FileHash $installed).Hash -ne (Get-FileHash $dll.FullName).Hash) {
                throw "Installed runtime mismatch: $($dll.Name)"
            }
        }
        $uninstaller = Join-Path $testDir 'unins000.exe'
        $process = Start-Process $uninstaller -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait -PassThru
        if ($process.ExitCode -ne 0 -or (Test-Path (Join-Path $testDir 'Dosend.exe'))) { throw 'Uninstall smoke test failed' }
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        if (!($archive.Entries | Where-Object FullName -Match '(^|/)Dosend.exe$')) { throw 'Executable missing from portable ZIP' }
        if (!($archive.Entries | Where-Object FullName -Match 'nsh[/\\]app.json$')) { throw 'NSH resources missing from ZIP' }
    } finally { $archive.Dispose() }
    $status = if ($sign) { 'authenticode' } else { 'unsigned' }
    @{ signing = $status; notarization = 'not-applicable'; minimumOs = 'Windows 10 1809 (NSH)' } |
        ConvertTo-Json | Set-Content (Join-Path $out 'release-status.json') -Encoding utf8NoBOM
} finally {
    if ($imported) {
        foreach ($entry in $imported) {
            if ($entry.Thumbprint -notin $existingThumbprints) {
                Remove-Item -LiteralPath ("Cert:\CurrentUser\My\" + $entry.Thumbprint) -Force
            }
        }
    }
    if ($pfx -and (Test-Path $pfx)) { Remove-Item -LiteralPath $pfx -Force }
}

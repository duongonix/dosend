$ErrorActionPreference = 'Stop'
if (Get-Command ISCC.exe -ErrorAction SilentlyContinue) { return }
$programFiles = [Environment]::GetFolderPath('ProgramFilesX86')
$compiler = Join-Path $programFiles 'Inno Setup 6\ISCC.exe'
if (Test-Path $compiler) {
    (Split-Path $compiler) | Out-File $env:GITHUB_PATH -Append -Encoding utf8
    return
}
$installer = Join-Path $env:RUNNER_TEMP 'innosetup.exe'
Invoke-WebRequest 'https://github.com/jrsoftware/issrc/releases/download/is-6_4_3/innosetup-6.4.3.exe' -OutFile $installer
if ((Get-FileHash $installer -Algorithm SHA256).Hash -ne 'F3C42116542C4CC57263C5BA6C4FEABFC49FE771F2F98A79D2F7628B8762723B') {
    throw 'Inno Setup installer checksum mismatch'
}
$process = Start-Process $installer -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "Inno Setup installation failed: $($process.ExitCode)" }
if (!(Test-Path $compiler)) { throw 'ISCC.exe was not installed' }
(Split-Path $compiler) | Out-File $env:GITHUB_PATH -Append -Encoding utf8
Remove-Item $installer

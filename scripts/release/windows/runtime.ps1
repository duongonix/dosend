param([Parameter(Mandatory)][string]$Executable, [Parameter(Mandatory)][string]$Arch)
$ErrorActionPreference = 'Stop'
$imports = & node scripts/release/common/inspect-binary.mjs windows $Arch $Executable --imports | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect executable imports' }
$directory = Split-Path $Executable
if ($imports | Where-Object { $_ -match '^(vcruntime|msvcp|concrt)\d' }) {
    $vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (!(Test-Path $vswhere)) { throw 'Visual Studio redistributable tools are required' }
    $vs = & $vswhere -latest -products '*' -property installationPath
    $redist = Join-Path $vs 'VC\Redist\MSVC'
    $crt = Get-ChildItem $redist -Directory |
        Where-Object Name -Match '^\d+\.\d+' |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Get-ChildItem (Join-Path $_.FullName $Arch) -Directory -Filter 'Microsoft.VC*.CRT' -ErrorAction SilentlyContinue } |
        Select-Object -First 1
    if (!$crt) { throw "Release MSVC runtime for $Arch is missing" }
    Get-ChildItem $crt.FullName -Filter '*.dll' | Copy-Item -Destination $directory -Force
}
foreach ($dll in $imports) {
    if ($dll -match '^(api-ms-|ext-ms-)') { continue }
    if (!(Test-Path (Join-Path $directory $dll)) -and !(Test-Path (Join-Path "$env:WINDIR\System32" $dll))) {
        throw "Missing runtime dependency: $dll"
    }
}
Write-Host "Verified Windows runtime imports: $($imports -join ', ')"

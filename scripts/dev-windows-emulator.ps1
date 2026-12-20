# Run this explicitly on Windows to connect the desktop dev app to an already running emulator.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [Guid]$PeerId,
    [ValidatePattern('^emulator-[0-9]+$')]
    [string]$EmulatorSerial = 'emulator-5554',
    [ValidateRange(0, 65535)]
    [int]$HostPort = 0,
    [ValidateRange(1, 65535)]
    [int]$DevicePort = 53318,
    [string]$AdbPath = (Join-Path $env:LOCALAPPDATA 'Android\Sdk\platform-tools\adb.exe')
)

$ErrorActionPreference = 'Stop'
if ($PeerId -eq [Guid]::Empty) {
    throw 'PeerId must be the UUID advertised by the intended Android Dosend instance.'
}
if (-not (Test-Path -LiteralPath $AdbPath -PathType Leaf)) {
    throw "adb.exe was not found. Pass its installed path using -AdbPath."
}
$runner = Get-Command nsh -ErrorAction Stop
$projectRoot = Split-Path -Parent $PSScriptRoot
$runnerPath = $runner.Source
if ([string]::IsNullOrWhiteSpace($runnerPath)) {
    throw 'The nsh command did not resolve to an executable path.'
}
$hostPort = $HostPort
if ($hostPort -eq 0) {
    $portProbe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $portProbe.Start()
    $hostPort = ([System.Net.IPEndPoint]$portProbe.LocalEndpoint).Port
    $portProbe.Stop()
}
$previousRoutes = $env:DOSEND_DEV_ROUTES
$forwardCreated = $false
$runnerExit = 0
Push-Location -LiteralPath $projectRoot
try {
    # Emulator console redirection binds the host endpoint to 127.0.0.1.
    # Do not use 'adb forward': Dosend may listen on the emulator's Wi-Fi interface only.
    $result = (& $AdbPath -s $EmulatorSerial emu redir add "tcp:${hostPort}:${DevicePort}" 2>&1 | Out-String)
    if ($LASTEXITCODE -ne 0 -or $result -notmatch '(?m)^OK\s*$') {
        throw "Could not create the emulator TCP route; an existing route is left untouched. $result"
    }
    $forwardCreated = $true
    $env:DOSEND_DEV_ROUTES = "$PeerId=127.0.0.1:$hostPort"
    Write-Host "Desktop dev route: $PeerId -> 127.0.0.1:$hostPort (UUID and TLS pin are still verified)."
    & $runnerPath run $projectRoot --target windows
    $runnerExit = $LASTEXITCODE
}
finally {
    $env:DOSEND_DEV_ROUTES = $previousRoutes
    if ($forwardCreated) {
        & $AdbPath -s $EmulatorSerial emu redir del "tcp:$hostPort" | Out-Host
    }
    Pop-Location
}
if ($runnerExit -ne 0) {
    throw "The Windows development runner exited with code $runnerExit."
}

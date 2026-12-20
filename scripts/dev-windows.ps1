$adb = Join-Path $env:LOCALAPPDATA 'Android\Sdk\platform-tools\adb.exe'
$raw = & $adb -s emulator-5554 shell run-as com.dosend.app cat files/nsh/com.dosend.app/storage.json
if ($LASTEXITCODE -ne 0) { throw 'Không đọc được dữ liệu Dosend; hãy kiểm tra emulator và app đang chạy.' }

$storage = ($raw -join "`n") | ConvertFrom-Json
$identity = $storage.'dosend.device_identity.v1' | ConvertFrom-Json
$peerId = [Guid]$identity.id

"PeerId: $peerId"
.\scripts\dev-windows-emulator.ps1 -PeerId $peerId
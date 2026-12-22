param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
if (!('DosendVersionResource' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class DosendVersionResource {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr BeginUpdateResource(string file, bool deleteExisting);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool UpdateResource(IntPtr handle, IntPtr type, IntPtr name, ushort language, byte[] data, uint size);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool EndUpdateResource(IntPtr handle, bool discard);
    public static void Apply(string file, byte[] data) {
        var handle = BeginUpdateResource(file, false);
        if (handle == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        if (!UpdateResource(handle, (IntPtr)16, (IntPtr)1, 1033, data, (uint)data.Length)) {
            var error = Marshal.GetLastWin32Error();
            EndUpdateResource(handle, true);
            throw new Win32Exception(error);
        }
        if (!EndUpdateResource(handle, false)) throw new Win32Exception(Marshal.GetLastWin32Error());
    }
}
'@
}
$version = (Get-Content nsh.json -Raw | ConvertFrom-Json).version
$resource = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString() + '.res')
try {
    & node scripts/release/windows/version-resource.mjs $version $resource
    if ($LASTEXITCODE -ne 0) { throw 'Version resource generation failed' }
    [DosendVersionResource]::Apply((Resolve-Path $Executable).Path, [IO.File]::ReadAllBytes($resource))
    if ((Get-Item $Executable).VersionInfo.ProductVersion -ne $version) {
        throw 'Executable version metadata mismatch'
    }
} finally {
    if (Test-Path $resource) { Remove-Item -LiteralPath $resource -Force }
}

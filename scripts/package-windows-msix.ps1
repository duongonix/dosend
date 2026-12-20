param(
    [string]$OutputDirectory = ".nsh\out\windows",
    [string]$CertificatePath
)

$ErrorActionPreference = "Stop"
$projectRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$outputRoot = if ([System.IO.Path]::IsPathRooted($OutputDirectory)) {
    [System.IO.Path]::GetFullPath($OutputDirectory)
} else {
    [System.IO.Path]::GetFullPath((Join-Path $projectRoot $OutputDirectory))
}
$projectPrefix = $projectRoot.TrimEnd([char[]]@('\', '/')) + [System.IO.Path]::DirectorySeparatorChar
if (-not $outputRoot.StartsWith($projectPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "OutputDirectory must stay inside the Dosend workspace."
}
$sdkRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
$makeAppx = Get-ChildItem -LiteralPath $sdkRoot -Filter "MakeAppx.exe" -File -Recurse -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq "x64" } |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
    Select-Object -First 1 -ExpandProperty FullName

if (-not $makeAppx) {
    throw "Windows SDK MakeAppx.exe (x64) was not found. Install the Windows SDK and retry."
}

Push-Location $projectRoot
$tempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
$workDirectory = Join-Path $tempRoot ("dosend-msix-" + [guid]::NewGuid().ToString("N"))
$stageDirectory = Join-Path $projectRoot (".nsh\msix-stage-" + [guid]::NewGuid().ToString("N"))
try {
    New-Item -ItemType Directory -Path $workDirectory | Out-Null
    New-Item -ItemType Directory -Path $stageDirectory | Out-Null
    New-Item -ItemType Directory -Path $outputRoot -Force | Out-Null

    & nsh package --target windows --format msix --out $stageDirectory
    if ($LASTEXITCODE -ne 0) {
        throw "NSH failed to build the Windows MSIX (exit $LASTEXITCODE)."
    }

    $stagedPackage = Join-Path $stageDirectory "Dosend.msix"
    if (-not (Test-Path -LiteralPath $stagedPackage -PathType Leaf)) {
        throw "NSH did not produce the expected package: $stagedPackage"
    }

    try {
        $unpacked = Join-Path $workDirectory "unpacked"
        & $makeAppx unpack /p $stagedPackage /d $unpacked /o
        if ($LASTEXITCODE -ne 0) {
            throw "MakeAppx could not unpack the generated package (exit $LASTEXITCODE)."
        }

        $manifestPath = Join-Path $unpacked "AppxManifest.xml"
        [xml]$manifest = Get-Content -LiteralPath $manifestPath -Raw
        $capabilities = $manifest.SelectSingleNode("//*[local-name()='Capabilities']")
        if (-not $capabilities) {
            throw "The generated AppxManifest.xml has no Capabilities element."
        }
        $namespace = $manifest.DocumentElement.NamespaceURI
        foreach ($name in @("bluetooth", "proximity")) {
            $existing = $capabilities.SelectSingleNode("*[local-name()='DeviceCapability' and @Name='$name']")
            if (-not $existing) {
                $capability = $manifest.CreateElement("DeviceCapability", $namespace)
                $capability.SetAttribute("Name", $name)
                [void]$capabilities.AppendChild($capability)
            }
        }
        $manifest.Save($manifestPath)

        $repackedPath = Join-Path $workDirectory "Dosend.msix"
        & $makeAppx pack /d $unpacked /p $repackedPath
        if ($LASTEXITCODE -ne 0) {
            throw "MakeAppx could not repack the package (exit $LASTEXITCODE)."
        }

        if ($CertificatePath) {
            if (-not $env:NSH_WINDOWS_CERT_PASSWORD) {
                throw "Set NSH_WINDOWS_CERT_PASSWORD before signing the MSIX."
            }
            $resolvedCertificate = (Resolve-Path -LiteralPath $CertificatePath).Path
            $identity = $manifest.SelectSingleNode("//*[local-name()='Identity']")
            $certificate = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new(
                $resolvedCertificate,
                $env:NSH_WINDOWS_CERT_PASSWORD,
                [System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::EphemeralKeySet
            )
            $certificateSubject = $certificate.Subject
            $certificate.Dispose()
            if ($certificateSubject -ne $identity.GetAttribute("Publisher")) {
                throw "The signing certificate subject must match the MSIX publisher '$($identity.GetAttribute('Publisher'))'."
            }
            $signTool = Join-Path (Split-Path -Parent $makeAppx) "SignTool.exe"
            if (-not (Test-Path -LiteralPath $signTool -PathType Leaf)) {
                throw "SignTool.exe was not found next to MakeAppx.exe."
            }
            & $signTool sign /fd SHA256 /f $resolvedCertificate /p $env:NSH_WINDOWS_CERT_PASSWORD $repackedPath
            if ($LASTEXITCODE -ne 0) {
                throw "SignTool could not sign the MSIX (exit $LASTEXITCODE)."
            }
        }

        $packagePath = Join-Path $outputRoot "Dosend.msix"
        $resolvedOutput = [System.IO.Path]::GetFullPath($outputRoot).TrimEnd([char[]]@('\', '/')) + [System.IO.Path]::DirectorySeparatorChar
        $resolvedPackage = [System.IO.Path]::GetFullPath($packagePath)
        if (-not $resolvedPackage.StartsWith($resolvedOutput, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw "Refusing to write a package outside the output directory."
        }
        Move-Item -LiteralPath $repackedPath -Destination $packagePath -Force

        Write-Output "Windows MSIX ready: $packagePath"
        if (-not $CertificatePath) {
            Write-Warning "The package is unsigned and can only be submitted to the Microsoft Store for Store signing."
        }
    }
    finally {
        $resolvedWork = [System.IO.Path]::GetFullPath($workDirectory)
        $tempPrefix = $tempRoot.TrimEnd([char[]]@('\', '/')) + [System.IO.Path]::DirectorySeparatorChar
        if ($resolvedWork.StartsWith($tempPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            Remove-Item -LiteralPath $resolvedWork -Recurse -Force -ErrorAction SilentlyContinue
        }
        $resolvedStage = [System.IO.Path]::GetFullPath($stageDirectory)
        if ($resolvedStage.StartsWith($projectPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            Remove-Item -LiteralPath $resolvedStage -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
finally {
    Pop-Location
}

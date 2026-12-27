# Windows PowerShell, disposable GitHub-hosted Windows runner only.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Install test restricted to disposable GitHub runners.'
}
$record = Get-Content dist/build.json -Raw | ConvertFrom-Json
$name = $record.identity.name
if (Get-AppxPackage -Name $name) { throw 'Refusing to replace an existing installation.' }
$subject = $record.identity.publisher
$cert = New-SelfSignedCertificate -Subject $subject -Type CodeSigningCert -KeyAlgorithm RSA -KeyLength 2048 -HashAlgorithm SHA256 -KeyExportPolicy NonExportable -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
$thumbprint = $cert.Thumbprint
$installed = $null
try {
    Export-Certificate -Cert $cert -FilePath target/test-only.cer | Out-Null
    Import-Certificate -FilePath target/test-only.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
    Copy-Item 'dist/*.msix' 'target/test-only.msix'
    & target/tools/sdk/bin/10.0.26100.0/x64/signtool.exe sign /fd SHA256 /sha1 $thumbprint target/test-only.msix
    if ($LASTEXITCODE) { throw 'Test signature failed.' }
    Add-AppxPackage -Path (Resolve-Path target/test-only.msix).Path
    $installed = Get-AppxPackage -Name $name
    if (!$installed -or $installed.Status -ne 'Ok' -or $installed.Publisher -ne $subject -or
        ($record.identity.familyName -and $installed.PackageFamilyName -cne $record.identity.familyName)) {
        throw 'Package registration does not match the declared identity.'
    }
    $binary = Join-Path $installed.InstallLocation 'ClipSync.exe'
    if ((Get-FileHash -LiteralPath $binary).Hash -ne $record.exeSha256) { throw 'Installed EXE changed.' }
    $family = $installed.PackageFamilyName
    $marker = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalState\ClipSync\packaged-test.ok"
    $test = (Get-Content 'target/unit-executable.txt' -Raw).Trim()
    if (!(Test-Path -LiteralPath $test) -or (Test-Path -LiteralPath $marker)) { throw 'Expected a fresh test installation.' }
    Invoke-CommandInDesktopPackage -PackageFamilyName $family -AppId ClipSync -Command $test -Args '--ignored --exact profile::tests::packaged_profile_smoke' -PreventBreakaway
    $limit = (Get-Date).AddSeconds(45)
    while (!(Test-Path -LiteralPath $marker) -and (Get-Date) -lt $limit) { Start-Sleep -Milliseconds 500 }
    if ((Get-Content -LiteralPath $marker -Raw) -cne 'ClipSync') { throw 'Packaged LocalState probe failed.' }
    Write-Host "Verified test installation, package identity, installed payload and LocalState access for $name."
} finally {
    try {
        if ($installed) { Remove-AppxPackage -Package $installed.PackageFullName }
    } finally {
        Remove-Item -LiteralPath "Cert:\LocalMachine\TrustedPeople\$thumbprint" -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath "Cert:\CurrentUser\My\$thumbprint" -DeleteKey -ErrorAction SilentlyContinue
    }
}
if (Get-AppxPackage -Name $name) { throw 'Test uninstall failed.' }

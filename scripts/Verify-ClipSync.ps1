#requires -Version 7.4
# Run from a fresh checkout of a reviewed public commit. Never execute a
# downloaded binary to verify it. Use -Installed for the real Store deployment.
[CmdletBinding(DefaultParameterSetName='Portable')]
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{40}$')][string]$Commit,
    [Parameter(Mandatory)][string]$Evidence,
    [Parameter(Mandatory, ParameterSetName='Store')][switch]$Installed,
    [Parameter(Mandatory, ParameterSetName='Portable')][string]$Executable,
    [ValidatePattern('^refs/(heads/main|heads/release/microsoft-store|tags/v[0-9][0-9a-zA-Z.+-]*)$')]
    [string]$SourceRef = 'refs/heads/main'
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/..").Path
if ($PWD.Path -cne $root -or (git rev-parse --verify HEAD) -cne $Commit -or $LASTEXITCODE) {
    throw 'Check out the exact requested public commit and run from its repository root.'
}
$changes = git status --porcelain
if ($LASTEXITCODE -or $changes) { throw 'Use an unmodified checkout. Keep evidence outside the checkout or under target/.' }
if ($Installed -and $SourceRef -eq 'refs/heads/release/microsoft-store') {
    throw 'A development branch cannot verify a Store installation.'
}
Import-Module "$PSScriptRoot/Verification.psm1" -Force
. "$root/.github/identity.ps1"
$repo = 'alvin-cmd/ClipSync'
function Confirm-ClipSyncAttestation([string]$Path) {
    $options = @('attestation','verify',$Path,'--repo',$repo,'--signer-workflow',"$repo/.github/workflows/windows.yml",
        '--source-ref',$SourceRef,'--source-digest',$Commit,'--deny-self-hosted-runners')
    & gh @options
    if ($LASTEXITCODE) { throw "GitHub could not verify the provenance of $Path." }
}
$evidencePath = (Resolve-Path -LiteralPath $Evidence).Path
$sums = Join-Path $evidencePath 'SHA256SUMS.txt'
$record = Join-Path $evidencePath 'build.json'
Confirm-ClipSyncAttestation $sums
$expected = Read-ClipSyncChecksums $sums
Assert-ClipSyncHash $record $expected['build.json']
Confirm-ClipSyncAttestation $record
$proof = Get-Content -LiteralPath $record -Raw | ConvertFrom-Json
if ($proof.repository -cne $repo -or $proof.commit -cne $Commit -or $proof.executable -cne 'ClipSync.exe' -or
    $proof.exeSha256 -cne $expected['ClipSync.exe'] -or $proof.channel -cnotin 'Development','Store' -or
    !$expected["ClipSync-$($proof.channel)-x64.msix"]) { throw 'Invalid build record.' }
Assert-ClipSyncHash "$root/Cargo.lock" $proof.lockSha256
if ($Installed) {
    $identity = Get-ClipSyncIdentity -Store
    if ($proof.channel -cne 'Store') { throw 'This is a development build.' }
    foreach ($key in 'name','publisher','familyName','version','productId','displayName','publisherDisplayName') {
        if ($proof.identity.$key -cne $identity.$key) { throw "Incorrect package $key." }
    }
    $apps = @(Get-AppxPackage -Name $identity.name -PackageTypeFilter Main)
    if ($apps.Count -ne 1) { throw 'Expected one installation of the matching Store package.' }
    Assert-ClipSyncPackage $apps[0] $identity
    $manifest = Get-AppxPackageManifest -Package $apps[0].PackageFullName
    $application = @($manifest.Package.Applications.Application)
    if ($application.Count -ne 1 -or $application[0].Id -cne 'ClipSync' -or
        $application[0].Executable -cne 'ClipSync.exe') { throw 'Unexpected Store launch target.' }
    $Executable = Join-Path $apps[0].InstallLocation 'ClipSync.exe'
}
$exe = (Resolve-Path -LiteralPath $Executable).Path
if ($exe -eq "$root\target\release\clipsync.exe") { throw 'Keep the candidate separate from the rebuild.' }
Assert-ClipSyncHash $exe $proof.exeSha256
Confirm-ClipSyncAttestation $exe
foreach ($file in 'ClipSync-Windows-x64.zip',"ClipSync-$($proof.channel)-x64.msix") {
    $archive = Join-Path $evidencePath $file
    if (Test-Path -LiteralPath $archive) {
        Assert-ClipSyncHash $archive $expected[$file]
        Confirm-ClipSyncAttestation $archive
        Assert-ClipSyncArchive $archive $proof.exeSha256
    }
}
& "$root/.github/build.ps1" -ExeOnly
Assert-ClipSyncHash "$root/target/release/clipsync.exe" $proof.exeSha256
Assert-ClipSyncHash $exe $proof.exeSha256
Write-Host "Matched $($PSCmdlet.ParameterSetName) executable, GitHub attestations and rebuild at $Commit."
Write-Host "SHA-256 $($proof.exeSha256)"

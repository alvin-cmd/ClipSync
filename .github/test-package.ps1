#requires -Version 7.4
param([switch]$Store)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/identity.ps1"
Import-Module "$PSScriptRoot/../scripts/Verification.psm1" -Force
$identity = Get-ClipSyncIdentity -Store:$Store
$dist = (Resolve-Path 'dist').Path
$sdk = (Resolve-Path 'target/tools/sdk/bin/10.0.26100.0/x64').Path
$channel = if ($Store) { 'Store' } else { 'Development' }
$msix = "ClipSync-$channel-x64.msix"
$sums = Read-ClipSyncChecksums "$dist/SHA256SUMS.txt"
foreach ($filename in 'ClipSync.exe','ClipSync-Windows-x64.zip','build.json',$msix) {
    Assert-ClipSyncHash "$dist/$filename" $sums[$filename]
}
$proof = Get-Content "$dist/build.json" -Raw | ConvertFrom-Json
if ($proof.commit -cne (git rev-parse HEAD) -or $proof.channel -cne $channel -or
    $proof.exeSha256 -cne $sums['ClipSync.exe']) { throw 'Build record mismatch.' }
Assert-ClipSyncHash 'Cargo.lock' $proof.lockSha256
Assert-ClipSyncHash 'target/release/clipsync.exe' $proof.exeSha256
Assert-ClipSyncArchive "$dist/ClipSync-Windows-x64.zip" $proof.exeSha256
Assert-ClipSyncArchive "$dist/$msix" $proof.exeSha256
$out = Join-Path (Resolve-Path 'target') "unpack-$([guid]::NewGuid().ToString('N'))"
& "$sdk/makeappx.exe" unpack /p "$dist/$msix" /d $out > "$out.log"
if ($LASTEXITCODE) { Get-Content "$out.log" -Tail 12; throw 'MakeAppx unpack failed.' }
Assert-ClipSyncHash "$out/ClipSync.exe" $proof.exeSha256
[xml]$xml = Get-Content "$out/AppxManifest.xml" -Raw
$p = $xml.Package
$app = $p.Applications.Application
$family = $p.Dependencies.TargetDeviceFamily
if ($p.Identity.Name -cne $identity.name -or $p.Identity.Publisher -cne $identity.publisher -or
    $p.Properties.PublisherDisplayName -cne 'ClipSync' -or $p.Properties.DisplayName -cne $identity.displayName -or
    $app.VisualElements.DisplayName -cne $identity.displayName -or
    $p.Identity.Version -ne $identity.version -or $p.Identity.ProcessorArchitecture -ne 'x64' -or
    $app.Id -cne 'ClipSync' -or $app.Executable -cne 'ClipSync.exe' -or
    $app.TrustLevel -cne 'mediumIL' -or $app.RuntimeBehavior -cne 'packagedClassicApp' -or
    $family.Name -cne 'Windows.Desktop' -or $family.MinVersion -ne '10.0.19041.0' -or
    $p.Capabilities.ChildNodes.Count -ne 1 -or $p.Capabilities.Capability.Name -cne 'runFullTrust' -or
    (Test-Path "$out/AppxSignature.p7x")) { throw 'Unexpected MSIX metadata.' }
& "$sdk/makepri.exe" dump /if "$out/resources.pri" /of "$out-pri.xml" /o | Out-Null
if ($LASTEXITCODE) { throw 'Cannot inspect PRI resources.' }
$resources = Get-Content "$out-pri.xml" -Raw
foreach ($asset in 'StoreLogo','Square44x44Logo','Square150x150Logo') {
    if ($resources -notlike "*/Files/assets/$asset.png*" -or !(Test-Path "$out/assets/$asset.png") -or
        !(Test-Path "$out/assets/$asset.scale-400.png")) { throw "Missing indexed $asset." }
}
$bytes = [IO.File]::ReadAllBytes("$out/ClipSync.exe")
$pe = [BitConverter]::ToInt32($bytes, 60)
if ([BitConverter]::ToUInt16($bytes,$pe+4) -ne 0x8664 -or [BitConverter]::ToInt32($bytes,$pe+8) -ne 0 -or
    [BitConverter]::ToUInt16($bytes,$pe+92) -ne 2 -or
    ([BitConverter]::ToUInt16($bytes,$pe+94) -band 0x160) -ne 0x160 -or
    [BitConverter]::ToUInt64($bytes,$pe+168) -ne 0) { throw 'Unexpected PE architecture, timestamp, subsystem, mitigations or signature.' }
$text = [Text.Encoding]::ASCII.GetString($bytes)
if ($text -match '(?i)[a-z]:[\\/]Users[\\/][^\\/\x00]+[\\/](?:\.cargo|\.rustup)' -or
    $text.Contains($PWD.Path + '\') -or $text -match '(?i)(libgcc_s_seh-1|libwinpthread-1|libstdc\+\+-6)\.dll' -or
    ([regex]::Matches($text, '<assembly xmlns=').Count -ne 1) -or
    !$text.Contains('level="asInvoker" uiAccess="false"')) { throw 'Local path, runtime dependency or Windows manifest error.' }
Write-Host "Verified $channel MSIX, resources, portable archive and executable integrity."

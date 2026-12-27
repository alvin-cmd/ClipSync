# Shared, offline integrity checks. Origin requires gh attestation verify as well.
Set-StrictMode -Version Latest
function Assert-ClipSyncHash([string]$Path, [string]$Digest) {
    if ($Digest -cnotmatch '^[a-f0-9]{64}$' -or
        (Get-FileHash -LiteralPath $Path -Algorithm SHA256 -ErrorAction Stop).Hash -ne $Digest) {
        throw "SHA-256 mismatch for $Path"
    }
}

function Read-ClipSyncChecksums([string]$Path) {
    $expected = @{}
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line -cnotmatch '^([a-f0-9]{64})  (ClipSync\.exe|ClipSync-(Windows-x64\.zip|(Development|Store)-x64\.msix)|build\.json)$' -or
            $expected.ContainsKey($Matches[2])) { throw 'Malformed, unexpected or duplicate checksum.' }
        $expected[$Matches[2]] = $Matches[1]
    }
    if ($expected.Count -ne 4 -or !$expected['ClipSync.exe'] -or !$expected['build.json'] -or
        !$expected['ClipSync-Windows-x64.zip']) { throw 'Incomplete checksums.' }
    return $expected
}

function Assert-ClipSyncPackage($Package, $Identity) {
    if ($Package.Name -cne $Identity.name -or $Package.Publisher -cne $Identity.publisher -or
        $Package.PackageFamilyName -cne $Identity.familyName -or !$Identity.familyName -or
        $Package.SignatureKind -ne 'Store' -or $Package.IsDevelopmentMode -or
        $Package.Status -ne 'Ok' -or $Package.Architecture -ne 'X64' -or
        ([version]$Package.Version).ToString(3) -ne ([version]$Identity.version).ToString(3)) {
        throw 'Installation does not match the Store identity, signature kind, version, architecture or health.'
    }
}

function Assert-ClipSyncArchive([string]$Archive, [string]$ExeDigest) {
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        $executables = @($zip.Entries | Where-Object FullName -Match '\.(exe|com|dll|ps1|cmd|bat|msi|vbs|js|scr)$')
        if ($executables.Count -ne 1 -or $executables[0].FullName -cne 'ClipSync.exe') {
            throw 'Unexpected executable payload.'
        }
        foreach ($name in 'LICENSE','PRIVACY.md','CODE_OF_CONDUCT.md','THIRD_PARTY_NOTICES.md','licenses/dependencies.txt',
            'assets/fonts/LICENSE.txt','assets/fonts/Inter-LICENSE.txt','assets/icons/LICENSE','vendor/shortroom/LICENSE-MIT') {
            if (!$zip.GetEntry($name)) { throw "Missing $name in $Archive" }
        }
        $stream = $executables[0].Open()
        try {
            if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)) -ne $ExeDigest) {
                throw 'Archive executable differs from the release executable.'
            }
        } finally { $stream.Dispose() }
    } finally { $zip.Dispose() }
}
Export-ModuleMember -Function Assert-ClipSyncHash, Read-ClipSyncChecksums, Assert-ClipSyncPackage, Assert-ClipSyncArchive

# Run after packaging. All tampering happens in a disposable test directory.
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot/../scripts/Verification.psm1" -Force
. "$PSScriptRoot/../.github/identity.ps1"
function Assert-Rejected([scriptblock]$Action, [string]$Case) {
    try { & $Action | Out-Null } catch { return }
    throw "Accepted $Case"
}
$dist = (Resolve-Path "$PSScriptRoot/../dist").Path
$checks = Read-ClipSyncChecksums "$dist/SHA256SUMS.txt"
$dir = [IO.Directory]::CreateTempSubdirectory("clipsync-proof-").FullName
try {
    Copy-Item -LiteralPath "$dist/ClipSync.exe" -Destination $dir
    $candidate = Join-Path $dir 'ClipSync.exe'
    Assert-ClipSyncHash $candidate $checks['ClipSync.exe']
    $file = [IO.File]::Open($candidate, 'Open', 'ReadWrite')
    try {
        $file.Position = 4096
        $value = $file.ReadByte()
        $file.Position = 4096
        $file.WriteByte($value -bxor 1)
    } finally { $file.Dispose() }
    Assert-Rejected { Assert-ClipSyncHash $candidate $checks['ClipSync.exe'] } 'modified EXE'
    $list = "$dir/test.txt"
    $lines = [IO.File]::ReadAllLines("$dist/SHA256SUMS.txt")
    foreach ($bad in @($lines[0], 'bad', ('a' * 64 + '  ../ClipSync.exe'))) {
        [IO.File]::WriteAllLines($list, [string[]]($lines + $bad))
        Assert-Rejected { Read-ClipSyncChecksums $list } 'ambiguous checksum'
    }
    $id = [pscustomobject]@{name='Test.App';publisher='CN=Test';familyName='Test.App_test';version='1.0.0.0'}
    $fixture = [pscustomobject]@{Name=$id.name;Publisher=$id.publisher;PackageFamilyName=$id.familyName;
        Version='1.0.0.7';Architecture='X64';SignatureKind='Store';Status='Ok';IsDevelopmentMode=$false}
    Assert-ClipSyncPackage $fixture $id
    foreach ($key in 'Name','Publisher','PackageFamilyName','Architecture','Status','SignatureKind','Version','IsDevelopmentMode') {
        $copy = $fixture.PSObject.Copy()
        $copy.$key = switch ($key) {
            'Version' { '1.0.1.0' }
            'IsDevelopmentMode' { $true }
            default { 'untrusted' }
        }
        Assert-Rejected { Assert-ClipSyncPackage $copy $id } "wrong $key"
    }
    if (!(Get-Content "$PSScriptRoot/../store/identity.json" -Raw | ConvertFrom-Json).name) {
        Assert-Rejected { Get-ClipSyncIdentity -Store } 'unassigned Store identity'
    }
    Write-Output 'Integrity checks and negative controls passed.'
} finally {
    # These are the only two temporary files this test creates.
    foreach ($leaf in 'ClipSync.exe','test.txt') { [IO.File]::Delete((Join-Path $dir $leaf)) }
    [IO.Directory]::Delete($dir)
}

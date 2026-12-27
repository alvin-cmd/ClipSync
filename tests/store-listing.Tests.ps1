# Run with PowerShell 7. Network requests are replaced with a local fixture.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Import-Module (Join-Path $root 'scripts/StoreListing.psm1') -Force

function Assert-True([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw $Message }
}

function Assert-Throws([scriptblock]$Action, [string]$Message) {
    $threw = $false
    try { & $Action | Out-Null } catch { $threw = $true }
    Assert-True $threw $Message
}

$id = '9ABCDEFGHIJK'
$url = "https://apps.microsoft.com/detail/$id"
Assert-True ((Get-ClipSyncStoreUrl ("https://apps.microsoft.com/en-us/detail/$id" + '?hl=en-US')) -eq $url) 'Canonical URL mismatch'
foreach ($bad in @(
    "http://apps.microsoft.com/detail/$id",
    "https://apps.microsoft.com.evil.example/detail/$id",
    "https://apps.microsoft.com@evil.example/detail/$id",
    'https://apps.microsoft.com/detail/ClipSync',
    "https://apps.microsoft.com/detail/$id/extra"
)) {
    Assert-Throws { Get-ClipSyncStoreUrl $bad } "Accepted invalid URL $bad"
}
Assert-ClipSyncStorePage '<title>ClipSync - Shared Replays - Free download and install on Windows | Microsoft Store</title>'
Assert-Throws { Assert-ClipSyncStorePage '<title>Another app | Microsoft Store</title>' } 'Accepted another product'
Assert-Throws { Assert-ClipSyncStorePage '<html>Unavailable</html>' } 'Accepted missing title'
Assert-Throws { Set-ClipSyncReadmeSection 'missing markers' 'store-badge' 'test' } 'Accepted missing markers'

# The function shadows the web cmdlet only inside this test process.
$global:clipSyncFixtureTitle = 'ClipSync - Shared Replays - Free download and install on Windows | Microsoft Store'
$global:clipSyncFixtureUri = [uri]$url
function Invoke-WebRequest {
    param($Uri, $MaximumRedirection, $TimeoutSec)
    [pscustomobject]@{
        StatusCode = 200
        Content = "<html><title>$global:clipSyncFixtureTitle</title></html>"
        BaseResponse = [pscustomobject]@{
            RequestMessage = [pscustomobject]@{ RequestUri = $global:clipSyncFixtureUri }
        }
    }
}

$temp = Join-Path ([IO.Path]::GetTempPath()) ("clipsync-listing-test-" + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory((Join-Path $temp 'store/listing')) | Out-Null
try {
    $readmePath = Join-Path $temp 'README.md'
    @{productId=$id} | ConvertTo-Json | Set-Content (Join-Path $temp 'store/identity.json')
    $original = @'
<!-- store-badge:start -->
pending
<!-- store-badge:end -->
<!-- store-install:start -->
pending
<!-- store-install:end -->
[Portable ZIP](https://github.com/alvin-cmd/ClipSync/releases)
'@
    [IO.File]::WriteAllText($readmePath, $original)
    $scriptPath = Join-Path $root 'scripts/Set-StoreListingUrl.ps1'
    & $scriptPath -PublishedStoreUrl $url -RepositoryRoot $temp -WhatIf
    Assert-True ([IO.File]::ReadAllText($readmePath) -eq $original) 'WhatIf changed README'
    $global:clipSyncFixtureTitle = 'Other app | Microsoft Store'
    Assert-Throws { & $scriptPath -PublishedStoreUrl $url -RepositoryRoot $temp } 'Wrong title accepted'
    Assert-True ([IO.File]::ReadAllText($readmePath) -eq $original) 'Failed validation changed README'
    $global:clipSyncFixtureTitle = 'ClipSync - Shared Replays - Free download and install on Windows | Microsoft Store'
    Assert-Throws { & $scriptPath -PublishedStoreUrl 'https://apps.microsoft.com/detail/9ZZZZZZZZZZZ' -RepositoryRoot $temp } 'Wrong assigned product accepted'
    $global:clipSyncFixtureUri = [uri]'https://apps.microsoft.com/detail/9ZZZZZZZZZZZ'
    Assert-Throws { & $scriptPath -PublishedStoreUrl $url -RepositoryRoot $temp } 'Wrong product redirect accepted'
    $global:clipSyncFixtureUri = [uri]$url
    & $scriptPath -PublishedStoreUrl $url -RepositoryRoot $temp
    $result = [IO.File]::ReadAllText($readmePath)
    Assert-True ($result.Contains($url) -and $result.Contains('docs/links/store.svg')) 'Store link missing'
    Assert-True ($result.Contains('Portable ZIP')) 'Portable link lost'
    $record = Get-Content -Raw (Join-Path $temp 'store/listing/store-link.json') | ConvertFrom-Json
    Assert-True ($record.url -eq $url) 'Store link record mismatch'
    & $scriptPath -PublishedStoreUrl $url -RepositoryRoot $temp
    Assert-True ([IO.File]::ReadAllText($readmePath) -eq $result) 'Repeated activation changed README'
    Write-Output 'Store listing tests passed.'
} finally {
    # Delete only the unique directory created by this test.
    if ([IO.Path]::GetFileName($temp) -like 'clipsync-listing-test-*') {
        [IO.Directory]::Delete($temp, $true)
    }
}

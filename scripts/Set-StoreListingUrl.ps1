[CmdletBinding(SupportsShouldProcess)]
param(
    [Parameter(Mandatory)][string]$PublishedStoreUrl,
    [string]$RepositoryRoot = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'StoreListing.psm1') -Force
$url = Get-ClipSyncStoreUrl $PublishedStoreUrl
$identity = Get-Content -Raw (Join-Path $RepositoryRoot 'store/identity.json') | ConvertFrom-Json
if (!$identity.productId -or $url -cne "https://apps.microsoft.com/detail/$($identity.productId)") {
    throw 'The link must match the product ID assigned by Partner Center.'
}

# Check the public product page before changing the download link.
$page = Invoke-WebRequest -Uri $url -MaximumRedirection 5 -TimeoutSec 30
$finalUri = $page.BaseResponse.RequestMessage.RequestUri
if ($page.StatusCode -ne 200 -or $finalUri.Host -ne 'apps.microsoft.com') {
    throw 'The public Microsoft Store product page could not be verified.'
}
if ($finalUri.AbsolutePath -notmatch "/detail/$([regex]::Escape(($url -split '/')[-1]))/?$") {
    throw 'The Store redirected to a different product.'
}
Assert-ClipSyncStorePage $page.Content

$readmePath = Join-Path $RepositoryRoot 'README.md'
$recordPath = Join-Path $RepositoryRoot 'store/listing/store-link.json'
$readme = [IO.File]::ReadAllText($readmePath)
$badge = '  <a href="' + $url + '" title="Get ClipSync from the Microsoft Store"><img src="docs/links/store.svg" alt="Get ClipSync from the Microsoft Store"></a>'
$install = "Get ClipSync from the [Microsoft Store]($url) for managed installation and updates. The Store version requires Windows 10 version 2004 or later on x64."
$readme = Set-ClipSyncReadmeSection $readme 'store-badge' $badge
$readme = Set-ClipSyncReadmeSection $readme 'store-install' $install
$record = @{
    url = $url
    checkedUtc = [DateTime]::UtcNow.ToString('o')
} | ConvertTo-Json
if ($PSCmdlet.ShouldProcess($readmePath, "Activate verified public Store link $url")) {
    $encoding = [Text.UTF8Encoding]::new($false)
    [IO.File]::WriteAllText($readmePath, $readme, $encoding)
    [IO.File]::WriteAllText($recordPath, $record + [Environment]::NewLine, $encoding)
    Write-Output "Store download activated in README.md."
}

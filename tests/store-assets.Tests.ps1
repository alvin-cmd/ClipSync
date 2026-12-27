# Validate the actual files and copy limits used in the MSIX Store listing.
$ErrorActionPreference = 'Stop'
$listingDir = Join-Path (Split-Path -Parent $PSScriptRoot) 'store/listing'
$listing = Get-Content -Raw (Join-Path $listingDir 'listing.json') | ConvertFrom-Json
function Assert-True([bool]$Condition, [string]$Message) {
    if (!$Condition) { throw $Message }
}
function Get-PngSize([string]$Path) {
    $file = Get-Item -LiteralPath $Path
    Assert-True ($file.Length -le 50MB) "PNG exceeds Store file limit: $Path"
    $stream = [IO.File]::OpenRead($file.FullName)
    try {
        $header = [byte[]]::new(24)
        Assert-True ($stream.Read($header, 0, 24) -eq 24) "PNG header truncated: $Path"
        Assert-True ([Convert]::ToHexString($header[0..7]) -eq '89504E470D0A1A0A') "Not a PNG: $Path"
        Assert-True ([Text.Encoding]::ASCII.GetString($header, 12, 4) -eq 'IHDR') "Missing IHDR: $Path"
        $width = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($header, 16))
        $height = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($header, 20))
        return @($width, $height)
    } finally { $stream.Dispose() }
}

$identity = Get-Content -Raw (Join-Path $listingDir '../identity.json') | ConvertFrom-Json
Assert-True ($listing.productName -ceq $identity.displayName -and $listing.productId -ceq $identity.productId -and $listing.preferredPublisherDisplayName -ceq $identity.publisherDisplayName -and $listing.supportContact -ceq 'clipsync.support@gmail.com') 'Product or support contact mismatch'
Assert-True ((($listing.keywords -join ' ') -split '\s+').Count -le 21) 'Too many keyword words'
Assert-True ($listing.accessesPersonalInformation -eq $true) 'Personal information must be declared'
Assert-True ($listing.shortDescription.Length -le 270) 'Short description exceeds recommended limit'
Assert-True ($listing.features.Count -le 20 -and !($listing.features | Where-Object Length -GT 200)) 'Feature limits exceeded'
Assert-True ($listing.keywords.Count -le 7 -and !($listing.keywords | Where-Object Length -GT 40)) 'Keyword limits exceeded'
Assert-True ($listing.screenshots.Count -ge 1 -and $listing.screenshots.Count -le 10) 'Desktop screenshot count invalid'
foreach ($shot in $listing.screenshots) {
    $size = Get-PngSize (Join-Path $listingDir $shot.file)
    Assert-True ($size[0] -ge 1366 -and $size[1] -ge 768) "Desktop screenshot is too small: $($shot.file)"
    Assert-True ($shot.caption.Length -le 200) "Caption too long: $($shot.file)"
}
$tile = Get-PngSize (Join-Path $listingDir $listing.appTile)
Assert-True ($tile[0] -eq 300 -and $tile[1] -eq 300) 'App tile must be 300 by 300'
$poster = Get-PngSize (Join-Path $listingDir $listing.posterArt)
Assert-True ($poster[0] -eq 1440 -and $poster[1] -eq 2160) 'Poster must be 1440 by 2160'
$box = Get-PngSize (Join-Path $listingDir $listing.boxArt)
Assert-True ($box[0] -eq 2160 -and $box[1] -eq 2160) 'Box art must be 2160 by 2160'
Assert-True ($listing.developedBy -ceq $identity.publisherDisplayName) 'Developer name mismatch'
$hero = Get-PngSize (Join-Path $listingDir $listing.optionalHero)
Assert-True ($hero[0] -eq 1920 -and $hero[1] -eq 1080) 'Super hero art must be 1920 by 1080'
$description = Get-Content -Raw (Join-Path $listingDir $listing.descriptionFile)
Assert-True ($description.Length -le 10000) 'Description exceeds Store limit'
Assert-True ($description.StartsWith('ClipSync requires a separate replay recorder')) 'Recorder dependency must be disclosed first'
Assert-True (Test-Path -LiteralPath (Join-Path $listingDir $listing.certificationNotesFile)) 'Certification notes missing'
Write-Output 'Store listing and PNG checks passed.'

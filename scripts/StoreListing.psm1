function Get-ClipSyncStoreUrl {
    param([Parameter(Mandatory)][string]$Url)
    $pattern = '^https://apps\.microsoft\.com/(?:[a-z]{2}-[a-z]{2}/)?detail/(?<id>9[A-Z0-9]{11})(?:\?[^#]*)?$'
    if ($Url -notmatch $pattern) {
        throw 'Use the official HTTPS apps.microsoft.com/detail/<12-character product ID> URL.'
    }
    return "https://apps.microsoft.com/detail/$($Matches.id.ToUpperInvariant())"
}

function Assert-ClipSyncStorePage {
    param([Parameter(Mandatory)][string]$Html)
    $title = [regex]::Match($Html, '(?is)<title[^>]*>\s*(?<title>.*?)\s*</title>')
    if (!$title.Success) { throw 'The Store page did not return a product title.' }
    $name = [System.Net.WebUtility]::HtmlDecode($title.Groups['title'].Value)
    if ($name -notmatch '^ClipSync\s*[-–]\s*Shared Replays(?:\s*[-–|]|\s*$)') {
        throw 'The Store page does not identify ClipSync. Check the product URL.'
    }
}

function Set-ClipSyncReadmeSection {
    param(
        [Parameter(Mandatory)][string]$Readme,
        [Parameter(Mandatory)][string]$Section,
        [Parameter(Mandatory)][string]$Body
    )
    $start = '<!-- ' + $Section + ':start -->'
    $end = '<!-- ' + $Section + ':end -->'
    $pattern = '(?s)' + [regex]::Escape($start) + '.*?' + [regex]::Escape($end)
    if ([regex]::Matches($Readme, $pattern).Count -ne 1) {
        throw "Expected one $Section section in README.md."
    }
    $replacement = $start + [Environment]::NewLine + $Body + [Environment]::NewLine + $end
    return [regex]::Replace($Readme, $pattern, [System.Text.RegularExpressions.MatchEvaluator]{ param($match) $replacement })
}

Export-ModuleMember -Function Get-ClipSyncStoreUrl, Assert-ClipSyncStorePage, Set-ClipSyncReadmeSection

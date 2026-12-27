# Production must use the exact public identity from Partner Center.
function Get-ClipSyncIdentity([switch]$Store) {
    $id = Get-Content -Raw -LiteralPath "$PSScriptRoot/../store/identity.json" | ConvertFrom-Json
    if ($id.version -cnotmatch '^[1-9]\d{0,4}\.(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})\.0$' -or
        ($id.version.Split('.') | Where-Object { [int]$_ -gt 65535 })) {
        throw 'Invalid MSIX version. Use A.B.C.0 with A > 0 and components <= 65535.'
    }
    if ($id.publisherDisplayName -cne 'ClipSync' -or $id.displayName -cne 'ClipSync - Shared Replays') {
        throw 'The public publisher or reserved product name is incorrect.'
    }
    if ($Store) {
        if ($id.name -cnotmatch '^[A-Za-z0-9.-]{3,50}$' -or $id.name -eq 'ClipSync.Development' -or
            $id.publisher -notmatch '^CN=[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$' -or
            $id.familyName -cnotmatch ('^' + [regex]::Escape($id.name) + '_[0-9a-z]{13}$') -or
            $id.productId -cnotmatch '^[A-Z0-9]{12}$') {
            throw 'Missing or invalid Store identity. Copy the public Product identity from Partner Center into store/identity.json.'
        }
    } else {
        $id.name = 'ClipSync.Development'
        $id.publisher = 'CN=ClipSync Development'
        $id.familyName = $null
        $id.productId = $null
    }
    return $id
}

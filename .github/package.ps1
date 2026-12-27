#requires -Version 7.4
# Build the portable archive and the MSIX from one immutable release executable.
[CmdletBinding()]
param([switch]$Store)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/identity.ps1"
$id = Get-ClipSyncIdentity -Store:$Store
. "$PSScriptRoot/toolchain.ps1"
$commit = git rev-parse --verify HEAD
if ($LASTEXITCODE) { throw 'Missing source commit.' }
$dist = Join-Path $root 'dist'
[IO.Directory]::CreateDirectory($dist) | Out-Null
if (Get-ChildItem -LiteralPath $dist -Force) { throw 'Move prior output out of dist/ first.' }
$bundle = (New-Item -ItemType Directory -Path "target/stage-$([guid]::NewGuid().ToString('N'))").FullName
$exe = Join-Path $dist 'ClipSync.exe'
Copy-Item -LiteralPath 'target/release/clipsync.exe' -Destination $exe
$version = (Get-Item -LiteralPath $exe).VersionInfo
$metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-gnu
if ($LASTEXITCODE) { throw 'Cannot read Cargo metadata.' }
$packages = ($metadata | ConvertFrom-Json -AsHashtable).packages
$appVersion = ($packages | Where-Object name -eq 'clipsync').version
if ($version.ProductName -cne 'ClipSync' -or $version.ProductVersion -cne $appVersion -or
    $version.OriginalFilename -cne 'ClipSync.exe') { throw 'Wrong version resource.' }
Copy-Item -LiteralPath $exe, 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'PRIVACY.md', 'CODE_OF_CONDUCT.md' -Destination $bundle
foreach ($relative in 'assets/fonts/LICENSE.txt', 'assets/fonts/Inter-LICENSE.txt',
    'assets/icons/LICENSE', 'vendor/shortroom/LICENSE-MIT', 'vendor/shortroom/LICENSE-APACHE') {
    $target = Join-Path $bundle $relative
    [IO.Directory]::CreateDirectory((Split-Path $target)) | Out-Null
    Copy-Item -LiteralPath $relative -Destination $target
}

# Use only the runtime graph for this platform. Strip local checkout paths.
$tree = cargo tree --locked --edges normal --prefix none --format '{p} {l}'
if ($LASTEXITCODE) { throw 'Cannot list runtime dependencies.' }
[string[]]$tree = $tree -replace ' \(\*\)$', '' -replace '^(clipsync|shortroom) (v\S+) \(.+?\) ', '$1 $2 ' | Sort-Object -Unique
[Array]::Sort($tree, [StringComparer]::Ordinal)
$notices = (New-Item -ItemType Directory -Path (Join-Path $bundle 'licenses')).FullName
[IO.File]::WriteAllLines("$notices/dependencies.txt", $tree)
foreach ($package in $packages) {
    $name = $package.name
    $ver = $package.version
    if (!$package.source -or !($tree -like "$name v$ver *")) { continue }
    $base = Split-Path $package.manifest_path
    $files = @(Get-ChildItem -LiteralPath $base -File |
        Where-Object Name -Match '^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)([._-].*)?$')
    if ($name -eq 'epaint_default_fonts') {
        $files += Get-ChildItem -LiteralPath (Join-Path $base 'fonts') -File -Filter '*.txt'
    }
    # Some crates omit standalone licenses from the crates.io tarball.
    # Include the common Apache or Boost text for those packages.
    if (!$files -or $name -eq 'epaint_default_fonts') {
        if ($package.license -match 'Apache-2\.0') {
            $files += Get-Item -LiteralPath 'vendor/shortroom/LICENSE-APACHE'
        } elseif ($package.license -eq 'BSL-1.0') {
            $ryu = $packages | Where-Object name -eq 'ryu' | Select-Object -First 1
            $files += Get-Item -LiteralPath (Join-Path (Split-Path $ryu.manifest_path) 'LICENSE-BOOST')
        } else { throw "Review missing licenses for $name $ver ($($package.license))." }
    }
    $dir = New-Item -ItemType Directory -Path (Join-Path $notices "$name-$ver")
    $files | Copy-Item -Destination $dir
}

# Fixed path order, timestamps, attributes and stored bytes. No dependency
# on the compression library version or the local timezone.
$zip = Join-Path $dist 'ClipSync-Windows-x64.zip'
[string[]]$entries = Get-ChildItem -LiteralPath $bundle -Recurse -File | ForEach-Object {
    [IO.Path]::GetRelativePath($bundle, $_.FullName).Replace('\','/')
}
[Array]::Sort($entries, [StringComparer]::Ordinal)
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($entry in $entries) {
        $item = $archive.CreateEntry($entry, [IO.Compression.CompressionLevel]::NoCompression)
        $item.LastWriteTime = [DateTimeOffset]::FromUnixTimeSeconds(946684800)
        $item.ExternalAttributes = 0
        $stream = $item.Open()
        try {
            $inputFile = [IO.File]::OpenRead((Join-Path $bundle $entry))
            try { $inputFile.CopyTo($stream) } finally { $inputFile.Dispose() }
        } finally { $stream.Dispose() }
    }
} finally { $archive.Dispose() }

[xml]$manifest = Get-Content -Raw -LiteralPath 'store/AppxManifest.xml'
$manifest.Package.Identity.Name = $id.name
$manifest.Package.Identity.Publisher = $id.publisher
$manifest.Package.Identity.Version = $id.version
$manifestPath = Join-Path $bundle 'AppxManifest.xml'
$manifest.Save($manifestPath)
Copy-Item 'store/assets/*.png' -Destination "$bundle/assets"
# Limit indexing to artwork. Keep all scales in this single x64 package.
$index = [IO.Directory]::CreateDirectory("$bundle-index").FullName
$config = "$bundle-priconfig.xml"
Copy-Item "$bundle/assets" -Destination "$index/assets" -Recurse
& "$sdk/makepri.exe" createconfig /cf $config /dq en-US /o | Out-Null
if ($LASTEXITCODE) { throw 'MakePri createconfig failed.' }
[xml]$pri = Get-Content -LiteralPath $config -Raw
$pri.resources.RemoveChild($pri.resources.packaging) | Out-Null
$pri.Save([IO.Path]::GetFullPath($config))
& "$sdk/makepri.exe" new /pr $index /cf $config /mn $manifestPath /of "$bundle/resources.pri" /o | Out-Null
if ($LASTEXITCODE) { throw 'MakePri failed.' }
$channel = if ($Store) { 'Store' } else { 'Development' }
$msix = Join-Path $dist "ClipSync-$channel-x64.msix"
Get-ChildItem $bundle -File -Recurse | ForEach-Object { $_.LastWriteTimeUtc = [DateTime]::UnixEpoch.AddSeconds(946684800) }
& "$sdk/makeappx.exe" pack /o /h SHA256 /d $bundle /p $msix > "$bundle-pack.log"
if ($LASTEXITCODE) { Get-Content "$bundle-pack.log" -Tail 12; throw 'MakeAppx failed.' }
& "$PSScriptRoot/Normalize-Msix.ps1" -Path $msix

$record = Join-Path $dist 'build.json'
[ordered]@{
    repository = 'alvin-cmd/ClipSync'
    commit = $commit
    channel = $channel
    identity = $id
    appVersion = $appVersion
    executable = 'ClipSync.exe'
    exeSha256 = (Get-FileHash $exe).Hash.ToLowerInvariant()
    lockSha256 = (Get-FileHash 'Cargo.lock').Hash.ToLowerInvariant()
    rustc = (rustc -V)
    target = 'x86_64-pc-windows-gnu'
    gcc = (gcc -dumpfullversion)
    sdk = (Get-Item "$sdk/makeappx.exe").VersionInfo.FileVersion
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $record -Encoding utf8
$hashes = foreach ($file in $exe, $zip, $msix, $record) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path $file -Leaf)"
}
$hashes | Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -Encoding ascii
$hashes

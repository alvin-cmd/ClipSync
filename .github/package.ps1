# Run in a fresh checkout after cargo build --release --locked.
$ErrorActionPreference = 'Stop'
$dist = New-Item -ItemType Directory -Path dist
$bundle = New-Item -ItemType Directory -Path target/package-windows
$exe = Join-Path $dist 'ClipSync.exe'
Copy-Item -LiteralPath 'target/release/clipsync.exe' -Destination $exe
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductName -ne 'ClipSync') {
    throw 'Missing ClipSync version metadata.'
}
Copy-Item -LiteralPath $exe, 'LICENSE', 'THIRD_PARTY_NOTICES.md' -Destination $bundle
foreach ($relative in 'assets/fonts/LICENSE.txt', 'assets/fonts/Inter-LICENSE.txt',
    'assets/icons/LICENSE', 'vendor/shortroom/LICENSE-MIT', 'vendor/shortroom/LICENSE-APACHE') {
    $target = Join-Path $bundle $relative
    New-Item -ItemType Directory -Path (Split-Path $target) -Force | Out-Null
    Copy-Item -LiteralPath $relative -Destination $target
}

# Include notices from the exact Cargo packages used by the Windows application.
$tree = cargo tree --locked --edges normal --prefix none --format '{p} {l}'
if ($LASTEXITCODE) { throw 'Could not list runtime dependencies.' }
$tree = $tree -replace ' \(\*\)$', '' | Sort-Object -Unique
$metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc
if ($LASTEXITCODE) { throw 'Could not read Cargo metadata.' }
$packages = ($metadata | ConvertFrom-Json -AsHashtable).packages
$notices = New-Item -ItemType Directory -Path (Join-Path $bundle 'licenses')
$tree | Set-Content -Encoding utf8 -LiteralPath (Join-Path $notices 'dependencies.txt')
foreach ($package in $packages) {
    $name = $package.name
    $version = $package.version
    if (!$package.source -or !($tree -like "$name v$version *")) { continue }
    $files = @(Get-ChildItem -LiteralPath (Split-Path $package.manifest_path) -File |
        Where-Object Name -Match '^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)([._-].*)?$')
    if ($name -eq 'epaint_default_fonts') {
        $fonts = Join-Path (Split-Path $package.manifest_path) 'fonts'
        $files += Get-ChildItem -LiteralPath $fonts -File -Filter '*.txt'
    }
    if (!$files) {
        Write-Warning "No standalone license file for $name $version ($($package.license))"
        continue
    }
    $dir = New-Item -ItemType Directory -Path (Join-Path $notices "$name-$version")
    $files | Copy-Item -Destination $dir
}

$zip = Join-Path $dist 'ClipSync-Windows-x64.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($bundle.FullName, $zip)
$hashes = foreach ($file in $exe, $zip) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path $file -Leaf)"
}
$hashes | Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -Encoding ascii

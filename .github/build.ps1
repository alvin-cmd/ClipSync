#requires -Version 7.4
[CmdletBinding()]
param([switch]$Store, [switch]$Test, [switch]$ExeOnly)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/identity.ps1"
$identity = Get-ClipSyncIdentity -Store:$Store
. "$PSScriptRoot/toolchain.ps1"
$commit = git rev-parse --verify HEAD
if ($LASTEXITCODE -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Build from a Git checkout.' }
if ($Store -and (git status --porcelain)) { throw 'Store builds require a clean checkout.' }
if ($env:GITHUB_ACTIONS -and $env:GITHUB_SHA -ne $commit) { throw 'Wrong source commit.' }
if ($Test) {
    cargo fmt --all -- --check
    if ($LASTEXITCODE) { throw 'Rust formatting failed.' }
}
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Release build failed.' }
if ($ExeOnly) {
    Get-FileHash target/release/clipsync.exe
    return
}
if ($Test) {
    cargo clippy --release --locked --all-targets -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy failed.' }
    cargo test --release --locked
    if ($LASTEXITCODE) { throw 'Release tests failed.' }
    $messages = cargo test --release --locked --bin clipsync --no-run --message-format json
    if ($LASTEXITCODE) { throw 'Cannot locate packaged probe.' }
    $probe = $messages | ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.profile.test -and $_.target.name -eq 'clipsync' -and $_.executable }
    if (@($probe).Count -ne 1) { throw 'Missing test executable.' }
    $probe.executable | Set-Content -LiteralPath 'target/unit-executable.txt' -Encoding utf8BOM
}
& "$PSScriptRoot/package.ps1" -Store:$Store
& "$PSScriptRoot/test-package.ps1" -Store:$Store

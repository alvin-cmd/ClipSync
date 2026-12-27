#requires -Version 7.4
# Dot-source from the repository root. Downloads and caches live under target/.
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64') {
    throw 'Use an x64 Windows host.'
}
$root = (Resolve-Path "$PSScriptRoot/..").Path
if ($PWD.Path -cne $root) { throw 'Run this from the root of the ClipSync repository.' }
$tools = Join-Path $root 'target/tools'
[IO.Directory]::CreateDirectory($tools) | Out-Null
$env:CARGO_HOME = Join-Path $tools 'cargo'
$env:RUSTUP_HOME = Join-Path $tools 'rustup'
$env:RUSTUP_TOOLCHAIN = '1.101.0-x86_64-pc-windows-gnu'
$env:PATH = "$tools\mingw64\bin;$env:CARGO_HOME\bin;$env:PATH"
$sdk = Join-Path $tools 'sdk/bin/10.0.26100.0/x64'
$artifacts = @(
    @('rustup-init.exe', 'https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-pc-windows-gnu/rustup-init.exe',
      '3363f8d4543cb7fc4fccd01acfd3cab48d17d6c2243e4fd8e8cc82db71ad5def'),
    @('winlibs.zip', 'https://github.com/brechtsanders/winlibs_mingw/releases/download/16.2.0posix-23.1.3-14.0.0-ucrt-r3/winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64ucrt-14.0.0-r3.zip',
      '3c69305081e4a647144339a936244fcf7d3d9e558319e1ad7be2cd2886d4b6a1'),
    @('sdk.zip', 'https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.buildtools/10.0.26100.9457/microsoft.windows.sdk.buildtools.10.0.26100.9457.nupkg',
      '4c2e0d85f3490e7f7c065c35b4c47fe913b1bc9627e9711ae349b2cdc7edc791')
)
foreach ($item in $artifacts) {
    $file, $url, $digest = $item
    $path = Join-Path $tools $file
    if (!(Test-Path -LiteralPath $path)) {
        Invoke-WebRequest $url -OutFile "$path.partial" -MaximumRetryCount 3 -ProgressAction SilentlyContinue
        Move-Item -LiteralPath "$path.partial" -Destination $path
    }
    if ((Get-FileHash -LiteralPath $path).Hash -ne $digest) { throw "Unexpected SHA-256 for $file" }
}
if (!(Test-Path "$tools/mingw64/bin/gcc.exe")) {
    [IO.Compression.ZipFile]::ExtractToDirectory("$tools/winlibs.zip", $tools)
}
# This private GCC distribution auto-links a second, conflicting application
# manifest. Only the project's asInvoker / per-monitor DPI manifest should ship.
$fallback = "$tools/mingw64/x86_64-w64-mingw32/lib/default-manifest.o"
if (Test-Path -LiteralPath $fallback) {
    Rename-Item -LiteralPath $fallback -NewName 'default-manifest.o.unused'
}
if (!(Test-Path "$sdk/makeappx.exe")) {
    [IO.Compression.ZipFile]::ExtractToDirectory("$tools/sdk.zip", "$tools/sdk")
}
if (!(Test-Path "$env:RUSTUP_HOME/toolchains/$env:RUSTUP_TOOLCHAIN/bin/rustc.exe")) {
    $env:RUSTUP_INIT_SKIP_PATH_CHECK = 'yes'
    & "$tools/rustup-init.exe" -y --no-modify-path --default-host x86_64-pc-windows-gnu --default-toolchain 1.101.0 --profile minimal -c clippy,rustfmt
    if ($LASTEXITCODE) { throw 'Rust installation failed.' }
}
$env:SOURCE_DATE_EPOCH = '946684800'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_TERM_COLOR = 'never'
$env:CARGO_TARGET_DIR = Join-Path $root 'target'
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$root=/clipsync",
    "--remap-path-prefix=$env:CARGO_HOME=/cargo",
    '-Clink-arg=-Wl,--no-insert-timestamp',
    '-Clink-arg=-static'
) -join [char]31
if ((rustc -Vv) -notcontains 'host: x86_64-pc-windows-gnu' -or
    (rustc -V) -notlike 'rustc 1.101.0 (4fe83d837 *' -or (gcc -dumpfullversion) -ne '16.2.0') {
    throw 'Unexpected release toolchain.'
}

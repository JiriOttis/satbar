# Build and verify exactly the files that go into a Windows x64 release.
[CmdletBinding()]
param([string]$Tag)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$platform = 'x86_64-pc-windows-msvc'
$utf8 = [System.Text.UTF8Encoding]::new($false)
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --format-version 1 --locked --filter-platform $platform
    if ($LASTEXITCODE) { throw 'Cannot read Cargo metadata' }
    $metadata = $metadata | ConvertFrom-Json
    $app = $metadata.packages | Where-Object { $_.name -eq 'satbar' }
    $version = $app.version
    if ($version -notmatch '^\d+\.\d+\.\d+$' -or ($PSBoundParameters.ContainsKey('Tag') -and $Tag -cne "v$version")) {
        throw "Expected release tag v$version, got '$Tag'"
    }
    $stem = "Satbar-$version-windows-x64"
    $target = $metadata.target_directory
    $dist = Join-Path $PWD 'dist'
    $stage = Join-Path $target "package\$stem"
    $null = New-Item -ItemType Directory -Force -Path $stage, $dist
    $sysroot = rustc --print sysroot
    if ($LASTEXITCODE) { throw 'Cannot locate Rust toolchain' }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }

    # Use the static MSVC runtime. Remap local paths embedded by Rust panic sites.
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        '-Ctarget-feature=+crt-static'
        '-Clink-arg=/Brepro'
        "--remap-path-prefix=$HOME=/home"
        "--remap-path-prefix=$PWD=/satbar"
        "--remap-path-prefix=$cargoHome=/cargo"
        "--remap-path-prefix=$sysroot=/rust"
    ) -join [char]31
    cargo build --release --locked --target $platform
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $source = Join-Path $target "$platform\release\satbar.exe"
    $exe = Join-Path $stage 'Satbar.exe'
    Copy-Item -LiteralPath $source -Destination $exe -Force
    $info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
    if ($info.ProductName -cne 'Satbar' -or $info.ProductVersion -cne $version) {
        throw 'Executable metadata does not match Cargo.toml'
    }
    $bytes = [IO.File]::ReadAllBytes($exe)
    $pe = [BitConverter]::ToInt32($bytes, 60)
    if ([BitConverter]::ToUInt16($bytes, $pe + 4) -ne 0x8664) { throw 'Expected an x64 executable' }
    $binary = [Text.Encoding]::ASCII.GetString($bytes)
    if ($binary -match 'VCRUNTIME[0-9_]+\.dll' -or $binary.Contains($HOME) -or $binary.Contains($PWD.Path)) {
        throw 'Release contains an unexpected runtime import or local path'
    }
    Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $stage 'LICENSE.txt') -Force
    Copy-Item -LiteralPath 'docs\quick-start.txt' -Destination (Join-Path $stage 'README.txt') -Force

    # Include the license shipped by each linked crate, using its exact locked version.
    $tree = cargo tree --locked --target $platform --edges normal --prefix none --no-dedupe --format '{p}'
    if ($LASTEXITCODE) { throw 'Cannot read linked dependencies' }
    $licenses = [Text.StringBuilder]::new()
    [void]$licenses.AppendLine("Satbar $version - third-party software notices")
    [void]$licenses.AppendLine("Rust standard library notices are in RUST-LICENSES.html.")
    foreach ($line in ($tree | Sort-Object -Unique)) {
        if ($line -match '^satbar v') { continue }
        $crate = @($metadata.packages | Where-Object { "$($_.name) v$($_.version)" -ceq $line })
        if ($crate.Count -ne 1) { throw "Cannot resolve dependency $line" }
        $dep = $crate[0]
        if ($dep.license -notmatch '^(BSD-[23]-Clause|MIT|MIT OR Apache-2.0|Zlib OR Apache-2.0 OR MIT|Unlicense OR MIT)$') {
            throw "Review license for $line ($($dep.license))"
        }
        $dir = Split-Path -Parent $dep.manifest_path
        $notice = @('LICENSE-MIT', 'LICENSE') | ForEach-Object { Join-Path $dir $_ } |
            Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if (!$notice) { throw "License missing for $line" }
        [void]$licenses.AppendLine().AppendLine("=== $line ===").AppendLine()
        [void]$licenses.AppendLine([IO.File]::ReadAllText($notice).Trim())
    }
    [IO.File]::WriteAllText((Join-Path $stage 'THIRD-PARTY-NOTICES.txt'), $licenses.ToString(), $utf8)
    Copy-Item -LiteralPath (Join-Path $sysroot 'share\doc\rust\COPYRIGHT-library.html') -Destination (Join-Path $stage 'RUST-LICENSES.html') -Force

    # Package an explicit file list so a stale build or local setting can't slip in.
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $names = @('Satbar.exe', 'README.txt', 'LICENSE.txt', 'THIRD-PARTY-NOTICES.txt', 'RUST-LICENSES.html')
    $archive = Join-Path $dist "$stem.zip"
    $temp = Join-Path $target ("package\" + [guid]::NewGuid().ToString() + '.zip')
    $zip = [IO.Compression.ZipFile]::Open($temp, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $names) {
            $entry = $zip.CreateEntry($name, [IO.Compression.CompressionLevel]::Optimal)
            $entry.LastWriteTime = [DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
            $data = [IO.File]::ReadAllBytes((Join-Path $stage $name))
            $stream = $entry.Open()
            try { $stream.Write($data, 0, $data.Length) }
            finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }

    $zip = [IO.Compression.ZipFile]::OpenRead($temp)
    try {
        if ($zip.Entries.Count -ne $names.Count) { throw 'Unexpected release contents' }
        foreach ($name in $names) {
            $stream = $zip.GetEntry($name).Open()
            try { $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
            finally { $stream.Dispose() }
            if ($actual -ne (Get-FileHash -LiteralPath (Join-Path $stage $name) -Algorithm SHA256).Hash) {
                throw "Corrupt archive entry $name"
            }
        }
    } finally { $zip.Dispose() }
    Move-Item -LiteralPath $temp -Destination $archive -Force
    $digest = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS.txt'), "$digest  $stem.zip" + [char]10, $utf8)
    Write-Output "Verified $archive"
    Write-Output "SHA-256 $digest"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}

# Builds "Undertone Setup.exe". Needs Rust, Inno Setup 6 and the ffmpeg that
# "winget install Gyan.FFmpeg" installs.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

function Find-First($what, $places) {
    $found = Get-Item $places -ErrorAction SilentlyContinue | Select-Object -Last 1
    if (-not $found) { throw "$what was not found." }
    $found.FullName
}

$cargo = Find-First 'Rust' "$env:USERPROFILE\.cargo\bin\cargo.exe"
$inno = Find-First 'Inno Setup 6' @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")
$ffmpeg = Find-First 'ffmpeg' "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\Gyan.FFmpeg_*\ffmpeg-*"

# Some build tools fail in very long folder paths, so build in a short one.
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "$env:TEMP\undertone-build" }

# Rust writes source paths into the program. Shorten them, so the folders and the
# user name of whoever builds it are not in there. The last match wins.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=home",
    "--remap-path-prefix=$root=undertone",
    "--remap-path-prefix=$env:CARGO_TARGET_DIR=build"
) -join [char]0x1f
& $cargo build --release --bin undertone --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'The app did not build.' }

$app = "$env:CARGO_TARGET_DIR\release\undertone.exe"
& $inno /Qp "/DAppExe=$app" "/DFfmpeg=$ffmpeg" "$PSScriptRoot\undertone.iss"
if ($LASTEXITCODE) { throw 'The setup file did not build.' }
Copy-Item $app "$root\Undertone.exe"

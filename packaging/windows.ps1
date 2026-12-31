# From the repository root, after cargo build --release --locked in apps/desktop:
# ./packaging/windows.ps1
$ErrorActionPreference = 'Stop'
$desktop = Join-Path $PSScriptRoot '../apps/desktop'
$binary = Join-Path $desktop 'target/release/ritmera.exe'
$output = Join-Path $desktop 'target/Ritmera-Windows-x64.exe'
if (!(Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw "Missing release build: $binary"
}

$manifest = Get-Content -LiteralPath (Join-Path $desktop 'Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"') {
    throw 'Expected a numeric package version in Cargo.toml'
}
$version = $Matches[1]

# Chocolatey may have installed NSIS after the CI shell inherited PATH.
$compiler = Get-Command makensis.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($compiler) {
    $makensis = $compiler.Source
} else {
    $makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS/makensis.exe'
    if (!(Test-Path -LiteralPath $makensis)) { throw 'Install NSIS 3 first.' }
}

& $makensis /WX "/DVERSION=$version" (Join-Path $PSScriptRoot 'windows/installer.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE" }
Get-Item -LiteralPath $output

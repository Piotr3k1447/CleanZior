# Buduje wydanie: dist\CleanZior-portable.exe i dist\CleanZior-instalator.exe
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:PATH += ";$env:USERPROFILE\.cargo\bin" }
# Bez ścieżek z tego komputera w plikach exe.
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE\.cargo=cargo --remap-path-prefix=$env:USERPROFILE\.rustup=rustup --remap-path-prefix=$PSScriptRoot=src"
cargo build --release --bin CleanZior; if ($LASTEXITCODE) { exit 1 }
cargo build --release --features setup --bin CleanZior-instalator; if ($LASTEXITCODE) { exit 1 }
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\CleanZior.exe dist\CleanZior-portable.exe
Copy-Item target\release\CleanZior-instalator.exe dist\
Get-FileHash dist\*.exe | ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" }

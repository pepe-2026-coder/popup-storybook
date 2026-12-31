#requires -Version 7.0
# Build from source. Keep executables under rust/target so pbook.ps1 can find them.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$rust = Join-Path $PSScriptRoot '纸上漫游/rust'
$web = Join-Path $rust 'web-decoder'

Push-Location -LiteralPath $web
try {
    cargo build --release --locked --target wasm32-unknown-unknown --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'WebAssembly build failed. Check rustup target list --installed.' }
    Copy-Item -LiteralPath 'target/wasm32-unknown-unknown/release/decoder.wasm' -Destination 'decoder.wasm' -Force
} finally {
    Pop-Location
}

Push-Location -LiteralPath $rust
try {
    cargo build --release --locked --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'PBook native build failed.' }
} finally {
    Pop-Location
}

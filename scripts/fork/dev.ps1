# Run PhotoCraft from source, as fast as possible to rebuild (fork tooling, see FORK.md).
# Usage: .\scripts\fork\dev.ps1 [extra photocraft arguments]
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..\..")
# Own settings folder: never shares state with (or forwards to) an installed PhotoCraft.
$env:PHOTOCRAFT_CONFIG_DIR = Join-Path $PWD "target\dev-config"
cargo run -p photocraft -- --new-instance @args

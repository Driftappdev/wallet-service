$ErrorActionPreference = 'Stop'

Write-Host '[smoke] start'
if (Test-Path '.\VERSION') {
  Write-Host ('[smoke] version=' + (Get-Content -Raw '.\VERSION').Trim())
}

cargo check --all-targets
cargo test --all-targets --no-run

Write-Host '[smoke] ok'

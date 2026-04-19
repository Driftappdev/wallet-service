param(
  [string]$DatabaseUrl = $env:DATABASE_URL
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path '.\migrations')) {
  Write-Host '[migrate] no migrations directory; nothing to run'
  exit 0
}

if ([string]::IsNullOrWhiteSpace($DatabaseUrl)) {
  throw '[migrate] DATABASE_URL is required'
}

$psql = Get-Command psql -ErrorAction SilentlyContinue
if (-not $psql) {
  throw '[migrate] psql is required in PATH'
}

$files = Get-ChildItem '.\migrations' -Filter *.sql | Sort-Object Name
if (-not $files) {
  Write-Host '[migrate] no .sql migration files'
  exit 0
}

foreach ($f in $files) {
  Write-Host "[migrate] applying $($f.Name)"
  & psql $DatabaseUrl '-v' 'ON_ERROR_STOP=1' '-f' $f.FullName
}

Write-Host '[migrate] done'

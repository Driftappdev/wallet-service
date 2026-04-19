#!/usr/bin/env bash
set -euo pipefail

if [[ ! -d migrations ]]; then
  echo "[migrate] no migrations directory; nothing to run"
  exit 0
fi

if [[ -z "${DATABASE_URL:-}" ]]; then
  echo "[migrate] DATABASE_URL is required"
  exit 1
fi

if ! command -v psql >/dev/null 2>&1; then
  echo "[migrate] psql is required in PATH"
  exit 1
fi

shopt -s nullglob
files=(migrations/*.sql)
if [[ ${#files[@]} -eq 0 ]]; then
  echo "[migrate] no .sql migration files"
  exit 0
fi

for f in "${files[@]}"; do
  echo "[migrate] applying $f"
  psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f "$f"
done

echo "[migrate] done"

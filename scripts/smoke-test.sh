#!/usr/bin/env bash
set -euo pipefail

echo "[smoke] start"

if [[ -f VERSION ]]; then
  echo "[smoke] version=$(cat VERSION)"
fi

cargo check --all-targets
cargo test --all-targets --no-run

echo "[smoke] ok"

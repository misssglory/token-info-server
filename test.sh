#!/usr/bin/env bash
# Developer-only direct lookup (starts Rust process). For a running server use ./ctl.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
if [[ $# -eq 0 ]]; then
  echo 'Usage: ./test.sh TOKEN_ADDRESS [--chain CHAIN] [other CLI flags]' >&2
  echo 'For live server queries: ./ctl TOKEN_ADDRESS [--chain CHAIN], or ./ctl --query SYMBOL' >&2
  exit 2
fi
exec cargo run --quiet -- "$@"

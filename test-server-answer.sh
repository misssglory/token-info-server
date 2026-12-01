#!/usr/bin/env bash
# Query the already-running TCP server. --chain is forwarded as a JSON field.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$here/ctl" "$@"

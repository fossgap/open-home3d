#!/bin/bash
set -euo pipefail
app=${1:-target/release/open-home3d}
result=${2:-target/performance}
exec python3 "$(dirname "$0")/test-benchmarks.py" "$app" --out "$result" --drag-only "${@:3}"

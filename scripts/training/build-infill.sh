#!/usr/bin/env bash
# Build infill + repair pairs by deleting lines from corpus apps that compile.
# Needs a built `ckc`: every mutation is checked, and the repair examples carry
# the diagnostics the compiler actually emitted for them.
set -euo pipefail
cd "$(dirname "$0")"
exec python3 python/build_infill.py "$@"

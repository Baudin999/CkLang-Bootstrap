#!/usr/bin/env bash
#
# tictactoe.sh — play tic-tac-toe against the trained CkLang model.
#
# Launches the 100%-CkLang interactive TUI at tests/corpus/ml_tictactoe with the
# driver's --interactive stdin flag attached, so the app reads your keypresses
# (fd 0) inside the Alpine container. You place a mark with the keys 1-9:
#
#     1 | 2 | 3
#     4 | 5 | 6
#     7 | 8 | 9
#
# (digit + Enter — line-buffered; raw single-keypress needs termios the floor
# deliberately lacks). The AI responds with the trained tensor_ttt policy
# (frozen conjunction features -> trained margin head -> argmax over legal
# cells): tactically sharp, honestly weak in quiet openings — it is the trained
# model, not perfect-play search.
#
# Uses the WORKSPACE ckc (src/rust/target/debug/ckc), building it with cargo if
# absent — never the deployed ~/.local/bin/ckc, which can lag the source tree.
# Override with $CKC only to another trusted build.
#
# Usage:   ./scripts/tictactoe.sh
# Env:     CKC=<path>   override the compiler binary (must be a trusted build)

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CKC="${CKC:-$REPO_ROOT/src/rust/target/debug/ckc}"
GAME_DIR="$REPO_ROOT/tests/corpus/ml_tictactoe"

# The workspace compiler, built from cargo if absent (never the deployed copy).
if [ ! -x "$CKC" ]; then
  echo "workspace ckc not found at $CKC" >&2
  echo "building it (cargo build -p ckc) — one-time, ~1-2 min on a cold cache…" >&2
  ( cd "$REPO_ROOT/src/rust" && cargo build -p ckc ) || {
    echo "ckc build failed" >&2
    exit 3
  }
fi

# Docker: the ck runtime executes the app inside an Alpine container.
if ! command -v docker >/dev/null 2>&1; then
  echo "docker not found on PATH — the ck runtime runs the app in an Alpine container." >&2
  exit 3
fi
if ! docker info >/dev/null 2>&1; then
  echo "docker is installed but not responding (daemon down, or missing permission)." >&2
  exit 3
fi

# --interactive attaches this terminal's stdin to the container process so the
# CkLang app can read your 1-9 keypresses. --work gives the run its own
# bind-mount subdir. The app's exit code is propagated verbatim.
exec "$CKC" --work tictactoe run "$GAME_DIR" --interactive

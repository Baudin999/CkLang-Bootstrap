#!/usr/bin/env bash
#
# tictactoe.sh — play tic-tac-toe against the self-play-learned CkLang agent.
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
# deliberately lacks). At launch the app LEARNS the game by self-play (5
# exploring-starts tabular negamax Q-learning sweeps, ~1 s) and then responds with
# the learned greedy policy (argmax over legal cells of the Q-row). The agent
# converges to PERFECT play — it never loses, so you draw at best.
#
# Uses the WORKSPACE ckc (src/rust/target/debug/ckc), building it with cargo if
# absent — never the deployed ~/.local/bin/ckc, which can lag the source tree.
# Override with $CKC only to another trusted build.
#
# NOT a candidate for the bootstrap pin (scripts/.env), deliberately: this is a
# BOOTSTRAP-SURFACE tool. It drives `tests/corpus/ml_tictactoe`, which is the
# bootstrap's own oracle, and it wants the FRESHEST bootstrap build precisely
# so a stale binary cannot lag the source it exists to exercise — the opposite
# of what a pin is for. It travels with `src/rust` and `tests/corpus/` when the
# bootstrap moves to its own repo; it does not move onto `bin/ckc-bootstrap-v*`.
#
# Usage:   ./scripts/tictactoe.sh
# Env:     CKC=<path>   override the compiler binary (must be a trusted build)

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CKC_OVERRIDE="${CKC:-}"   # non-empty only if the caller set $CKC to a trusted build
CKC="${CKC:-$REPO_ROOT/src/rust/target/debug/ckc}"
GAME_DIR="$REPO_ROOT/tests/corpus/ml_tictactoe"

# The workspace compiler. Always `cargo build -p ckc` (incremental — near-instant
# when up to date): a binary that merely EXISTS can be stale — built before the
# --interactive flag landed — and would then fail with "unknown flag
# `--interactive`". Rebuilding on every launch guarantees the binary matches the
# source tree. Skipped only when $CKC was overridden to a trusted external build.
if [ -z "$CKC_OVERRIDE" ]; then
  echo "building the workspace ckc (cargo build -p ckc)…" >&2
  ( cd "$REPO_ROOT/src/rust" && cargo build -p ckc ) || {
    echo "ckc build failed" >&2
    exit 3
  }
fi
if [ ! -x "$CKC" ]; then
  echo "ckc not found at $CKC" >&2
  exit 3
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

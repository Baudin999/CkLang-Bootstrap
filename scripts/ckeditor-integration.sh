#!/usr/bin/env bash
# Build the `ck-highlight` syntax-highlighting helper and install it where
# the bootstrap CkEditor (~/Projects/CkEditor) looks for it.
#
# CkEditor highlights .ck / .ckh / .cktest files by spawning this binary,
# piping the buffer to its stdin, and reading back `<start> <len> <class>`
# token spans. It is NOT an LSP — just the real ck_lex lexer behind a tiny
# stdin->stdout protocol. The protocol/class contract lives in
# crates/ck_highlight/src/main.rs.
#
# Install location (the editor probes these in order; override at the
# editor side with CK_HIGHLIGHT_BIN):
#   $CK_HIGHLIGHT_BIN                              (explicit override)
#   $XDG_DATA_HOME/ckeditor/bin/ck-highlight       (this script's target)
#   ~/.local/share/ckeditor/bin/ck-highlight       (XDG default fallback)
#   ck-highlight                                   (PATH)

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
RUST_ROOT="$REPO_ROOT/src/rust"

DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
INSTALL_DIR="$DATA_HOME/ckeditor/bin"
INSTALL_PATH="$INSTALL_DIR/ck-highlight"

cd "$RUST_ROOT"

echo "ckeditor-integration: building ck-highlight (release)…"
cargo build --release -p ck_highlight

BUILT="$RUST_ROOT/target/release/ck-highlight"
if [[ ! -x "$BUILT" ]]; then
  echo "error: expected binary not found at $BUILT" >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
install -m 0755 "$BUILT" "$INSTALL_PATH"

SIZE="$(du -h "$INSTALL_PATH" | cut -f1)"
echo "ckeditor-integration: installed $INSTALL_PATH ($SIZE)"
echo
echo "CkEditor picks this up automatically for .ck / .ckh / .cktest files."
echo "To use a different build, set CK_HIGHLIGHT_BIN=/path/to/ck-highlight."

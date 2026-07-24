#!/usr/bin/env bash
# Install the CkLang extension into Zed as a dev extension — no clicking, no
# commit/rev dance. This replicates exactly what Zed's "install dev extension"
# action does on disk:
#
#   1. run the grammar quality gate (334-file corpus, zero error nodes)
#   2. compile the tree-sitter grammar to wasm with Zed's OWN wasi-sdk
#      toolchain (~/.local/share/zed/extensions/build/wasi-sdk) → grammars/cklang.wasm
#   3. symlink this directory into ~/.local/share/zed/extensions/installed/cklang
#
# Zed rescans the installed dir on launch (the dir's mtime beats index.json),
# reads extension.toml, marks the symlinked entry as a dev extension, and loads
# the precompiled wasm — so the extension.toml grammar `rev` is NOT consulted
# on this path; it only matters for the UI-driven "install dev extension" flow.
#
# Re-run after any grammar or query change, then restart Zed (or run
# `zed: reload extensions` / reopen the .ck buffer).
set -euo pipefail

ext_dir="$(cd "$(dirname "$0")" && pwd)"
grammar_dir="$(cd "$ext_dir/../tree-sitter-cklang" && pwd)"
zed_data="${ZED_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/zed}"
zed_ext="$zed_data/extensions"
installed="$zed_ext/installed/cklang"

# ── 1. quality gate: never install a grammar that has drifted ─────────────
if command -v tree-sitter >/dev/null; then
  echo "── gate: parsing the full corpus…"
  "$grammar_dir/check-corpus.sh"
else
  echo "WARNING: tree-sitter CLI not found — skipping the corpus gate and" >&2
  echo "         using the committed src/parser.c as-is." >&2
fi

# ── 2. compile the grammar to wasm with Zed's toolchain ───────────────────
wasi_sdk="${WASI_SDK_PATH:-$zed_ext/build/wasi-sdk}"
clang="$wasi_sdk/bin/clang"
if [ ! -x "$clang" ]; then
  echo "error: no wasi-sdk at $wasi_sdk" >&2
  echo "  Zed downloads it the first time it compiles any dev extension;" >&2
  echo "  either open Zed and install any dev extension once, or point" >&2
  echo "  WASI_SDK_PATH at a wasi-sdk installation." >&2
  exit 2
fi

mkdir -p "$ext_dir/grammars"
echo "── compiling grammars/cklang.wasm…"
"$clang" -fPIC -shared -Os \
  -Wl,--export=tree_sitter_cklang \
  -o "$ext_dir/grammars/cklang.wasm" \
  -I "$grammar_dir/src" \
  "$grammar_dir/src/parser.c" 2> >(grep -v 'not yet stable' >&2 || true)

# ── 3. link the extension into Zed's installed dir ────────────────────────
mkdir -p "$zed_ext/installed"
if [ -e "$installed" ] && [ ! -L "$installed" ]; then
  # a real directory only exists here if Zed materialized a registry install;
  # refuse to delete anything that doesn't identify itself as this extension
  if grep -q '^id = "cklang"' "$installed/extension.toml" 2>/dev/null; then
    rm -rf "$installed"
  else
    echo "error: $installed exists and is not the cklang extension — not touching it" >&2
    exit 3
  fi
fi
ln -sfn "$ext_dir" "$installed"
touch "$zed_ext/installed"   # ensure the rescan trigger beats index.json

echo "── installed: $installed -> $ext_dir"
echo "Restart Zed (or 'zed: reload extensions'), then open any .ck/.ckh file."
echo "For the full lineage palette, add the theme_overrides block from README.md"
echo "to your Zed settings.json."

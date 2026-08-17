#!/usr/bin/env bash
# Open a corpus app in CkEditor — the error-tooling loop's front door.
#
#   scripts/editor.sh            # opens tests/corpus/calc
#   scripts/editor.sh snake      # opens tests/corpus/snake
#   scripts/editor.sh /some/dir  # opens an app by absolute path
#
# The target must be a CkLang *project root*: a directory holding `project.ck`.
# That is the file the loader reads to discover the app's name and deps, so it
# is what makes a directory an app rather than a pile of `.ck` files.
#
# Default app is calc/, deliberately: it is the corpus entry whose reason to
# exist is the failure model (both lanes of docs/errors.md — a RETURNED
# `CalcErr::DivByZero` and a TRAPPED overflow raise), and it is the app
# `ck_diag`'s own crate docs and docs/impl/08-diagnostics.md use for their
# rendered-diagnostic examples. It also declares an `actor`, so its diagnostics
# exercise the §2a desugar's generated-source positions.
#
# Isolation: this script never writes to the shared CkEditor install
# (`~/.local/share/ckeditor/bin/`, which `scripts/ckeditor-integration.sh`
# manages). It builds `ck-highlight` inside *this* checkout and points the
# editor at it through the documented `CK_HIGHLIGHT_BIN` override, so running
# from a worktree cannot disturb an editor another agent has open.
#
# Overrides:
#   CKEDITOR_BIN      path to the ckeditor binary (default: probe below)
#   CK_HIGHLIGHT_BIN  path to ck-highlight (default: built from this checkout)
#   CKEDITOR_ROOT     CkEditor source checkout (default: ~/Projects/CkEditor)

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
RUST_ROOT="$REPO_ROOT/src/rust"
CKEDITOR_ROOT="${CKEDITOR_ROOT:-$HOME/Projects/CkEditor}"

DEFAULT_APP="calc"

# --- Resolve the project root ------------------------------------------------

TARGET="${1:-$DEFAULT_APP}"
if [[ -d "$TARGET" ]]; then
  APP_DIR="$(cd "$TARGET" && pwd)"
else
  APP_DIR="$REPO_ROOT/tests/corpus/$TARGET"
fi

if [[ ! -d "$APP_DIR" ]]; then
  echo "editor: no such app '$TARGET'" >&2
  echo >&2
  echo "Corpus apps with a project.ck:" >&2
  find "$REPO_ROOT/tests/corpus" -mindepth 2 -maxdepth 2 -name project.ck -printf '  %h\n' \
    | sed "s|$REPO_ROOT/tests/corpus/||" | sort >&2
  exit 1
fi

if [[ ! -f "$APP_DIR/project.ck" ]]; then
  echo "editor: '$APP_DIR' has no project.ck — not a CkLang project root" >&2
  exit 1
fi

# --- ck-highlight: built here, never installed over the shared copy ----------

if [[ -z "${CK_HIGHLIGHT_BIN:-}" ]]; then
  echo "editor: building ck-highlight from this checkout…"
  (cd "$RUST_ROOT" && cargo build --release -p ck_highlight)
  CK_HIGHLIGHT_BIN="$RUST_ROOT/target/release/ck-highlight"
fi

if [[ ! -x "$CK_HIGHLIGHT_BIN" ]]; then
  echo "editor: ck-highlight not executable at $CK_HIGHLIGHT_BIN" >&2
  exit 1
fi

# --- ckeditor: use what is built; never kick off a 45k-line build implicitly -

if [[ -z "${CKEDITOR_BIN:-}" ]]; then
  for candidate in \
    "$CKEDITOR_ROOT/target/release/ckeditor" \
    "$CKEDITOR_ROOT/target/debug/ckeditor"; do
    if [[ -x "$candidate" ]]; then
      CKEDITOR_BIN="$candidate"
      break
    fi
  done
fi

if [[ -z "${CKEDITOR_BIN:-}" || ! -x "$CKEDITOR_BIN" ]]; then
  echo "editor: no ckeditor binary found under $CKEDITOR_ROOT/target/" >&2
  echo >&2
  echo "Build it once (it is a large workspace, so this script will not do it" >&2
  echo "for you behind your back):" >&2
  echo "  cd $CKEDITOR_ROOT && cargo build --release -p ckeditor" >&2
  exit 1
fi

# --- Launch ------------------------------------------------------------------

echo "editor: app        $APP_DIR"
echo "editor: ckeditor   $CKEDITOR_BIN"
echo "editor: highlight  $CK_HIGHLIGHT_BIN"

export CK_HIGHLIGHT_BIN
exec "$CKEDITOR_BIN" "$APP_DIR"

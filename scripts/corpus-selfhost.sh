#!/usr/bin/env bash
# The corpus oracle's SELFHOST leg, replayed without cargo.
#
# WHAT IT REPLAYS
#   `tests/corpus_pure/` is the self-hosted compiler's oracle only (owner
#   ruling, 2026-08-16). This script runs that oracle's one leg with the same
#   semantics the harness uses, row for row:
#     row.ck -> `input.ck` in a fresh container work dir
#            -> `ckc run src/cklang/compiler` (ckc.ck compiles it in ck-test)
#            -> the emitted `a.out` executed on the HOST
#            -> its exit compared to the row's pin.
#   A `// exit: N` row is run once on a closed, empty stdin. A `// io:` row is
#   run once per leading pin line, that line's decimal bytes on a pipe closed
#   before the wait, so a program reading to EOF sees one. Same numbers, same
#   comparison, same verdict as `corpus_pure.rs`.
#
# WHEN TO USE IT
#   Any change confined to `src/cklang/` — the self-hosted compiler or the
#   corpus rows. No Rust is involved in that change, so no Rust needs
#   rebuilding to verify it: the already-built `ckc` is the container driver
#   and nothing more. Seconds instead of a workspace round-trip.
#
# WHAT IT IS NOT
#   The gate. `cargo test -p ck_driver --test corpus_pure` remains the enforced
#   §7 gate and asserts more than this script does — the one-image law over
#   pin-groups, an input row's two-compiles-one-image law, the EXCLUDED
#   bookkeeping. This script is the same per-row check without the cargo
#   round-trip; it never replaces the gate before a commit or a merge.
#
# It never builds `ckc`. Building is cargo's job, and avoiding cargo is the
# entire point — a missing binary is a refusal, never a build.
#
# Usage: scripts/corpus-selfhost.sh [--ckc <path>] [<worktree-root>] [row.ck ...]
#   <worktree-root>  defaults to the repo this script lives in
#   row.ck ...       default: every .ck in <worktree-root>/tests/corpus_pure
set -u

SELF_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
CKC=""
while [ $# -gt 0 ]; do
  case "$1" in
    --ckc) CKC="${2:?--ckc needs a path}"; shift 2 ;;
    --ckc=*) CKC="${1#--ckc=}"; shift ;;
    *) break ;;
  esac
done

ROOT="$SELF_ROOT"
if [ $# -gt 0 ] && [ -d "$1" ]; then ROOT=$(cd -- "$1" && pwd); shift; fi
[ -n "$CKC" ] || CKC="$SELF_ROOT/src/rust/target/debug/ckc"

if [ ! -x "$CKC" ]; then
  echo "REFUSED: no ckc binary at $CKC" >&2
  echo "  This script never builds it — that is cargo's job, and skipping cargo" >&2
  echo "  is why this script exists. Build it once (cd src/rust && cargo build -p ckc)" >&2
  echo "  or point at an existing one with --ckc <path>." >&2
  exit 2
fi

STDLIB="$ROOT/tests/corpus/stdlib"
COMPILER="$ROOT/src/cklang/compiler"
WORKBASE="${TMPDIR:-/tmp}/ck-work"

rows=("$@")
if [ ${#rows[@]} -eq 0 ]; then rows=("$ROOT"/tests/corpus_pure/*.ck); fi

feed() { # $@ = decimal bytes -> raw bytes on stdout
  local b out=""
  for b in "$@"; do out+=$(printf '\\%03o' "$b"); done
  printf '%b' "$out"
}

fail=0; n=0
for row in "${rows[@]}"; do
  name=$(basename "$row"); n=$((n + 1))
  w="cs-$$-$n"; wd="$WORKBASE/$w"
  mkdir -p "$wd"
  cp "$row" "$wd/input.ck"
  if ! "$CKC" --container ck-test --work "$w" run "$COMPILER" --stdlib "$STDLIB" >/dev/null 2>&1; then
    d=$?; echo "FAIL $name: ckc.ck refused (driver exit $d)"; fail=1; rm -rf "$wd"; continue
  fi
  img="$wd/a.out"
  first=$(head -1 "$row")
  if [[ "$first" == "// io:"* ]]; then
    while IFS= read -r line; do
      [[ "$line" == "// io:"* ]] || break
      bytes=$(sed -E 's|^// io: \[([0-9 ]*)\] *-> *([0-9]+).*|\1|' <<<"$line")
      want=$(sed -E 's|^// io: \[([0-9 ]*)\] *-> *([0-9]+).*|\2|' <<<"$line")
      # shellcheck disable=SC2086
      feed $bytes | "$img"; got=$?
      if [ "$got" != "$want" ]; then echo "FAIL $name io [$bytes]: got $got, pin $want"; fail=1
      else echo "ok   $name io [$bytes] -> $got"; fi
    done < "$row"
  else
    want=$(sed -E 's|^// exit: *([0-9]+).*|\1|' <<<"$first")
    "$img" </dev/null; got=$?
    if [ "$got" != "$want" ]; then echo "FAIL $name: got $got, pin $want"; fail=1
    else echo "ok   $name -> $got"; fi
  fi
  rm -rf "$wd"
done

[ $fail -eq 0 ] && echo "ALL GREEN (${#rows[@]} rows, selfhost only) — the gate is still cargo test -p ck_driver --test corpus_pure"
exit $fail

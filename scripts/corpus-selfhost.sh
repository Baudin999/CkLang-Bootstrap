#!/usr/bin/env bash
# THE GATE for a change confined to `src/cklang/` (owner ruling, 2026-08-16):
# the corpus oracle's selfhost leg, one bootstrap compile, every law asserted.
#
# WHAT IT PROVES
#   `tests/corpus_pure/` is the self-hosted compiler's oracle only (owner
#   ruling, 2026-08-16). This script drives that oracle with the same
#   assertions as `corpus_pure.rs`, row for row:
#     · pin agreement — `// exit: N` rows run once on a closed, empty stdin;
#       `// io:` rows run once per leading pin line, that line's decimal bytes
#       on a pipe closed before the wait, so a program reading to EOF sees one.
#     · one image per pin-group (Laws 1 and 4) — pure rows sharing a pin are
#       spellings of ONE value; their emitted images are compared in bytes.
#     · one source, one image — an input row is compiled twice and the two
#       images are compared in bytes: the image is a function of the source
#       alone, no byte of input can move an offset.
#   A malformed pin line fails the row, never half-parses. The script knows no
#   exclusions by design: an `EXCLUDED` entry lives in `corpus_pure.rs`, and
#   writing one is a Rust change — which takes the change out of "confined to
#   `src/cklang/`" and back to the cargo gate.
#
# HOW IT IS FAST
#   `ckc.ck` is compiled ONCE — one `ckc run` builds and links the self-hosted
#   compiler into the container work dir. Every row after that swaps `input.ck`
#   and re-execs that same binary (`docker exec`, the exact exec the driver
#   makes: `-w /work/<w>`, stdin null), then runs the emitted `a.out` on the
#   HOST. Reuse is licensed by the laws this script asserts: the compiler's
#   image is a function of ITS source alone, so one compile serves every row.
#
# SCOPE OF THE RULING
#   The full no-args run is the gate for a `src/cklang/`-only change. A subset
#   run (explicit row args) is the dev loop — it asserts the laws only over
#   the rows it was given. Any change touching Rust answers to
#   `cargo test -p ck_driver --test corpus_pure` (§7), as ever.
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

# The selfhost leg's stdlib is `src/cklang/stdlib` (owner ruling,
# 2026-08-16): the standalone compiler compiles against ITS OWN root; the
# bootstrap and the old corpus keep `tests/corpus/stdlib`.
STDLIB="$ROOT/src/cklang/stdlib"
COMPILER="$ROOT/src/cklang/compiler"
CONTAINER="ck-test"

rows=("$@")
if [ ${#rows[@]} -eq 0 ]; then rows=("$ROOT"/tests/corpus_pure/*.ck); fi
if [ ! -f "${rows[0]}" ]; then
  echo "REFUSED: tests/corpus_pure holds no programs — the oracle has nothing to prove" >&2
  exit 2
fi

# The two pin forms, exactly as `corpus_pure.rs` parses them (prefix strip,
# trim, strict number) — a first line matching neither fails its row.
EXIT_RE='^// exit: [[:space:]]*(-?[0-9]+)[[:space:]]*$'
IO_RE='^// io:[[:space:]]*\[([0-9 ]*)\][[:space:]]*->[[:space:]]*(-?[0-9]+)[[:space:]]*$'

# One work dir for the whole run — the driver's bind-mount law: host
# `$TMPDIR/ck-work/<w>` is `/work/<w>` in the container.
W="cs-$$"
WD="${TMPDIR:-/tmp}/ck-work/$W"
trap 'rm -rf "$WD"' EXIT
mkdir -p "$WD"

# ---- compile ckc.ck ONCE -------------------------------------------------
# One `ckc run` builds, links, and execs the self-hosted compiler; the linked
# binary (`compiler`, the dir's stem) stays in the work dir for every row
# after. The seed input is the first row; its verdict is re-asked in the loop,
# so only the BINARY matters here — no binary means ckc.ck itself refused.
cp "${rows[0]}" "$WD/input.ck"
"$CKC" --container "$CONTAINER" --work "$W" run "$COMPILER" --stdlib "$STDLIB" \
  >"$WD/build.log" 2>&1
if [ ! -x "$WD/compiler" ]; then
  echo "REFUSED: the bootstrap could not compile ckc.ck itself — no compiler binary emitted:" >&2
  cat "$WD/build.log" >&2
  exit 2
fi

# ---- per-row machinery ---------------------------------------------------
# Re-exec the once-built compiler over a fresh `input.ck` — byte-for-byte the
# driver's own exec (`docker exec -w /work/<w>`, stdin null). Exit 0 and an
# `a.out` is a compile; anything else is ckc.ck's refusal, its code the value.
compile_row() { # $1 = row path -> 0 and $WD/a.out, or ckc.ck's exit
  cp "$1" "$WD/input.ck"
  rm -f "$WD/a.out"
  docker exec -w "/work/$W" "$CONTAINER" "/work/$W/compiler" </dev/null >/dev/null 2>&1
  local d=$?
  [ "$d" -eq 0 ] || return "$d"
  [ -f "$WD/a.out" ] || return 61 # exit 0 with no a.out: output unwritable
  return 0
}

feed() { # $@ = decimal bytes -> raw bytes on stdout
  local b out=""
  for b in "$@"; do out+=$(printf '\\%03o' "$b"); done
  printf '%b' "$out"
}

# The one-image law's reference images, one per pin: `pin-<N>.img` in $WD is
# the FIRST spelling's image; every later spelling of that pin is cmp'd to it.
declare -A group_ref
fail=0
for row in "${rows[@]}"; do
  name=$(basename "$row")
  first=$(head -1 "$row")

  if [[ "$first" =~ $IO_RE ]]; then
    # INPUT row — one source, one image: two compiles must agree in bytes.
    compile_row "$row"; d=$?
    if [ "$d" -ne 0 ]; then echo "FAIL $name: ckc.ck refused (exit $d)"; fail=1; continue; fi
    cp "$WD/a.out" "$WD/twice.img"
    compile_row "$row"; d=$?
    if [ "$d" -ne 0 ]; then echo "FAIL $name: ckc.ck refused the SECOND compile (exit $d)"; fail=1; continue; fi
    if ! cmp -s "$WD/a.out" "$WD/twice.img"; then
      echo "FAIL $name: two compiles of one source emitted DIFFERENT images — the image is a function of the source alone"
      fail=1
    fi
    # Every leading `// io:` line is one pinned case; the run ends at the
    # first line that is not one. A malformed case fails the row.
    while IFS= read -r line; do
      [[ "$line" == "// io:"* ]] || break
      if [[ ! "$line" =~ $IO_RE ]]; then
        echo "FAIL $name: io pin \`$line\` is not \`// io: [b1 b2 ...] -> N\`"; fail=1; continue
      fi
      bytes="${BASH_REMATCH[1]}"; want="${BASH_REMATCH[2]}"
      bad=""
      for b in $bytes; do [ "$b" -le 255 ] || bad=$b; done
      if [ -n "$bad" ]; then
        echo "FAIL $name: io pin \`$line\` carries \`$bad\`, not a byte in 0..=255"; fail=1; continue
      fi
      # shellcheck disable=SC2086
      feed $bytes | "$WD/a.out"; got=$?
      if [ "$got" != "$want" ]; then echo "FAIL $name io [$bytes]: got $got, pin $want"; fail=1
      else echo "ok   $name io [$bytes] -> $got"; fi
    done < "$row"

  elif [[ "$first" =~ $EXIT_RE ]]; then
    # PURE row — one exit, and one image per pin-group.
    want="${BASH_REMATCH[1]}"
    compile_row "$row"; d=$?
    if [ "$d" -ne 0 ]; then echo "FAIL $name: ckc.ck refused (exit $d)"; fail=1; continue; fi
    if [ -f "$WD/pin-$want.img" ]; then
      if ! cmp -s "$WD/a.out" "$WD/pin-$want.img"; then
        echo "FAIL $name: image differs from ${group_ref[$want]}'s — every spelling of $want must fold to one image (Laws 1 and 4)"
        fail=1
      fi
    else
      cp "$WD/a.out" "$WD/pin-$want.img"
      group_ref[$want]="$name"
    fi
    "$WD/a.out" </dev/null; got=$?
    if [ "$got" != "$want" ]; then echo "FAIL $name: got $got, pin $want"; fail=1
    else echo "ok   $name -> $got"; fi

  else
    echo "FAIL $name: first line must be \`// exit: N\` or \`// io: [b1 b2 ...] -> N\`, got \`$first\`"
    fail=1
  fi
done

if [ $fail -eq 0 ]; then
  echo "ALL GREEN (${#rows[@]} rows, one ckc.ck compile) — the gate for a src/cklang-only change; anything touching Rust answers to cargo test -p ck_driver --test corpus_pure"
fi
exit $fail

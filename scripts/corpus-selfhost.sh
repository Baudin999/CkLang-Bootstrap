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
#   Two amortizations, each licensed by a law this script itself asserts:
#     · The self-hosted compiler is CONTENT-ADDRESSED (owner ruling,
#       2026-08-16): `src/cklang/.cache/ckc-<hash>` where <hash> covers the
#       bootstrap `ckc` binary's bytes plus every file under
#       `src/cklang/compiler` and `src/cklang/stdlib` (the stdlib is compiled
#       INTO the binary; the compiler reads only `input.ck` at run time). The
#       one-image law makes the binary a function of exactly those inputs, so
#       a hash hit IS the compile — the bootstrap `ckc run` happens only on a
#       miss, and its product is stored under its hash. `--fresh` forces the
#       compile anyway and cmp's the result against the cached binary: a
#       mismatch is a gate failure, not a cache refresh. The cached binaries
#       are ordinary artifacts you can lift and run older rows against.
#     · Every row compile happens in ONE `docker exec`: a batch script runs
#       inside the container, and each compiler invocation in it is still the
#       driver's exact exec — cwd `/work/<w>`, stdin null, the binary itself —
#       only the per-row container round-trip is amortized away. Emitted
#       programs still run on the HOST, as ever.
#
# SCOPE OF THE RULING
#   The full no-args run is the gate for a `src/cklang/`-only change. A subset
#   run (explicit row args) is the dev loop — it asserts the laws only over
#   the rows it was given. Any change touching Rust answers to
#   `cargo test -p ck_driver --test corpus_pure` (§7), as ever.
#
# It never builds `ckc`, and no longer knows how one is built. The bootstrap
# is a TOOL: a tracked, versioned binary at `bin/ckc-bootstrap-v<N>`, named by
# `scripts/.env` and verified by sha256 before use
# (scripts/lib/bootstrap-pin.sh). No pin, no run — never a guess, never a
# build, and never a silent fallback to whatever a build tree happens to hold.
#
# Usage: scripts/corpus-selfhost.sh [--ckc <path>] [--fresh] [<worktree-root>] [row.ck ...]
#   --ckc <path>     BYPASS the pin with a candidate bootstrap; marks the run
#                    UNPINNED, which is not a gate result (see scripts/.env)
#   --fresh          compile ckc.ck even on a hash hit, and cmp against the cache
#   <worktree-root>  defaults to the repo this script lives in
#   row.ck ...       default: every .ck in <worktree-root>/tests/corpus_pure
set -u

SELF_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
CKC=""
FRESH=0
while [ $# -gt 0 ]; do
  case "$1" in
    --ckc) CKC="${2:?--ckc needs a path}"; shift 2 ;;
    --ckc=*) CKC="${1#--ckc=}"; shift ;;
    --fresh) FRESH=1; shift ;;
    *) break ;;
  esac
done

ROOT="$SELF_ROOT"
if [ $# -gt 0 ] && [ -d "$1" ]; then ROOT=$(cd -- "$1" && pwd); shift; fi
# shellcheck source=lib/bootstrap-pin.sh
. "$SELF_ROOT/scripts/lib/bootstrap-pin.sh"
ck_resolve_bootstrap "$ROOT" "$CKC" || exit 2

# The selfhost leg's stdlib is `src/cklang/stdlib` (owner ruling,
# 2026-08-16): the standalone compiler compiles against ITS OWN root; the
# bootstrap and the old corpus keep `tests/corpus/stdlib`.
STDLIB="$ROOT/src/cklang/stdlib"
COMPILER="$ROOT/src/cklang/compiler"
CONTAINER="ck-test"
BIN_DIR="$ROOT/src/cklang/.cache"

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
mkdir -p "$WD/rows" "$WD/img"

# ---- the compiler: one hash, one binary ----------------------------------
# The hash covers everything the binary is a function of: the bootstrap ckc's
# bytes (content only — no path, so worktrees agree) and every source file
# under compiler/ and stdlib/, name and content (repo-relative paths, sorted).
hash=$(
  { sha256sum < "$CKC"
    ( cd -- "$ROOT/src/cklang" && find compiler stdlib -type f -print0 \
        | LC_ALL=C sort -z | xargs -0 sha256sum -- )
  } | sha256sum
)
hash=${hash%% *}
hash=${hash:0:16}
BIN="$BIN_DIR/ckc-$hash"

if [ -x "$BIN" ] && [ "$FRESH" -eq 0 ]; then
  cp -- "$BIN" "$WD/compiler"
  compile_note="ckc.ck via cache $BIN"
else
  # A miss (or --fresh): one `ckc run` builds, links, and execs the
  # self-hosted compiler; the linked binary (`compiler`, the dir's stem)
  # stays in the work dir. The seed input is the first row; its verdict is
  # re-asked in the loop, so only the BINARY matters here — no binary means
  # ckc.ck itself refused.
  cp -- "${rows[0]}" "$WD/input.ck"
  "$CKC" --container "$CONTAINER" --work "$W" run "$COMPILER" --stdlib "$STDLIB" \
    >"$WD/build.log" 2>&1
  if [ ! -x "$WD/compiler" ]; then
    echo "REFUSED: the bootstrap could not compile ckc.ck itself — no compiler binary emitted:" >&2
    cat "$WD/build.log" >&2
    exit 2
  fi
  if [ -x "$BIN" ]; then
    # --fresh over an existing entry: the fresh binary and the cached one
    # share a hash, so the one-image law says they are the same bytes.
    if ! cmp -s "$WD/compiler" "$BIN"; then
      echo "FAIL ckc.ck: a fresh compile differs from cached $BIN under one hash — the image must be a function of the source alone (Laws 1 and 4)"
      exit 1
    fi
    compile_note="one ckc.ck compile, cache verified"
  else
    mkdir -p -- "$BIN_DIR"
    cp -- "$WD/compiler" "$BIN"
    compile_note="one ckc.ck compile, cached as $BIN"
  fi
fi

# ---- classify rows, stage them, plan the batch ---------------------------
# Each row is staged into rows/ under its basename and compiled inside the
# container by the ONE batch exec below — twice for an input row (the
# one-source-one-image law needs both), once for a pure row. A row whose
# first line matches neither pin form is failed on the host and never planned.
declare -a name_of first_of
: > "$WD/plan"
fail=0
i=0
for row in "${rows[@]}"; do
  name=${row##*/}
  first=""
  IFS= read -r first < "$row" || true
  name_of[i]="$name"
  first_of[i]="$first"
  if [[ "$first" =~ $IO_RE ]]; then
    printf '%s\t2\n' "$name" >> "$WD/plan"
    cp -- "$row" "$WD/rows/$name"
  elif [[ "$first" =~ $EXIT_RE ]]; then
    printf '%s\t1\n' "$name" >> "$WD/plan"
    cp -- "$row" "$WD/rows/$name"
  fi
  i=$((i + 1))
done

# The batch runs INSIDE the container with the driver's cwd; every compiler
# invocation in it is byte-for-byte the driver's exec — `./compiler`, stdin
# null, output quiet — only the per-row `docker exec` round-trip is gone.
# Exit 0 with no a.out is recorded as 61, as the per-row form always had it.
cat > "$WD/batch.sh" <<'BATCH'
: > verdicts
while IFS='	' read -r name n; do
  k=1
  while [ "$k" -le "$n" ]; do
    cp "rows/$name" input.ck
    rm -f a.out
    ./compiler </dev/null >/dev/null 2>&1
    s=$?
    if [ "$s" -eq 0 ]; then
      if [ -f a.out ]; then mv a.out "img/$name.$k"; else s=61; fi
    fi
    printf '%s\t%s\t%s\n' "$name" "$k" "$s" >> verdicts
    k=$((k + 1))
  done
done < plan
BATCH

if ! docker exec -w "/work/$W" "$CONTAINER" /bin/sh "/work/$W/batch.sh"; then
  echo "REFUSED: the batch exec failed — is the $CONTAINER container up?" >&2
  exit 2
fi

declare -A verdict
while IFS=$'\t' read -r vn vk vs; do verdict["$vn.$vk"]=$vs; done < "$WD/verdicts"

feed() { # $@ = decimal bytes -> raw bytes on stdout
  local b chunk out=""
  for b in "$@"; do printf -v chunk '\\%03o' "$b"; out+=$chunk; done
  printf '%b' "$out"
}

# ---- assert the laws over the batch's images -----------------------------
# The one-image law's reference images, one per pin: the FIRST spelling's
# image is the group's reference; every later spelling is cmp'd to it.
declare -A group_ref group_img
i=0
for row in "${rows[@]}"; do
  name=${name_of[$i]}
  first=${first_of[$i]}
  i=$((i + 1))
  img="$WD/img/$name.1"

  if [[ "$first" =~ $IO_RE ]]; then
    # INPUT row — one source, one image: two compiles must agree in bytes.
    d=${verdict["$name.1"]:-}
    if [ -z "$d" ]; then echo "FAIL $name: the batch never compiled it"; fail=1; continue; fi
    if [ "$d" -ne 0 ]; then echo "FAIL $name: ckc.ck refused (exit $d)"; fail=1; continue; fi
    d=${verdict["$name.2"]:-}
    if [ -z "$d" ] || [ "$d" -ne 0 ]; then echo "FAIL $name: ckc.ck refused the SECOND compile (exit ${d:-none})"; fail=1; continue; fi
    if ! cmp -s "$img" "$WD/img/$name.2"; then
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
      feed $bytes | "$img"; got=$?
      if [ "$got" != "$want" ]; then echo "FAIL $name io [$bytes]: got $got, pin $want"; fail=1
      else echo "ok   $name io [$bytes] -> $got"; fi
    done < "$row"

  elif [[ "$first" =~ $EXIT_RE ]]; then
    # PURE row — one exit, and one image per pin-group.
    want="${BASH_REMATCH[1]}"
    d=${verdict["$name.1"]:-}
    if [ -z "$d" ]; then echo "FAIL $name: the batch never compiled it"; fail=1; continue; fi
    if [ "$d" -ne 0 ]; then echo "FAIL $name: ckc.ck refused (exit $d)"; fail=1; continue; fi
    if [ -n "${group_img[$want]:-}" ]; then
      if ! cmp -s "$img" "${group_img[$want]}"; then
        echo "FAIL $name: image differs from ${group_ref[$want]}'s — every spelling of $want must fold to one image (Laws 1 and 4)"
        fail=1
      fi
    else
      group_img[$want]="$img"
      group_ref[$want]="$name"
    fi
    "$img" </dev/null; got=$?
    if [ "$got" != "$want" ]; then echo "FAIL $name: got $got, pin $want"; fail=1
    else echo "ok   $name -> $got"; fi

  else
    echo "FAIL $name: first line must be \`// exit: N\` or \`// io: [b1 b2 ...] -> N\`, got \`$first\`"
    fail=1
  fi
done

if [ $fail -eq 0 ]; then
  if [ "$CKC_PIN_UNPINNED" -eq 1 ]; then
    # An override run proves a CANDIDATE bootstrap, never the tree: the image
    # is a function of bytes this run did not verify. Naming it GREEN would
    # let it be quoted as a gate pass, so it does not get the word.
    echo "CANDIDATE OK (${#rows[@]} rows, $compile_note) — UNPINNED (--ckc), NOT a gate result. Pin this bootstrap in scripts/.env and re-run without --ckc."
  else
    echo "ALL GREEN (${#rows[@]} rows, bootstrap $CKC_PIN_VERSION, $compile_note) — the gate for a src/cklang-only change; anything touching Rust answers to cargo test -p ck_driver --test corpus_pure"
  fi
fi
exit $fail

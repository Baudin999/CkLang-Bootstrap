#!/usr/bin/env bash
# THE ONE SANCTIONED INVOCATION for verifying the standalone compiler
# (`src/cklang/compiler`) — V1 check, V2 test, both against `src/cklang/stdlib`.
#
# THE LAW IT ENCODES (plan_stdlib.md §2.2, owner instruction 2026-08-16)
#   The root is chosen by WHICH COMPILER'S SOURCE IS BEING BUILT OR TESTED —
#   never by which binary runs the build. `src/cklang/**` pairs with
#   `src/cklang/stdlib`, ALWAYS, even though the bootstrap `ckc` is the binary
#   doing the work; the bootstrap's OWN surface (`tests/corpus/`,
#   `tests/capability/`, the matrix) pairs with `tests/corpus/stdlib`. No other
#   pairing exists.
#
# WHY IT IS A SCRIPT AND NOT A HABIT
#   Pairing `src/cklang/compiler` with `tests/corpus/stdlib` compiles and even
#   passes — against the WRONG root's modules — so it masks drift in
#   `src/cklang/stdlib` for exactly as long as nobody looks. THE RECORD: the
#   Bounds.ck incident (2026-08-16) — the standalone compiler was verified
#   against `tests/corpus/stdlib` while its own root had no `Bounds.ck` at all,
#   and the miss surfaced only when the corpus gate refused. A pairing spelled
#   by hand is a pairing that can be spelled wrong; this script is how it stops
#   being spelled by hand. `--stdlib` is REFUSED here: the flag not existing is
#   the guard.
#
# WHAT IT RUNS
#   V1  `ckc check   <root>/src/cklang/compiler --stdlib <root>/src/cklang/stdlib`
#       — one clean line, exit 0.
#   V2  `ckc test    <root>/src/cklang/compiler --stdlib <root>/src/cklang/stdlib`
#       — the compiler's own `test fn`s through the CkLang test floor, which
#       the stdlib root must SHIP (`TestBootstrap.ck`/`Test.ck`/`Assert.ck`);
#       a root that does not is a refusal, and the fix is the root, never the
#       root's replacement (plan_stdlib.md §2.1 governs what may enter).
#   Failure at either leg is propagated; nothing here turns a red leg green.
#
# It never builds `ckc`, and no longer knows how one is built. The bootstrap
# is a TOOL: a tracked, versioned binary at `bin/ckc-bootstrap-v<N>`, named by
# `scripts/.env` and verified by sha256 before use
# (scripts/lib/bootstrap-pin.sh). No pin, no run — never a guess, never a
# build, and never a silent fallback to whatever a build tree happens to hold.
#
# The corpus oracle's leg of the same change is `scripts/corpus-selfhost.sh`,
# which encodes the same pairing for `tests/corpus_pure/` (§7).
#
# Usage: scripts/selfhost-verify.sh [--ckc <path>] [<worktree-root>]
#   --ckc <path>     BYPASS the pin with a candidate bootstrap; marks the run
#                    UNPINNED, which is not a gate result (see scripts/.env)
#   <worktree-root>  defaults to the repo this script lives in
set -u

SELF_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
CKC=""
while [ $# -gt 0 ]; do
  case "$1" in
    --ckc) CKC="${2:?--ckc needs a path}"; shift 2 ;;
    --ckc=*) CKC="${1#--ckc=}"; shift ;;
    --stdlib|--stdlib=*)
      echo "REFUSED: --stdlib is not an argument of this script." >&2
      echo "  The root is chosen by which compiler's SOURCE is built or tested," >&2
      echo "  not by the caller: src/cklang/** pairs with src/cklang/stdlib," >&2
      echo "  always (plan_stdlib.md §2.2, owner 2026-08-16). Pairing it with" >&2
      echo "  tests/corpus/stdlib masks stdlib drift — the Bounds.ck incident" >&2
      echo "  (2026-08-16) is the record. The flag not existing is the guard." >&2
      exit 2 ;;
    *) break ;;
  esac
done

ROOT="$SELF_ROOT"
if [ $# -gt 0 ] && [ -d "$1" ]; then ROOT=$(cd -- "$1" && pwd); shift; fi
if [ $# -gt 0 ]; then
  echo "REFUSED: unexpected argument \`$1\` — usage: scripts/selfhost-verify.sh [--ckc <path>] [<worktree-root>]" >&2
  exit 2
fi
# shellcheck source=lib/bootstrap-pin.sh
. "$SELF_ROOT/scripts/lib/bootstrap-pin.sh"
ck_resolve_bootstrap "$ROOT" "$CKC" || exit 2

# The one pairing. Both legs read these two paths and nothing else decides them.
STDLIB="$ROOT/src/cklang/stdlib"
COMPILER="$ROOT/src/cklang/compiler"
CONTAINER="ck-test"
W="sv-$$"

if [ ! -d "$STDLIB" ] || [ ! -d "$COMPILER" ]; then
  echo "REFUSED: $ROOT is not a CkLang worktree — src/cklang/{compiler,stdlib} missing" >&2
  exit 2
fi

# ---- V1: the standalone compiler checks clean against its own root --------
v1=$("$CKC" check "$COMPILER" --stdlib "$STDLIB" 2>&1); d=$?
if [ "$d" -ne 0 ]; then
  echo "$v1" >&2
  echo "V1 FAILED: ckc check src/cklang/compiler --stdlib src/cklang/stdlib (exit $d)" >&2
  exit "$d"
fi

# ---- V2: its own `test fn`s, through the CkLang test floor ----------------
v2=$("$CKC" --container "$CONTAINER" --work "$W" test "$COMPILER" --stdlib "$STDLIB" 2>&1); d=$?
result=$(printf '%s\n' "$v2" | grep -E '^test result:' | tail -1)
if [ "$d" -ne 0 ]; then
  echo "$v2" >&2
  echo "V2 FAILED: ckc test src/cklang/compiler --stdlib src/cklang/stdlib (exit $d)" >&2
  echo "  The root is NOT the thing to change — what may enter src/cklang/stdlib" >&2
  echo "  is plan_stdlib.md §2.1, and §3 carries the queue." >&2
  exit "$d"
fi

if [ "$CKC_PIN_UNPINNED" -eq 1 ]; then
  # See corpus-selfhost.sh: an unverified bootstrap cannot certify a tree.
  echo "CANDIDATE OK — UNPINNED (--ckc), NOT a gate result: V1 ${v1#ckc: } · V2 ${result:-no test result line}"
else
  echo "ALL GREEN — src/cklang/compiler against src/cklang/stdlib (the one pairing, plan_stdlib.md §2.2), bootstrap $CKC_PIN_VERSION: V1 ${v1#ckc: } · V2 ${result:-no test result line}"
fi

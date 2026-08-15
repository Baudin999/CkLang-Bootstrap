#!/usr/bin/env bash
# time-compile.sh — the timing.md protocol as one runnable script (Law 3:
# the protocol IS the claim; this file is that protocol, executable).
#
# Builds the self-hosted compiler in-container from src/cklang/compiler,
# then times N cold host runs of it over one source file, pinned to an
# explicitly chosen P-core or E-core, and prints per-run statistics plus a
# ready-to-paste timing.md ledger row. The core class is part of the claim:
# an unpinned "one core" number under-specifies what was measured.
#
# Usage: scripts/time-compile.sh --core p|e [--runs N] [--no-build] <source.ck>
#
#   --core p|e   REQUIRED: pin to the first healthy P-core or E-core.
#   --runs N     cold runs to time (default 10000).
#   --no-build   reuse /tmp/ck-work/timing/compiler as-is (rev still stamped
#                from HEAD — only skip the build when the binary IS HEAD's).
#
# Refusals (the run REFUSES rather than print a lie):
#   - a known-degraded CPU is online (rotate-cpus.sh's list)
#   - the source has no `// exit: N` header to verify the output against
#   - the first compile, any timed compile, or the emitted a.out disagrees

set -euo pipefail

usage() {
   echo "usage: scripts/time-compile.sh --core p|e [--runs N] [--no-build] <source.ck>" >&2
   exit 64 # EX_USAGE
}

CORE_CLASS="" RUNS=10000 BUILD=1 SRC=""
while [ $# -gt 0 ]; do
   case "$1" in
      --core) CORE_CLASS="${2:-}"; shift 2 ;;
      --runs) RUNS="${2:-}"; shift 2 ;;
      --no-build) BUILD=0; shift ;;
      -*) usage ;;
      *) [ -z "$SRC" ] || usage; SRC="$1"; shift ;;
   esac
done
[ -n "$SRC" ] && [ -f "$SRC" ] || usage
case "$CORE_CLASS" in p|e) ;; *) usage ;; esac
[[ "$RUNS" =~ ^[0-9]+$ ]] && [ "$RUNS" -ge 2 ] || usage

REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
CKC="$REPO/src/rust/target/debug/ckc"
WORK=/tmp/ck-work/timing

# shellcheck source=lib/rotate-cpus.sh
source "$REPO/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "time-compile"

# ── pick the core: first ONLINE cpu of the class, never a bad one.
# A P-core has an SMT sibling (thread_siblings_list is a pair); an E-core
# stands alone. Read from /sys, never assumed from the model name.
is_bad() { local c; for c in "${ROTATE_BAD_CPUS[@]}"; do [ "$1" = "$c" ] && return 0; done; return 1; }

CORE=""
for path in /sys/devices/system/cpu/cpu[0-9]*; do
   cpu="${path##*/cpu}"
   online_f="$path/online"
   [ -f "$online_f" ] && [ "$(cat "$online_f")" != "1" ] && continue
   is_bad "$cpu" && continue
   sib="$(cat "$path/topology/thread_siblings_list")"
   if [[ "$sib" == *[-,]* ]]; then cls=p; else cls=e; fi
   if [ "$cls" = "$CORE_CLASS" ]; then CORE="$cpu"; break; fi
done
[ -n "$CORE" ] || { echo "time-compile: REFUSED — no healthy online ${CORE_CLASS^^}-core found" >&2; exit 78; }

# Pin THIS shell; every child (the timed compiles included) inherits.
taskset -cp "$CORE" $$ >/dev/null

# ── the claim's fixed facts ───────────────────────────────────────────────
EXPECTED="$(sed -n '1s|^// exit: \([0-9]\{1,3\}\)$|\1|p' "$SRC")"
[ -n "$EXPECTED" ] || { echo "time-compile: REFUSED — $SRC has no '// exit: N' header to verify against" >&2; exit 78; }

REV="$(git -C "$REPO" rev-parse --short HEAD)"
git -C "$REPO" diff --quiet -- src/cklang || REV="${REV}+dirty"
PLEX="$(sed -n 's|^//   total reservation: \([0-9]*\) bytes$|\1|p' "$REPO/src/cklang/compiler/Main.ck")"
SRC_B="$(wc -c < "$SRC")"

# ── build (the protocol's own first step) ─────────────────────────────────
if [ "$BUILD" = 1 ]; then
   BUILD_LOG="$(mktemp)"
   if ! "$CKC" --container ck-test --work timing run "$REPO/src/cklang/compiler" \
         --stdlib "$REPO/src/cklang/stdlib" >"$BUILD_LOG" 2>&1; then
      cat "$BUILD_LOG" >&2; rm -f "$BUILD_LOG"
      echo "time-compile: REFUSED — the compiler build failed" >&2; exit 1
   fi
   rm -f "$BUILD_LOG"
fi
[ -x "$WORK/compiler" ] || { echo "time-compile: REFUSED — $WORK/compiler is missing" >&2; exit 1; }
BIN_B="$(wc -c < "$WORK/compiler")"

# ── the timed loop: cold every time, the FULL job, every exit checked ─────
cp "$SRC" "$WORK/input.ck"
cd "$WORK"
rm -f a.out
./compiler || { echo "time-compile: REFUSED — first compile exited $?; the timing would be a lie" >&2; exit 1; }
./a.out && rc=0 || rc=$?
[ "$rc" -eq "$EXPECTED" ] || { echo "time-compile: REFUSED — a.out exited $rc, want $EXPECTED" >&2; exit 1; }

DATA="$(mktemp)"
trap 'rm -f "$DATA"' EXIT
fails=0
for _ in $(seq 1 "$RUNS"); do
   t0=${EPOCHREALTIME/./}
   ./compiler && rc=0 || rc=$?
   t1=${EPOCHREALTIME/./}
   [ "$rc" -ne 0 ] && fails=$((fails + 1))
   echo $((t1 - t0))
done >> "$DATA"
[ "$fails" -eq 0 ] || { echo "time-compile: REFUSED — $fails/$RUNS timed compiles exited non-zero" >&2; exit 1; }
./a.out && rc=0 || rc=$?
[ "$rc" -eq "$EXPECTED" ] || { echo "time-compile: REFUSED — final a.out exited $rc, want $EXPECTED" >&2; exit 1; }

# ── the numbers ───────────────────────────────────────────────────────────
STATS="$(sort -n "$DATA" | awk '
   { v[NR] = $1; s += $1; ss += $1 * $1 }
   END {
      n = NR; mean = s / n; sd = sqrt(ss / n - mean * mean)
      printf "%d %.1f %.1f %d %d %d %d %d\n", \
         n, mean, sd, v[1], v[int(n*0.50)], v[int(n*0.95)], v[int(n*0.99)], v[n]
   }')"
read -r N MEAN SD MIN P50 P95 P99 MAX <<< "$STATS"
CLS_NAME=$([ "$CORE_CLASS" = p ] && echo "P-core" || echo "E-core")

echo
echo "── protocol output ─────────────────────────────────────────────────"
echo "  source    : $SRC ($SRC_B B), expected exit $EXPECTED"
echo "  rev       : $REV   binary: $BIN_B B   plex: $PLEX B"
echo "  pinned    : cpu$CORE ($CLS_NAME), $N cold runs, 0 failures"
echo "  mean      : $MEAN µs   sd(pop): $SD µs"
echo "  min/p50   : $MIN / $P50 µs   p95/p99: $P95 / $P99 µs   max: $MAX µs"
echo "  verified  : a.out exits $EXPECTED before and after the loop ✓"
echo
echo "── timing.md row (fill <slice>) ────────────────────────────────────"
printf '| %s | %s | <slice> | %s B source (`%s`) | %s B | %s B | **~%.0f µs** mean, σ %s µs (%s runs, %s cpu%s) | a.out exits %s ✓ |\n' \
   "$(date +%Y-%m-%d)" "$REV" "$SRC_B" "$(basename "$SRC")" "$BIN_B" "$PLEX" \
   "$MEAN" "$SD" "$N" "$CLS_NAME" "$CORE" "$EXPECTED"

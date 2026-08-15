#!/usr/bin/env bash
# time-compile.sh — one full timing report per commit hash (Law 3: the
# protocol IS the claim; this file is that protocol, executable).
#
# Builds the self-hosted compiler in-container from src/cklang/compiler,
# then, for every workload source and BOTH core classes (P and E), times N
# cold host runs of it and writes the complete report to timing/<rev>.md —
# one committed file per measured commit, no rolling ledger.
#
# Usage: scripts/time-compile.sh [--runs N] [--no-build] [source.ck ...]
#
#   --runs N     cold runs per (source × core class) sample (default 10000).
#   --no-build   reuse /tmp/ck-work/timing/compiler as-is (only when the
#                binary IS HEAD's).
#   source.ck    workloads; default tests/corpus_pure/exit_target_64.ck.
#                Each must carry a `// exit: N` first-line header.
#
# Refusals (the run REFUSES rather than write a lie):
#   - src/cklang has uncommitted changes (the report is keyed by rev; a
#     dirty tree has no rev to key by)
#   - a known-degraded CPU is online (rotate-cpus.sh's list)
#   - a source has no `// exit: N` header to verify the output against
#   - the first compile, any timed compile, or the emitted a.out disagrees

set -euo pipefail

usage() {
   echo "usage: scripts/time-compile.sh [--runs N] [--no-build] [source.ck ...]" >&2
   exit 64 # EX_USAGE
}

RUNS=10000 BUILD=1
SOURCES=()
while [ $# -gt 0 ]; do
   case "$1" in
      --runs) RUNS="${2:-}"; shift 2 ;;
      --no-build) BUILD=0; shift ;;
      -*) usage ;;
      *) SOURCES+=("$1"); shift ;;
   esac
done
[[ "$RUNS" =~ ^[0-9]+$ ]] && [ "$RUNS" -ge 2 ] || usage

REPO="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
CKC="$REPO/src/rust/target/debug/ckc"
WORK=/tmp/ck-work/timing
[ ${#SOURCES[@]} -gt 0 ] || SOURCES=("$REPO/tests/corpus_pure/exit_target_64.ck")

# shellcheck source=lib/rotate-cpus.sh
source "$REPO/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "time-compile"

git -C "$REPO" diff --quiet -- src/cklang \
   || { echo "time-compile: REFUSED — src/cklang is dirty; a report keyed by rev needs a committed tree" >&2; exit 78; }
REV="$(git -C "$REPO" rev-parse --short HEAD)"

# Absolute paths only: sample() works from $WORK, so a relative source
# would stop resolving after the first cd.
ABS=()
for s in "${SOURCES[@]}"; do
   [ -f "$s" ] || { echo "time-compile: REFUSED — no such source: $s" >&2; exit 64; }
   s="$(readlink -f "$s")"
   [ -n "$(sed -n '1s|^// exit: \([0-9]\{1,3\}\)$|\1|p' "$s")" ] \
      || { echo "time-compile: REFUSED — $s has no '// exit: N' header to verify against" >&2; exit 78; }
   ABS+=("$s")
done
SOURCES=("${ABS[@]}")

# ── core selection: first ONLINE cpu of the class, never a bad one.
# A P-core has an SMT sibling (thread_siblings_list is a pair); an E-core
# stands alone. Read from /sys, never assumed from the model name.
is_bad() { local c; for c in "${ROTATE_BAD_CPUS[@]}"; do [ "$1" = "$c" ] && return 0; done; return 1; }

pick_core() { # $1 = p|e → echoes the cpu number
   local path cpu online_f sib cls
   for path in /sys/devices/system/cpu/cpu[0-9]*; do
      cpu="${path##*/cpu}"
      online_f="$path/online"
      [ -f "$online_f" ] && [ "$(cat "$online_f")" != "1" ] && continue
      is_bad "$cpu" && continue
      sib="$(cat "$path/topology/thread_siblings_list")"
      if [[ "$sib" == *[-,]* ]]; then cls=p; else cls=e; fi
      [ "$cls" = "$1" ] && { echo "$cpu"; return 0; }
   done
   return 1
}
P_CPU="$(pick_core p)" || { echo "time-compile: REFUSED — no healthy online P-core" >&2; exit 78; }
E_CPU="$(pick_core e)" || { echo "time-compile: REFUSED — no healthy online E-core" >&2; exit 78; }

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
# The plex is DERIVED in source (PLEX_SIZE = Lexer::MAX_SOURCE + ELF_CARVE);
# read the two declared numbers and fold the same sum here.
MAXS="$(sed -n 's|^const MAX_SOURCE: Int = \([0-9]*\);$|\1|p' "$REPO/src/cklang/compiler/Lexer.ckh")"
ELFC="$(sed -n 's|^const ELF_CARVE: Int = \([0-9]*\);$|\1|p' "$REPO/src/cklang/compiler/Main.ck")"
{ [ -n "$MAXS" ] && [ -n "$ELFC" ]; } \
   || { echo "time-compile: REFUSED — MAX_SOURCE/ELF_CARVE not found; the plex derivation moved" >&2; exit 78; }
PLEX=$((MAXS + ELFC))

# ── one measured sample: $1 source, $2 cpu — sets MEAN SD MIN P50 P95 P99 MAX
DATA="$(mktemp)"
trap 'rm -f "$DATA"' EXIT
sample() {
   local src="$1" cpu="$2" expected rc fails t0 t1
   expected="$(sed -n '1s|^// exit: \([0-9]\{1,3\}\)$|\1|p' "$src")"
   taskset -cp "$cpu" $$ >/dev/null
   cp "$src" "$WORK/input.ck"
   cd "$WORK"
   rm -f a.out
   ./compiler || { echo "time-compile: REFUSED — first compile of $src exited $?" >&2; exit 1; }
   ./a.out && rc=0 || rc=$?
   [ "$rc" -eq "$expected" ] || { echo "time-compile: REFUSED — a.out exited $rc, want $expected ($src)" >&2; exit 1; }
   : > "$DATA"
   fails=0
   for _ in $(seq 1 "$RUNS"); do
      t0=${EPOCHREALTIME/./}
      ./compiler && rc=0 || rc=$?
      t1=${EPOCHREALTIME/./}
      [ "$rc" -ne 0 ] && fails=$((fails + 1))
      echo $((t1 - t0))
   done >> "$DATA"
   [ "$fails" -eq 0 ] || { echo "time-compile: REFUSED — $fails/$RUNS timed compiles exited non-zero ($src)" >&2; exit 1; }
   ./a.out && rc=0 || rc=$?
   [ "$rc" -eq "$expected" ] || { echo "time-compile: REFUSED — final a.out exited $rc, want $expected ($src)" >&2; exit 1; }
   read -r MEAN SD MIN P50 P95 P99 MAX <<< "$(sort -n "$DATA" | awk '
      { v[NR] = $1; s += $1; ss += $1 * $1 }
      END {
         n = NR; mean = s / n; sd = sqrt(ss / n - mean * mean)
         printf "%.1f %.1f %d %d %d %d %d\n", \
            mean, sd, v[1], v[int(n*0.50)], v[int(n*0.95)], v[int(n*0.99)], v[n]
      }')"
}

# ── the report ────────────────────────────────────────────────────────────
OUT="$REPO/timing/$REV.md"
mkdir -p "$REPO/timing"
MODEL="$(sed -n 's/^model name\s*: //p' /proc/cpuinfo | head -1)"

{
   echo "# Timing — \`$REV\`"
   echo
   echo "- date: $(date +%Y-%m-%d)"
   echo "- machine: $MODEL, kernel $(uname -r); degraded cpus ${ROTATE_BAD_CPUS[*]} offline"
   echo "- compiler binary: $BIN_B B · plex reservation: $PLEX B"
   echo "- protocol: \`scripts/time-compile.sh\`, $RUNS cold runs per sample — each run"
   echo "  the FULL job (process start → plex mmap → read \`input.ck\` → lex → fold →"
   echo "  emit → write \`a.out\` → exit), pinned by core class, every exit code"
   echo "  checked, output verified before and after each loop. Times in µs."
   echo
   for src in "${SOURCES[@]}"; do
      base="$(basename "$src")"
      bytes="$(wc -c < "$src")"
      expected="$(sed -n '1s|^// exit: \([0-9]\{1,3\}\)$|\1|p' "$src")"
      echo "## \`$base\` ($bytes B, expected exit $expected)"
      echo
      echo "| core | runs | mean | σ | min | p50 | p95 | p99 | max |"
      echo "|---|---|---|---|---|---|---|---|---|"
      sample "$src" "$P_CPU"
      echo "| P-core cpu$P_CPU | $RUNS | **$MEAN** | $SD | $MIN | $P50 | $P95 | $P99 | $MAX |"
      sample "$src" "$E_CPU"
      echo "| E-core cpu$E_CPU | $RUNS | **$MEAN** | $SD | $MIN | $P50 | $P95 | $P99 | $MAX |"
      echo
      echo "verified: \`a.out\` exits $expected before and after each loop ✓"
      echo
   done
   echo "## Notes"
   echo
   echo "<!-- hand-written: what this rev added to the pipeline, and what the -->"
   echo "<!-- numbers say about it. The machine wrote everything above. -->"
} > "$OUT"

echo "report written: ${OUT#"$REPO"/}"
cat "$OUT"

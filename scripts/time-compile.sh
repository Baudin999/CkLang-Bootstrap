#!/usr/bin/env bash
# time-compile.sh — one full timing report per RUN (Law 3: the protocol IS
# the claim; this file is that protocol, executable).
#
# Builds the self-hosted compiler in-container from src/cklang/compiler,
# then, for every workload source and BOTH core classes (P and E), times N
# cold host runs of it and writes the complete report to
# timing/<stamp>-<rev>.md — one committed file per measurement, no rolling
# ledger. Stamp first so `ls timing/` reads chronologically; rev second so a
# report still names the tree it measured. A commit measured twice keeps both
# observations rather than the second erasing the first.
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
# This script measures `src/cklang` (it compiles against `src/cklang/stdlib`
# and refuses a dirty `src/cklang`), so it takes the PINNED bootstrap like
# every other src/cklang tool. A timing report is a claim about a tree
# compiled by a NAMED compiler; resolving one from a build tree would key the
# report to whatever the last `cargo build` happened to leave there.
# shellcheck source=lib/bootstrap-pin.sh
source "$REPO/scripts/lib/bootstrap-pin.sh"
ck_resolve_bootstrap "$REPO" "" || exit 2
WORK=/tmp/ck-work/timing
[ ${#SOURCES[@]} -gt 0 ] || SOURCES=("$REPO/tests/corpus_pure/exit_target_64.ck")

# shellcheck source=lib/rotate-cpus.sh
source "$REPO/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "time-compile"

git -C "$REPO" diff --quiet -- src/cklang \
   || { echo "time-compile: REFUSED — src/cklang is dirty; a report keyed by rev needs a committed tree" >&2; exit 78; }
REV="$(git -C "$REPO" rev-parse --short HEAD)"
# The report file is named `<stamp>-<rev>.md`, stamp FIRST, so a plain `ls`
# of timing/ is chronological. `%Y%m%d-%H%M%S` sorts lexically exactly as it
# sorts in time, with no separator that needs quoting in a path. The rev alone
# was not enough on two counts: it does not order (a short hash sorts
# arbitrarily), and re-measuring the same commit — a new bootstrap, a rebuilt
# machine, a changed core rotation — silently OVERWROTE the previous report
# instead of recording a second observation of it.
STAMP="$(date +%Y%m%d-%H%M%S)"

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
   # The build's `ckc run` also EXECS the linked compiler once, and the
   # compiler reads `input.ck` from the work dir — seed it with the first
   # workload (sample() re-asks its verdict); an unseeded dir exits 65
   # (input unreadable) and would masquerade as a build failure. The old
   # binary is removed first so its existence after the run tells the truth:
   # binary missing = ckc.ck did not build; binary present = it built, and a
   # non-zero exit was the compiler refusing the workload.
   mkdir -p "$WORK"
   rm -f "$WORK/compiler"
   cp "${SOURCES[0]}" "$WORK/input.ck"
   # The standalone compiler compiles against ITS OWN root,
   # `src/cklang/stdlib` (owner ruling, 2026-08-16); the bootstrap and the
   # old corpus keep `tests/corpus/stdlib`.
   if ! "$CKC" --container ck-test --work timing run "$REPO/src/cklang/compiler" \
         --stdlib "$REPO/src/cklang/stdlib" >"$BUILD_LOG" 2>&1; then
      cat "$BUILD_LOG" >&2; rm -f "$BUILD_LOG"
      if [ ! -x "$WORK/compiler" ]; then
         echo "time-compile: REFUSED — the compiler build failed" >&2
      else
         echo "time-compile: REFUSED — the built compiler refused ${SOURCES[0]}" >&2
      fi
      exit 1
   fi
   rm -f "$BUILD_LOG"
fi
[ -x "$WORK/compiler" ] || { echo "time-compile: REFUSED — $WORK/compiler is missing" >&2; exit 1; }
BIN_B="$(wc -c < "$WORK/compiler")"

# ── plex reservation: the MACHINE folds the sum (Law 3) ───────────────────
# PLEX_SIZE is a const GRAPH (Main.ck over Lexer/Gen/Ir), not two literals;
# bash re-deriving it has broken twice (a5f6dc08, c51e75d1). Instead a probe
# project — the compiler's own modules, Main.ck's own `const` lines, and a
# main that RETURNS one byte of PLEX_SIZE — is compiled per byte and its
# exit code read. Drift REFUSES: a moved or renamed declaration fails the
# probe's compile; nothing here can report a stale number.
PROBE_ROOT="$(mktemp -d)"
PROBE="$PROBE_ROOT/plex-probe"
PROBE_WORK=/tmp/ck-work/timing-plex
DATA="$(mktemp)"
trap 'rm -rf "$PROBE_ROOT" "$PROBE_WORK" "$DATA"' EXIT
mkdir -p "$PROBE"
cp "$REPO"/src/cklang/compiler/* "$PROBE"/
rm "$PROBE/Main.ck"
PLEX=0
for div in 16777216 65536 256 1; do
   {
      echo "mod Main"
      echo
      grep '^const ' "$REPO/src/cklang/compiler/Main.ck"
      echo "fn main() -> Int = (PLEX_SIZE / $div) % 256"
   } > "$PROBE/Main.ck"
   rm -f "$PROBE_WORK/plex-probe"
   PROBE_LOG="$(mktemp)"
   "$CKC" --container ck-test --work timing-plex run "$PROBE" \
      --stdlib "$REPO/src/cklang/stdlib" >"$PROBE_LOG" 2>&1 && byte=0 || byte=$?
   if [ ! -x "$PROBE_WORK/plex-probe" ]; then
      cat "$PROBE_LOG" >&2; rm -f "$PROBE_LOG"
      echo "time-compile: REFUSED — the plex probe did not compile; the plex derivation moved" >&2
      exit 78
   fi
   rm -f "$PROBE_LOG"
   PLEX=$((PLEX * 256 + byte))
done

# ── one measured sample: $1 source, $2 cpu — sets MEAN SD MIN P50 P95 P99 MAX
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
OUT="$REPO/timing/$STAMP-$REV.md"
mkdir -p "$REPO/timing"
MODEL="$(sed -n 's/^model name\s*: //p' /proc/cpuinfo | head -1)"

{
   echo "# Timing — \`$REV\` @ $STAMP"
   echo
   # Full timestamp, not just the day: the filename is keyed to the second, so
   # a date-only line inside the file could not tell two same-day runs apart.
   echo "- run: $(date +%Y-%m-%dT%H:%M:%S%z)"
   echo "- machine: $MODEL, kernel $(uname -r); degraded cpus ${ROTATE_BAD_CPUS[*]} offline"
   # Which bootstrap built the compiler under test is part of the measurement,
   # not trivia: two bootstraps emit two different images from the same source.
   echo "- bootstrap: $CKC_PIN_VERSION"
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

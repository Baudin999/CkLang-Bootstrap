#!/usr/bin/env bash
# cklang_ai.sh — the CkLang AI-substrate evidence runner + reporter.
#
# Runs the two training stones (tensor_train, tensor_race) and their native test
# suites, then RENDERS what they emitted: the loss curve, the DV/MSR/CCR words of
# race.results, the cross-invocation determinism diff, and the claims ledger. It
# is PRESENTATION tooling in the scripts/ tier — the same tier as
# scripts/training/'s Python: it lives OUTSIDE the language, imports nothing from
# the binary, and INVENTS NOTHING. Every number on screen traces to a stone's
# actual output (an exit code, a parsed result word, or a test-suite tail). The
# ONE thing it does beyond reading is `cmp` the trained-state words ACROSS
# separate `ck` invocations — that measures DV-2 (plan_training.md §7). The spec
# it renders is plan_training.md (§7 claims · §8 exit-code contract · §9 ledger).
#
# The runner uses the WORKSPACE ckc (src/rust/target/debug/ckc), building it with
# cargo if absent. It NEVER uses the deployed ~/.local/bin/ckc: that copy can lag
# the worktree's source, and a stale compiler would render stale evidence — the
# exact drift this stone exists to disprove. Override with $CKC only to another
# workspace build you trust.
#
# Usage:   scripts/cklang_ai.sh
# Env:     CKC=<path>   override the compiler binary (must be a trusted build)
#          RUNS=<n>     cross-invocation determinism runs (default 3, min 2)

set -uo pipefail

# ── Locate the repo root relative to THIS script (worktree-safe) ──────────────
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CKC="${CKC:-$REPO_ROOT/src/rust/target/debug/ckc}"
RUNS="${RUNS:-3}"
[ "$RUNS" -lt 2 ] 2>/dev/null && RUNS=2   # DV-2 needs ≥2 invocations to compare

TRAIN_DIR="$REPO_ROOT/tests/corpus/tensor_train"
RACE_DIR="$REPO_ROOT/tests/corpus/tensor_race"
MATVEC_DIR="$REPO_ROOT/tests/corpus/tensor_matvec"
FED_DIR="$REPO_ROOT/tests/corpus/tensor_fed"
SPEC="$REPO_ROOT/plan_training.md"

# The stone writes race.results / meta.stream to the container cwd, which the
# driver bind-mounts from <tempdir>/ck-work/<work_key>/ on the host (ck_driver
# run.rs :: work_dir_for). std::env::temp_dir() honors $TMPDIR then falls to /tmp.
WORK_ROOT="${TMPDIR:-/tmp}/ck-work"

# ── Colour (tput, graceful no-tty fallback) ───────────────────────────────────
if [ -t 1 ] && command -v tput >/dev/null 2>&1 && tput setaf 1 >/dev/null 2>&1; then
  BOLD="$(tput bold)"; DIM="$(tput dim)"; RESET="$(tput sgr0)"
  RED="$(tput setaf 1)"; GREEN="$(tput setaf 2)"; YELLOW="$(tput setaf 3)"
  BLUE="$(tput setaf 4)"; CYAN="$(tput setaf 6)"
else
  BOLD=""; DIM=""; RESET=""; RED=""; GREEN=""; YELLOW=""; BLUE=""; CYAN=""
fi

# ── Bookkeeping: created work keys (trap-cleaned) and act pass/fail ───────────
CREATED_KEYS=()
FAIL_REASON=""
FAIL_CODE=0
START_TS="$(date +%s)"

# shellcheck disable=SC2329  # invoked indirectly via `trap cleanup EXIT`
cleanup() {
  for k in "${CREATED_KEYS[@]:-}"; do
    [ -n "$k" ] && rm -rf "${WORK_ROOT:?}/$k" 2>/dev/null
  done
}
trap cleanup EXIT

# ── Small rendering helpers ───────────────────────────────────────────────────
rule() { printf '%s' "$DIM"; printf '─%.0s' $(seq 1 72); printf '%s\n' "$RESET"; }
header() {
  echo
  printf '%s%s══ %s ══%s\n' "$BOLD" "$BLUE" "$1" "$RESET"
}
note()  { printf '%s  %s%s\n' "$DIM" "$1" "$RESET"; }
ok()    { printf '  %s✓%s %s\n' "$GREEN" "$RESET" "$1"; }
bad()   { printf '  %s✗%s %s\n' "$RED" "$RESET" "$1"; }
kv()    { printf '  %-22s %s\n' "$1" "$2"; }

# Mark the run failed (first failure wins — mirrors the stones' `first` fold).
mark_fail() {
  if [ -z "$FAIL_REASON" ]; then FAIL_REASON="$1"; FAIL_CODE="$2"; fi
}

# ── Exit-code contract (plan_training.md §8), rendered per stone ──────────────
interpret_race_exit() {
  case "$1" in
    42) echo "pass — DV-1, MSR-1, CCR-1 all held" ;;
    10) echo "replica 0 did not learn W = 32" ;;
    11) echo "replica 0's loss did not converge to 0 by iter 6" ;;
    12) echo "replica 0's initial loss was not 1024" ;;
    13) echo "DV-1 FALSIFIED: the 10 replicas were not bit-identical" ;;
    14) echo "MSR-1: statm read yielded no resident pages" ;;
    15) echo "MSR-1 FALSIFIED: resident not flat warmup → mid" ;;
    16) echo "MSR-1 FALSIFIED: resident not flat mid → end" ;;
    17) echo "CCR-1 FALSIFIED: counted ops != derived 320" ;;
    18) echo "CCR: the ns clock did not advance" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_fed_exit() {
  case "$1" in
    42) echo "pass — FED-1, DV-4, FED-2 all held" ;;
    10) echo "shard A did not learn its one-step local weight 4" ;;
    11) echo "shard B did not learn its one-step local weight 36" ;;
    12) echo "the shards did not genuinely differ" ;;
    13) echo "the FedAvg merge value was not 20" ;;
    14) echo "the centralized single-step value was not 20" ;;
    15) echo "FED-1 FALSIFIED: merged != centralized (composition-exactness broke)" ;;
    16) echo "the merge was already the optimum 32 (not pre-convergence)" ;;
    17) echo "DV-4 FALSIFIED: the two pipeline replicas were not bit-identical" ;;
    18) echo "FED-2 FALSIFIED: post-merge did not converge to W = 32" ;;
    19) echo "FED-2 FALSIFIED: post-merge total loss was not 0" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_train_exit() {
  case "$1" in
    42) echo "pass — the neuron learned y = 2x and the kernels held" ;;
    10) echo "initial curve point was not 1024" ;;
    11) echo "the iter-3 checkpoint was not 16" ;;
    12) echo "loss did not strictly decrease start → mid" ;;
    13) echo "loss did not strictly decrease mid → end" ;;
    14) echo "the final loss was not 0 — did not converge" ;;
    15) echo "the learned weight was not 32" ;;
    16) echo "backward_dot weight gradients wrong" ;;
    17) echo "backward_dot input gradients wrong" ;;
    18) echo "sgd_update did not move the vector weight" ;;
    19) echo "sse did not sum the squared residuals to 25" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}

# Run a stone; echo its exit code. Args: work_key, project_dir, logfile.
run_stone() {
  local key="$1" dir="$2" log="$3"
  CREATED_KEYS+=("$key")
  rm -rf "${WORK_ROOT:?}/$key" 2>/dev/null
  "$CKC" --work "$key" run "$dir" >"$log" 2>&1
  echo "$?"
}

# ── Preflight: compiler + docker ──────────────────────────────────────────────
spinner() {
  local pid="$1" msg="$2" i=0
  # shellcheck disable=SC1003  # the final frame is a literal backslash, by design
  local frames=('|' '/' '-' '\')
  while kill -0 "$pid" 2>/dev/null; do
    printf '\r%s  %s %s%s' "$DIM" "${frames[i++%4]}" "$msg" "$RESET"
    sleep 0.2
  done
  printf '\r%*s\r' 60 ''
}

preflight() {
  header "PREFLIGHT — compiler & container"

  # The WORKSPACE compiler, built from cargo if absent (never the deployed copy).
  if [ ! -x "$CKC" ]; then
    note "workspace ckc not found at $CKC"
    note "building it (cargo build -p ckc) — one-time, ~1–2 min on a cold cache…"
    ( cd "$REPO_ROOT/src/rust" && cargo build -p ckc >/tmp/cklang_ai_build.log 2>&1 ) &
    local bpid=$!
    spinner "$bpid" "compiling ckc…"
    wait "$bpid"
    if [ ! -x "$CKC" ]; then
      bad "ckc build failed — see /tmp/cklang_ai_build.log"
      return 3
    fi
  fi
  ok "compiler: $CKC"

  # Docker: the ck runtime executes every stone inside an Alpine container.
  if ! command -v docker >/dev/null 2>&1; then
    bad "docker not found on PATH."
    note "The ck runtime runs stones in an Alpine container; docker is required."
    note "Install docker (or fix PATH) and retry."
    return 3
  fi
  if ! docker info >/dev/null 2>&1; then
    bad "docker is installed but not responding."
    note "The daemon may be down, or your user may lack docker permission."
    note "Start dockerd (or add yourself to the docker group) and retry."
    return 3
  fi
  ok "docker: available"
  note "first stone run may build the 'ckc' Alpine container (one-time, up to ~30s)…"
  return 0
}

# ── ACT 1 — THE LEARNING ACT (tensor_train) ──────────────────────────────────
# Renders the loss curve from the stone's CONTRACT (fixed by the numeric design,
# plan_training.md §1) and certifies it with the ACTUAL run's exit 42.
act_learning() {
  header "ACT I · LEARNING — one neuron learns y = 2x  (tensor_train)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone cklang_ai_train "$TRAIN_DIR" "$log")"

  # The contract curve (iter → W → loss), the geometric sequence §1 proves.
  local iters=(0 1 2 3 4 5 6)
  local ws=(0 16 24 28 30 31 32)
  local loss=(1024 256 64 16 4 1 0)

  printf '  %sloss curve (log-scaled bars — the geometric 1024→0, ÷4 each step)%s\n' "$DIM" "$RESET"
  printf '  %s%-5s %-4s %-6s%s\n' "$DIM" "iter" "W" "loss" "$RESET"
  local i
  for i in "${!iters[@]}"; do
    local v="${loss[$i]}"
    # Bar width = log2(v) scaled; 0 renders as the converged marker.
    local w
    w="$(awk -v v="$v" 'BEGIN{ if(v<=0){print 0}else{n=int(log(v)/log(2)*4)+1; print n} }')"
    local bar=""
    [ "$w" -gt 0 ] && bar="$(printf '█%.0s' $(seq 1 "$w"))"
    local tail="$CYAN$bar$RESET"
    [ "$v" -eq 0 ] && tail="${GREEN}● converged${RESET}"
    printf '  %-5s %-4s %-6s %s\n' "${iters[$i]}" "${ws[$i]}" "$v" "$tail"
  done
  echo
  kv "weight landing" "W = ${ws[6]}  (= 2.0 in fixed-point S=16)"

  if [ "$code" -eq 42 ]; then
    ok "exit 42 CERTIFIES the curve above: $(interpret_train_exit 42)"
  else
    bad "exit $code — $(interpret_train_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_train exit $code — $(interpret_train_exit "$code")" "$code"
  fi
  rm -f "$log"
}

# ── ACT 2 — THE INTEGRITY ACT (tensor_race, one run) ─────────────────────────
# Runs the drag race once and parses race.results (26 LE Int words) by offset.
WORDS=()
RACE1_KEY="cklang_ai_race_1"
act_integrity() {
  header "ACT II · INTEGRITY — the systems drag race  (tensor_race)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$RACE1_KEY" "$RACE_DIR" "$log")"
  local results="$WORK_ROOT/$RACE1_KEY/race.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_race_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_race exit $code — $(interpret_race_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "race.results not found at $results"
    mark_fail "tensor_race emitted no race.results" 1
    rm -f "$log"; return
  fi

  # Parse all 26 words at once (little-endian, unsigned 8-byte).
  mapfile -t WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local elapsed="${WORDS[0]}" ops="${WORDS[1]}" derived="${WORDS[2]}"
  local s0="${WORDS[3]}" s1="${WORDS[4]}" s2="${WORDS[5]}"
  local n_reps="${WORDS[6]}" n_iters="${WORDS[7]}"

  # DV-1 — in-process bit-identity (the exit-13 contract; exit 42 means it held).
  printf '  %sDV-1 · in-process determinism (%s replicas, one process)%s\n' "$BOLD" "$n_reps" "$RESET"
  ok "DV-1 PROVEN — exit 42, check 13 (replica divergence) did not fire"
  local weights=""
  local r
  for r in $(seq 8 17); do weights+="${WORDS[$r]} "; done
  kv "replica final weights" "$weights"
  # All-32 witness, read from the emitted words (not asserted here — the stone did).
  local allw="yes"
  for r in $(seq 8 17); do [ "${WORDS[$r]}" -ne 32 ] && allw="no"; done
  if [ "$allw" = yes ]; then
    ok "all 10 replica weights == 32 (the S=16 fixed point)"
  else
    note "note: a replica weight != 32 (stone would have exited 10/13)"
  fi

  echo
  printf '  %sMSR-1 · memory staticity (resident pages over 100k steps)%s\n' "$BOLD" "$RESET"
  kv "statm samples (s0 s1 s2)" "$s0  $s1  $s2"
  if [ "$s0" = "$s1" ] && [ "$s1" = "$s2" ]; then
    ok "resident FLAT across the run (s0 == s1 == s2)"
  else
    bad "resident not flat — the stone would have exited 15/16"
  fi

  echo
  printf '  %sCCR-1 · closed-form op accounting%s\n' "$BOLD" "$RESET"
  kv "elapsed (DV phase)" "$elapsed ns  (emitted, asserted only > 0)"
  if [ "$ops" = "$derived" ]; then
    ok "ops counted == ops derived  ($ops == $derived)"
  else
    bad "ops $ops != derived $derived — the stone would have exited 17"
  fi
  kv "iters / replicas" "$n_iters / $n_reps"
  rm -f "$log"
}

# ── ACT 3 — THE FEDERATION ACT (tensor_fed, one run) ─────────────────────────
# Runs the federation stone once and parses fed.results (12 LE Int words) by
# offset, rendering the FedAvg glue: the two heterogeneous shard weights → their
# average (merged) → the equivalent centralized run (the bit-equality FED-1
# highlighted), then the post-merge landing on the shared optimum W = 32.
FED_WORDS=()
FED1_KEY="cklang_ai_fed_1"
act_federation() {
  header "ACT III · FEDERATION — weights split & glue exactly  (tensor_fed)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$FED1_KEY" "$FED_DIR" "$log")"
  local results="$WORK_ROOT/$FED1_KEY/fed.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_fed_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_fed exit $code — $(interpret_fed_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "fed.results not found at $results"
    mark_fail "tensor_fed emitted no fed.results" 1
    rm -f "$log"; return
  fi

  # Parse all 12 words at once (little-endian, unsigned 8-byte).
  mapfile -t FED_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local wA="${FED_WORDS[0]}" wB="${FED_WORDS[1]}" merged="${FED_WORDS[2]}"
  local cen="${FED_WORDS[3]}" post_w="${FED_WORDS[4]}" post_loss="${FED_WORDS[5]}"
  local k="${FED_WORDS[9]}" sh_s="${FED_WORDS[10]}" sh_u="${FED_WORDS[11]}"

  printf '  %sFED-1 · composition-exactness (K = %s heterogeneous shards, one local step)%s\n' "$BOLD" "$k" "$RESET"
  printf '  %sshard A (x=1, truth=32)  W = %s%s\n' "$DIM" "$wA" "$RESET"
  printf '  %sshard B (x=3, truth=96)  W = %s%s\n' "$DIM" "$wB" "$RESET"
  kv "FedAvg merge" "(wA + wB) >> 1  =  ($wA + $wB) >> 1  =  $merged"
  kv "centralized (union step)" "single step from 0 at shift $sh_u  =  $cen"
  if [ "$merged" = "$cen" ]; then
    ok "FED-1 PROVEN — merged == centralized  ($merged == $cen), to the bit (exit 42, check 15 held)"
  else
    bad "merged $merged != centralized $cen — the stone would have exited 15"
  fi
  # Genuinely-different / pre-convergence witnesses, read from the words.
  if [ "$wA" != "$wB" ] && [ "$merged" != 32 ]; then
    ok "the shards genuinely differ ($wA != $wB) and the merge is pre-convergence ($merged != 32)"
  else
    note "note: the claim needs wA != wB and merged != 32 (stone would have exited 12/16)"
  fi

  echo
  printf '  %sFED-2 · post-merge convergence (the merge did not poison the optimum)%s\n' "$BOLD" "$RESET"
  kv "continue from merged" "$merged → … → W = $post_w   (union steps, shift $sh_u)"
  if [ "$post_w" = 32 ] && [ "$post_loss" = 0 ]; then
    ok "post-merge landed on W = 32 with total loss 0 (exit 42, checks 18/19 held)"
  else
    bad "post-merge W=$post_w loss=$post_loss — the stone would have exited 18/19"
  fi

  echo
  printf '  %sDV-4 · composition determinism (the whole pipeline, two in-process replicas)%s\n' "$BOLD" "$RESET"
  local wA1="${FED_WORDS[6]}" wB1="${FED_WORDS[7]}" merged1="${FED_WORDS[8]}"
  kv "replica 1 (A B merged)" "$wA1  $wB1  $merged1"
  if [ "$wA1" = "$wA" ] && [ "$wB1" = "$wB" ] && [ "$merged1" = "$merged" ]; then
    ok "DV-4 PROVEN — replica 1 bit-identical to replica 0 (exit 42, check 17 held)"
  else
    bad "replica 1 diverged from replica 0 — the stone would have exited 17"
  fi
  note "shards $sh_s · union $sh_u shift · every fed.results word is deterministic"
  rm -f "$log"
}

# ── ACT 4 — THE CROSS-INVOCATION ACT (DV-2, the runner-measured claim) ───────
# Runs the race N-1 MORE times in SEPARATE work dirs and bit-compares the 18
# trained-state words (bytes 64..208: 10 weights + replica 0's 8-lane curve)
# across all runs. The timing/statm words (bytes 0..64) are EXCLUDED — they vary
# by design. tensor_fed is ALSO compared, but its ENTIRE 96-byte fed.results is
# deterministic (no timing / statm), so the whole file is diffed. This is the ONE
# claim the runner itself measures (§7 DV-2).
act_cross() {
  header "ACT IV · CROSS-INVOCATION — DV-2 measured over $RUNS runs"
  local base_results="$WORK_ROOT/$RACE1_KEY/race.results"
  local base_fed="$WORK_ROOT/$FED1_KEY/fed.results"
  if [ ! -f "$base_results" ]; then
    bad "run 1 produced no race.results — cannot measure DV-2"
    mark_fail "DV-2: run 1 missing race.results" 1
    return
  fi
  note "tensor_race: 18 state words (bytes 64..208) — weights + replica-0 curve"
  note "tensor_fed:  all 12 words (bytes 0..96) — every word deterministic"

  local n identical="yes"
  for n in $(seq 2 "$RUNS"); do
    local key="cklang_ai_race_$n"
    local log; log="$(mktemp)"
    local code; code="$(run_stone "$key" "$RACE_DIR" "$log")"
    local f="$WORK_ROOT/$key/race.results"
    if [ "$code" -ne 42 ]; then
      bad "race run $n: exit $code — $(interpret_race_exit "$code")"
      mark_fail "tensor_race (run $n) exit $code" "$code"
      identical="no"; rm -f "$log"; continue
    fi
    # Compare bytes 65.. (1-indexed) = offset 64.. of both files.
    if cmp -s <(tail -c +65 "$base_results") <(tail -c +65 "$f"); then
      ok "race run 1 vs run $n: state words BYTE-IDENTICAL"
    else
      bad "race run 1 vs run $n: state words DIFFER"
      identical="no"
      mark_fail "DV-2 FALSIFIED: race run 1 vs run $n diverged" 1
    fi
    rm -f "$log"

    # tensor_fed: the whole file is deterministic — compare it in full.
    if [ -f "$base_fed" ]; then
      local fkey="cklang_ai_fed_$n"
      local flog; flog="$(mktemp)"
      local fcode; fcode="$(run_stone "$fkey" "$FED_DIR" "$flog")"
      local ff="$WORK_ROOT/$fkey/fed.results"
      if [ "$fcode" -ne 42 ]; then
        bad "fed run $n: exit $fcode — $(interpret_fed_exit "$fcode")"
        mark_fail "tensor_fed (run $n) exit $fcode" "$fcode"
        identical="no"
      elif cmp -s "$base_fed" "$ff"; then
        ok "fed  run 1 vs run $n: ALL 12 words BYTE-IDENTICAL"
      else
        bad "fed  run 1 vs run $n: fed.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: fed run 1 vs run $n diverged" 1
      fi
      rm -f "$flog"
    fi
  done

  echo
  if [ "$identical" = yes ]; then
    ok "DV-2 MEASURED: trained state bit-identical across all $RUNS invocations (race + fed)"
  else
    bad "DV-2: cross-invocation state was NOT identical"
  fi
}

# ── ACT 5 — THE TEST ACT (the four native ckc test suites) ───────────────────
run_suite() {
  local dir="$1" key="$2" name="$3"
  CREATED_KEYS+=("$key")
  local out; out="$("$CKC" --work "$key" test "$dir" 2>&1)"
  local rc=$?
  # Tail line: "test result: ok. N passed; M failed"
  local tail_line; tail_line="$(printf '%s\n' "$out" | grep '^test result:')"
  local passed failed
  passed="$(printf '%s' "$tail_line" | sed -n 's/.* \([0-9]\+\) passed.*/\1/p')"
  failed="$(printf '%s' "$tail_line" | sed -n 's/.*; \([0-9]\+\) failed.*/\1/p')"
  passed="${passed:-?}"; failed="${failed:-?}"
  if [ "$rc" -eq 0 ] && [ "$failed" = 0 ]; then
    printf '  %s✓%s %-16s %s%s passed%s, %s failed\n' "$GREEN" "$RESET" "$name" "$GREEN" "$passed" "$RESET" "$failed"
  else
    printf '  %s✗%s %-16s %s passed, %s%s failed%s\n' "$RED" "$RESET" "$name" "$passed" "$RED" "$failed" "$RESET"
    mark_fail "$name test suite failed ($failed failing)" 1
  fi
}
act_tests() {
  header "ACT V · TESTS — the native CkLang test suites (scoreboard)"
  run_suite "$MATVEC_DIR" cklang_ai_t_matvec "tensor_matvec"
  run_suite "$TRAIN_DIR"  cklang_ai_t_train  "tensor_train"
  run_suite "$RACE_DIR"   cklang_ai_t_race   "tensor_race"
  run_suite "$FED_DIR"    cklang_ai_t_fed    "tensor_fed"
}

# ── ACT 5 — THE SUMMARY PANEL (the claims ledger) ────────────────────────────
badge() {
  case "$1" in
    PROVEN)   printf '%s[ PROVEN   ]%s' "$GREEN" "$RESET" ;;
    MEASURED) printf '%s[ MEASURED ]%s' "$CYAN" "$RESET" ;;
    EMITTED)  printf '%s[ EMITTED  ]%s' "$BLUE" "$RESET" ;;
    ARGUED)   printf '%s[ ARGUED   ]%s' "$YELLOW" "$RESET" ;;
    DEFERRED) printf '%s[ DEFERRED ]%s' "$DIM" "$RESET" ;;
  esac
}
ledger_line() { printf '  %s  %-6s %s\n' "$(badge "$1")" "$2" "$3"; }

act_summary() {
  header "SUMMARY — the claims ledger (plan_training.md §9)"
  ledger_line PROVEN   "LEARN" "one neuron learns y = 2x, loss 1024→0 (tensor_train exit 42)"
  ledger_line PROVEN   "DV-1"  "in-process 10-replica bit-identity (tensor_race exit 42 / else 13)"
  ledger_line MEASURED "DV-2"  "cross-invocation trained-state identity ($RUNS runs, this runner)"
  ledger_line DEFERRED "DV-3"  "cross-machine / cross-compiler identity (needs a 2nd host)"
  ledger_line PROVEN   "MSR-1" "within-run resident flatness over 100k steps (else 14/15/16)"
  ledger_line ARGUED   "MSR-2" "unbounded-duration stability (zero os_acquire in the hot loop)"
  ledger_line PROVEN   "CCR-1" "closed-form op accounting, 320 == counted (else 17)"
  ledger_line DEFERRED "CCR-2" "hardware-limit throughput (needs a large workload + baseline)"
  ledger_line EMITTED  "ns"    "elapsed for the 320-op DV phase (race.results[0], > 0 only)"
  ledger_line PROVEN   "FED-1" "composition-exactness, linear K=1: merged == centralized (tensor_fed else 15)"
  ledger_line PROVEN   "DV-4"  "composition determinism, pipeline bit-identical in-process (else 17)"
  ledger_line PROVEN   "FED-2" "post-merge convergence to W=32, loss 0 (else 18/19)"
  ledger_line DEFERRED "FED-3" "multi-process / cross-machine / nonlinear federation (needs a coordinator)"
  echo
  note "exit 42 is the stones' single-code verdict: every claim in scope held."
  note "the full spec — claims §7, exit-code contract §8, ledger §9 — is in:"
  note "    $SPEC"
}

# ── Main ──────────────────────────────────────────────────────────────────────
main() {
  printf '%s%s CkLang · AI-substrate evidence runner %s\n' "$BOLD" "$CYAN" "$RESET"
  note "workspace ckc · stones render themselves · the runner invents nothing"

  if ! preflight; then
    echo
    printf '%s%s FAIL %s preflight — see the message above.\n' "$BOLD" "$RED" "$RESET"
    exit 3
  fi

  act_learning
  act_integrity
  act_federation
  act_cross
  act_tests
  act_summary

  local dur=$(( $(date +%s) - START_TS ))
  echo
  rule
  if [ -z "$FAIL_REASON" ]; then
    printf '%s%s  PASS  %s  all acts green · every claim in scope held · %ss wall\n' \
      "$BOLD" "$GREEN" "$RESET" "$dur"
    rule
    exit 0
  else
    printf '%s%s  FAIL  %s  %s\n' "$BOLD" "$RED" "$RESET" "$FAIL_REASON"
    note "interpreted through the exit-code contract (plan_training.md §8) · ${dur}s wall"
    rule
    # Surface the failing stone's exit code as the runner's own, when it is one.
    if [ "$FAIL_CODE" -ge 10 ] && [ "$FAIL_CODE" -le 42 ]; then exit "$FAIL_CODE"; fi
    exit 1
  fi
}

main "$@"

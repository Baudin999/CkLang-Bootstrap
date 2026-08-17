#!/usr/bin/env bash
# cklang_ai.sh — the CkLang AI-substrate evidence runner + reporter.
#
# Runs the training stones (tensor_train, tensor_race, tensor_fed,
# tensor_backprop, tensor_attention, tensor_compose, tensor_bisect, tensor_unlearn,
# tensor_isolate) and their native test suites, then RENDERS what they emitted: the
# loss curve, the DV/MSR/CCR words of race.results, the FedAvg glue, the matmul
# forward/backward/descent of backprop.results, the integer-native hard-attention
# words of attention.results, the certified-block-injection words of
# compose.results, the bisectable-training-run words of bisect.results, the
# exact-unlearning-by-replay words of unlearn.results, the provable-non-interference
# words of isolate.results, the exact-unlearning-of-ONE-GAME words of
# ttt_unlearn.results, the verifiable-federation words of ttt_fed.results, the
# cross-invocation determinism diff, and the claims ledger. It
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
#
# NOT a candidate for the bootstrap pin (scripts/.env), deliberately: this is a
# BOOTSTRAP-SURFACE tool. It drives `tests/corpus/tensor_{train,race,matvec}`,
# the bootstrap's own oracle, against the freshest workspace build — the drift
# this stone exists to disprove is drift in THAT compiler, so pinning it would
# defeat the purpose. It travels with `src/rust` and `tests/corpus/` when the
# bootstrap moves to its own repo.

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
BACKPROP_DIR="$REPO_ROOT/tests/corpus/tensor_backprop"
ATTENTION_DIR="$REPO_ROOT/tests/corpus/tensor_attention"
COMPOSE_DIR="$REPO_ROOT/tests/corpus/tensor_compose"
BISECT_DIR="$REPO_ROOT/tests/corpus/tensor_bisect"
UNLEARN_DIR="$REPO_ROOT/tests/corpus/tensor_unlearn"
ISOLATE_DIR="$REPO_ROOT/tests/corpus/tensor_isolate"
FEDV2_DIR="$REPO_ROOT/tests/corpus/tensor_fedv2"
XOR_DIR="$REPO_ROOT/tests/corpus/tensor_xor"
TTT_DIR="$REPO_ROOT/tests/corpus/tensor_ttt"
TTTU_DIR="$REPO_ROOT/tests/corpus/tensor_ttt_unlearn"
TTTF_DIR="$REPO_ROOT/tests/corpus/tensor_ttt_fed"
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
CROSS_IDENTICAL=""   # set by act_cross: "yes"/"no" — the DV-2 verdict the comparison ACT cites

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
interpret_backprop_exit() {
  case "$1" in
    42) echo "pass — MM-1, MM-2, MM-3 all held" ;;
    10) echo "forward C[0,0] was not 58" ;;
    11) echo "forward C[0,1] was not 64" ;;
    12) echo "forward C[1,0] was not 139" ;;
    13) echo "forward C[1,1] was not 154" ;;
    14) echo "MM-2 FALSIFIED: dA = dC·Bᵀ (backward over transposed view) wrong" ;;
    15) echo "MM-2 FALSIFIED: dB = Aᵀ·dC (backward over transposed view) wrong" ;;
    16) echo "MM-2 FALSIFIED: Cᵀ = Bᵀ·Aᵀ (all strides swapped) wrong" ;;
    17) echo "MM-3: descent initial loss was not 6400" ;;
    18) echo "MM-3: descent post-step loss was not 538" ;;
    19) echo "MM-3 FALSIFIED: the loss did not strictly decrease" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_attention_exit() {
  case "$1" in
    42) echo "pass — ATT-1, ATT-2, ATT-3 all held" ;;
    10) echo "ATT-1 FALSIFIED: scores S = Q·Kᵀ (matmul, K swapped) wrong" ;;
    11) echo "ATT-1 FALSIFIED: selection argmax (first-max-wins, incl. tie) wrong" ;;
    12) echo "ATT-1 FALSIFIED: margins (δ-confidence + tie=0) wrong" ;;
    13) echo "ATT-1 FALSIFIED: output gather O = V[sel] wrong" ;;
    14) echo "ATT-2 FALSIFIED: sparse gradient — selected rows / non-selected EXACTLY-zero wrong" ;;
    15) echo "ATT-2 FALSIFIED: non-selected V row not BIT-UNCHANGED (sentinel did not survive)" ;;
    16) echo "ATT-3: training initial loss was not 8843" ;;
    17) echo "ATT-3 FALSIFIED: the loss did not strictly decrease" ;;
    18) echo "ATT-3 FALSIFIED: did not converge exactly (loss 0 / routed rows at target)" ;;
    19) echo "ATT-3 FALSIFIED: an un-routed V row moved (must be bit-unchanged)" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_compose_exit() {
  case "$1" in
    42) echo "pass — CMP-1, CMP-2, CMP-3 all held" ;;
    10) echo "stage-1 block did not certify to Wb = [16,16] / curve checkpoints" ;;
    11) echo "stage-1 block did not converge (final loss != 0)" ;;
    12) echo "CMP-1 FALSIFIED: injected Wb did not bit-equal the certified witness" ;;
    13) echo "CMP-1 FALSIFIED: in-situ re-check — fb(x) did not reproduce the certified output 32" ;;
    14) echo "CMP-2 FALSIFIED: the guard sentinel was not bit-unchanged (layout-safety)" ;;
    15) echo "CMP-3: stage-2 initial loss was not 16384" ;;
    16) echo "CMP-3 FALSIFIED: the stage-2 loss did not strictly decrease" ;;
    17) echo "CMP-3 FALSIFIED: did not converge exactly (final loss != 0)" ;;
    18) echo "CMP-3 FALSIFIED: Wn did not learn the scale c = 4" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_bisect_exit() {
  case "$1" in
    42) echo "pass — BIS-1, BIS-2 all held" ;;
    10) echo "the clean run did not learn W = 32 (the reference curve broke)" ;;
    11) echo "BIS-1: the shared prefix was not bit-equal before c (index 4)" ;;
    12) echo "BIS-1: the histories were not bit-equal AT step c (index 5)" ;;
    13) echo "BIS-1 FALSIFIED: the histories did not first differ at c+1 (index 6)" ;;
    14) echo "BIS-1 FALSIFIED: the scan did not find the divergence at exactly c+1 = 6" ;;
    15) echo "BIS-1 FALSIFIED: the divergence did not persist to the end (final 32 == corrupted)" ;;
    16) echo "BIS-2 FALSIFIED: the bisection did not land on the culprit c = 5" ;;
    17) echo "BIS-2 FALSIFIED: the replay count != ceil(log2 N) = 3" ;;
    18) echo "BIS-2 FALSIFIED: the total replayed steps != the closed-form 15" ;;
    19) echo "BIS-2 FALSIFIED: the bisection was not deterministic (two in-process runs differed)" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_unlearn_exit() {
  case "$1" in
    42) echo "pass — UNL-1, UNL-2, UNL-3, DV, BIS-3 all held" ;;
    10) echo "the from-scratch-without-u ground truth did not learn W = 32" ;;
    11) echo "the original (WITH u) final was not W = 40 (influence baseline)" ;;
    12) echo "UNL-1: the resumed checkpoint cp[2] = W_4 was not 30" ;;
    13) echo "UNL-1 FALSIFIED: unlearned did not bit-equal from-scratch-without-u" ;;
    14) echo "UNL-1 FALSIFIED: the unlearned weight was not the clean optimum 32" ;;
    15) echo "UNL-2 FALSIFIED: the influence delta (40 - 32) was not 8" ;;
    16) echo "UNL-2 FALSIFIED: original == unlearned (vacuous unlearn — the sample did nothing)" ;;
    17) echo "UNL-3 FALSIFIED: the unlearn replay steps != N-p-1 = 3" ;;
    18) echo "UNL-3 FALSIFIED: the from-scratch steps != N-1 = 7" ;;
    19) echo "UNL-3 FALSIFIED: the resume step p = (u>>1)<<1 was not 4" ;;
    20) echo "DV FALSIFIED: the unlearn pipeline was not deterministic (two in-process runs differed)" ;;
    21) echo "BIS-3 FALSIFIED: checkpoint-spaced bisection onset != u+1 = 6" ;;
    22) echo "BIS-3 FALSIFIED: total replay steps != 1 (closed-form, vs from-zero 15)" ;;
    23) echo "BIS-3 FALSIFIED: the replay count != ceil(log2 N) = 3" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_isolate_exit() {
  case "$1" in
    42) echo "pass — ISO-1, ISO-2, DV all held" ;;
    10) echo "class-A-only: partition A did not learn TA = 4 in isolation" ;;
    11) echo "ISO-1a FALSIFIED: partition-B sentinel not bit-unchanged (555 did not survive)" ;;
    12) echo "class-B-only: partition B did not learn TB = 8 in isolation" ;;
    13) echo "ISO-1b FALSIFIED: partition-A sentinel not bit-unchanged (444 did not survive)" ;;
    14) echo "ISO-1c FALSIFIED: interleaved WA final != 4 (its own class-A trajectory)" ;;
    15) echo "ISO-1c FALSIFIED: interleaved WB final != 8 (its own class-B trajectory)" ;;
    16) echo "ISO-1c FALSIFIED: interleaved WA != A-only WA (interleaving coupled the partitions)" ;;
    17) echo "ISO-1c FALSIFIED: interleaved WB != B-only WB (interleaving coupled the partitions)" ;;
    18) echo "ISO-1c FALSIFIED: a guard lane moved (707/717/727 — layout safety broke)" ;;
    19) echo "ISO-1c FALSIFIED: WA moved through a class-B step (partition A not frozen)" ;;
    20) echo "ISO-1c FALSIFIED: WB moved through a class-A step (partition B not frozen)" ;;
    21) echo "ISO-2 FALSIFIED: class A did not converge (loss != 0)" ;;
    22) echo "ISO-2 FALSIFIED: class B did not converge (loss != 0)" ;;
    23) echo "ISO-2 FALSIFIED: counted class-A steps != 4" ;;
    24) echo "ISO-2 FALSIFIED: counted class-B steps != 4" ;;
    25) echo "DV FALSIFIED: the pipeline was not deterministic (two in-process runs differed)" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_fedv2_exit() {
  case "$1" in
    42) echo "pass — FED-4, FED-5, DV all held" ;;
    10) echo "shard 0 (honest) replayed weight was not 4" ;;
    11) echo "shard 0 submitted weight was not 4" ;;
    12) echo "FED-4 FALSIFIED: shard 0 verdict not PASS (submitted != replayed)" ;;
    13) echo "shard 1 (honest) replayed weight was not 36" ;;
    14) echo "shard 1 submitted weight was not 36" ;;
    15) echo "FED-4 FALSIFIED: shard 1 verdict not PASS (submitted != replayed)" ;;
    16) echo "the two honest submissions did not genuinely differ" ;;
    17) echo "shard 2 declared-work replay (2 steps) was not 24" ;;
    18) echo "shard 2 corrupted submission was not 28 (in-range wrong weights)" ;;
    19) echo "FED-5 FALSIFIED: shard 2 (wrong weights) verdict not FAIL" ;;
    20) echo "shard 3 declared-work replay (1 step) was not 4" ;;
    21) echo "shard 3 steps-lie submission was not 8 (in-range)" ;;
    22) echo "FED-5 FALSIFIED: shard 3 (steps lie) verdict not FAIL" ;;
    23) echo "the verified count was not 2 (a power of two)" ;;
    24) echo "FED-5 FALSIFIED: the verified merge was not 20" ;;
    25) echo "the verified merge was already the optimum 32 (not pre-convergence)" ;;
    26) echo "the naive merge over all four was not 19" ;;
    27) echo "FED-5 FALSIFIED: naive == verified (no divergence — statistics witness broke)" ;;
    28) echo "FED-5 FALSIFIED: post-merge did not converge to W = 32 (federation did not survive)" ;;
    29) echo "post-merge total loss was not 0" ;;
    30) echo "CCR: total replay steps was not the closed-form 5" ;;
    31) echo "DV FALSIFIED: the verifiable pipeline was not deterministic (two runs differed)" ;;
    32) echo "FED-6: submissions did not sort ascending to [4,8,28,36]" ;;
    33) echo "FED-6: the trimmed mean was not 18 (drop min/max, average {8,28})" ;;
    34) echo "FED-6 FALSIFIED: trim did not accept the Byzantine pair / drop the honest pair (verdict-sums != 0/2)" ;;
    35) echo "FED-6: the median was not 18 (even-K middle-two average)" ;;
    36) echo "FED-6 FALSIFIED: trimmed/median == verified merge (no divergence from the checked answer)" ;;
    37) echo "FED-6 FALSIFIED: no first-step divergence (from 18 vs from 20 did not part at step 1)" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_xor_exit() {
  case "$1" in
    42) echo "pass — XOR-1, XOR-2, XOR-3 all held" ;;
    10) echo "XOR-1 FALSIFIED: per-sample predictions were not (0,1,1,0)" ;;
    11) echo "XOR-1 FALSIFIED: final W1 was not [[-2,1],[1,-3],[0,0]]" ;;
    12) echo "XOR-1 FALSIFIED: final w2 was not (1,1)" ;;
    13) echo "XOR-2: linear control initial loss was not 12" ;;
    14) echo "XOR-2: linear control loss was not 10" ;;
    15) echo "XOR-2 FALSIFIED: linear control stagnation loss was not L* = 2" ;;
    16) echo "XOR-2 FALSIFIED: linear fixed point not bit-frozen at w = (0,0,1)" ;;
    17) echo "XOR-3: MLP loss curve head was not 14" ;;
    18) echo "XOR-3: MLP loss was not 1" ;;
    19) echo "XOR-3 FALSIFIED: the MLP did not converge exactly (loss != 0)" ;;
    20) echo "XOR-3 FALSIFIED: the ReLU mask was not bit-constant across forwards / not the hand table" ;;
    21) echo "XOR-3 FALSIFIED: W1 did not move (W1_final == W1_init — no gradient through the nonlinearity)" ;;
    22) echo "XOR-3 FALSIFIED: the converged weights were not a fixed point (an extra step moved them)" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_ttt_exit() {
  case "$1" in
    42) echo "pass — TTT-1 … TTT-7 all held" ;;
    10) echo "TTT-1 FALSIFIED: empty-board outcome was not a draw" ;;
    11) echo "TTT-1 FALSIFIED: a named label/outcome or the 2423 label domain was wrong" ;;
    12) echo "TTT-2 FALSIFIED: the tactical dataset was not 2010 states" ;;
    13) echo "TTT-2 FALSIFIED: the win/block split was not 1498/512" ;;
    14) echo "TTT-3 FALSIFIED: the initial closed-form loss was not 4792" ;;
    15) echo "TTT-4 FALSIFIED: training did not converge exactly (loss != 0)" ;;
    16) echo "TTT-4 FALSIFIED: convergence was not at the closed epoch 17" ;;
    17) echo "TTT-4 FALSIFIED: the 18-word loss trajectory did not match" ;;
    18) echo "TTT-5 FALSIFIED: policy did not play the perfect move on all 2010" ;;
    19) echo "TTT-6 FALSIFIED: a per-epoch weight-sum was not 0" ;;
    20) echo "TTT-7 FALSIFIED: the two in-process runs diverged" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_ttt_unlearn_exit() {
  case "$1" in
    42) echo "pass — TUL-1 … TUL-5, DV all held" ;;
    10) echo "the original (LANDED) head hash was not 12898097497737624469" ;;
    11) echo "TUL-2 FALSIFIED: original W_1024 did not bit-equal the shortened list's own W_1024" ;;
    12) echo "TUL-1 FALSIFIED: the resume step p was not strictly before i0 (0 < p < i0)" ;;
    13) echo "TUL-1 FALSIFIED: unlearn head did not bit-equal fresh-without head" ;;
    14) echo "TUL-1 FALSIFIED: unlearn hash != fresh hash" ;;
    15) echo "TUL-3 FALSIFIED: influence vacuous (orig hash == unlearn hash)" ;;
    16) echo "TUL-3 FALSIFIED: no head word differed (delta_words == 0)" ;;
    17) echo "TUL-4 FALSIFIED: unlearn replay steps != 17n'−p = 33095" ;;
    18) echo "TUL-4 FALSIFIED: from-scratch steps != 17n' = 34119" ;;
    19) echo "TUL-4 FALSIFIED: the reused prefix != p = 1024" ;;
    20) echo "TUL-5 FALSIFIED: Σ Wh_unlearn != 0" ;;
    *)  echo "unexpected exit ($1) — the stone crashed or failed to build" ;;
  esac
}
interpret_ttt_fed_exit() {
  case "$1" in
    42) echo "pass — TFD-1 … TFD-5, DV all held" ;;
    10) echo "shard 0 honest replay did not reproduce its final" ;;
    11) echo "TFD-1 FALSIFIED: shard 0 verdict was not PASS" ;;
    12) echo "TFD-1 FALSIFIED: shard 1 verdict was not PASS" ;;
    13) echo "shard 2 wrong-weights submission did NOT differ from its replay" ;;
    14) echo "TFD-2 FALSIFIED: shard 2 verdict was not FAIL (wrong weights)" ;;
    15) echo "shard 3 steps-lie submission did NOT differ from its replay" ;;
    16) echo "TFD-2 FALSIFIED: shard 3 verdict was not FAIL (steps lie)" ;;
    17) echo "verified-subset count was not 2" ;;
    18) echo "verified count was not a power of two" ;;
    19) echo "TFD-4 FALSIFIED: the merge shift was not 1" ;;
    20) echo "TFD-4 FALSIFIED: the naive merge did not differ from the verified merge" ;;
    21) echo "TFD-3 FALSIFIED: a Byzantine submission fell outside the honest range [−6,10]" ;;
    22) echo "TFD-3 FALSIFIED: the invariant filter did not accept all four (pass-sum != 4)" ;;
    23) echo "TFD-3 FALSIFIED: the replay verdict-sum was not 2" ;;
    24) echo "TFD-5 FALSIFIED: replay steps != Σ declared = 34170" ;;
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

# ── ACT 4 — THE MATMUL ACT (tensor_backprop, one run) ────────────────────────
# Runs the matmul stone once and parses backprop.results (12 LE Int words) by
# offset, rendering the forward A·B, the transposed-view backward (the same
# kernel, strides swapped: dA = dC·Bᵀ, dB = Aᵀ·dC), and the one descent step that
# decreases loss — the matmul substrate learns.
BP_WORDS=()
BP1_KEY="cklang_ai_bp_1"
act_matmul() {
  header "ACT IV · MATMUL — backward IS forward over transposed views  (tensor_backprop)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$BP1_KEY" "$BACKPROP_DIR" "$log")"
  local results="$WORK_ROOT/$BP1_KEY/backprop.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_backprop_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_backprop exit $code — $(interpret_backprop_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "backprop.results not found at $results"
    mark_fail "tensor_backprop emitted no backprop.results" 1
    rm -f "$log"; return
  fi

  mapfile -t BP_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local c0="${BP_WORDS[0]}" c1="${BP_WORDS[1]}" c2="${BP_WORDS[2]}" c3="${BP_WORDS[3]}"
  local da0="${BP_WORDS[4]}" da5="${BP_WORDS[5]}" db0="${BP_WORDS[6]}" db5="${BP_WORDS[7]}"
  local l0="${BP_WORDS[8]}" l1="${BP_WORDS[9]}" lr="${BP_WORDS[10]}" drop="${BP_WORDS[11]}"

  printf '  %sMM-1 · forward  C = A·B  (2×3 · 3×2)%s\n' "$BOLD" "$RESET"
  kv "C row 0" "$c0  $c1"
  kv "C row 1" "$c2  $c3"
  if [ "$c0" = 58 ] && [ "$c1" = 64 ] && [ "$c2" = 139 ] && [ "$c3" = 154 ]; then
    ok "MM-1 PROVEN — forward matches the hand table (exit 42, checks 10..13 held)"
  else
    bad "forward C diverged from the hand table — the stone would have exited 10..13"
  fi

  echo
  printf '  %sMM-2 · backward IS the SAME kernel, strides swapped (zero-cost transpose)%s\n' "$BOLD" "$RESET"
  kv "dA = dC·Bᵀ (first/last)" "$da0 … $da5   (hand: 23 … 81)"
  kv "dB = Aᵀ·dC (first/last)" "$db0 … $db5   (hand: 13 … 30)"
  if [ "$da0" = 23 ] && [ "$da5" = 81 ] && [ "$db0" = 13 ] && [ "$db5" = 30 ]; then
    ok "MM-2 PROVEN — dA/dB reproduced by matmul over transposed views (checks 14/15/16 held)"
  else
    bad "dA/dB diverged — the stone would have exited 14/15"
  fi

  echo
  printf '  %sMM-3 · one descent step on A — the matmul substrate learns%s\n' "$BOLD" "$RESET"
  kv "loss  L0 → L1" "$l0 → $l1   (drop $drop, lr = 1/2^$lr, a right shift)"
  if [ "$l1" -lt "$l0" ] 2>/dev/null; then
    ok "MM-3 PROVEN — loss strictly decreased ($l0 > $l1) (checks 17/18/19 held)"
  else
    bad "loss did not decrease — the stone would have exited 19"
  fi
  rm -f "$log"
}

# ── ACT 4b — THE ATTENTION ACT (tensor_attention, one run) ───────────────────
# Runs the attention stone once and parses attention.results (20 LE Int words) by
# offset, rendering integer-native hard attention: scores S = Q·Kᵀ (matmul, K
# transposed by a stride swap), the argmax selection (with the deliberate tie), the
# confidence margins, the gathered output, and the trained V (routed rows converge
# to loss 0; the un-routed row never moves).
ATT_WORDS=()
ATT1_KEY="cklang_ai_att_1"
act_attention() {
  header "ACT IV·b · ATTENTION — hard (argmax) attention, no softmax  (tensor_attention)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$ATT1_KEY" "$ATTENTION_DIR" "$log")"
  local results="$WORK_ROOT/$ATT1_KEY/attention.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_attention_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_attention exit $code — $(interpret_attention_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "attention.results not found at $results"
    mark_fail "tensor_attention emitted no attention.results" 1
    rm -f "$log"; return
  fi

  mapfile -t ATT_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local s00="${ATT_WORDS[0]}" s01="${ATT_WORDS[1]}" s02="${ATT_WORDS[2]}"
  local s10="${ATT_WORDS[3]}" s11="${ATT_WORDS[4]}" s12="${ATT_WORDS[5]}"
  local s20="${ATT_WORDS[6]}" s21="${ATT_WORDS[7]}" s22="${ATT_WORDS[8]}"
  local se0="${ATT_WORDS[9]}" se1="${ATT_WORDS[10]}" se2="${ATT_WORDS[11]}"
  local m0="${ATT_WORDS[12]}" m1="${ATT_WORDS[13]}" m2="${ATT_WORDS[14]}"
  local o00="${ATT_WORDS[15]}" o10="${ATT_WORDS[16]}"
  local lf="${ATT_WORDS[17]}" vr="${ATT_WORDS[18]}" vu="${ATT_WORDS[19]}"

  printf '  %sATT-1 · forward  S = Q·Kᵀ (matmul, K transposed by a stride swap)%s\n' "$BOLD" "$RESET"
  kv "S row 0" "$s00  $s01  $s02"
  kv "S row 1" "$s10  $s11  $s12"
  kv "S row 2 (tie row)" "$s20  $s21  $s22"
  if [ "$s00" = 6 ] && [ "$s11" = 6 ] && [ "$s20" = 6 ] && [ "$s21" = 6 ] && [ "$s22" = 4 ]; then
    ok "ATT-1 PROVEN — scores match the hand table (exit 42, check 10 held)"
  else
    bad "scores diverged from the hand table — the stone would have exited 10"
  fi

  echo
  printf '  %sselection · argmax first-max-wins (row 2 is a deliberate 6-6 TIE → 0)%s\n' "$BOLD" "$RESET"
  kv "sel  [q0 q1 q2]" "$se0  $se1  $se2   (hand: 0 1 0)"
  kv "margins m_i" "$m0  $m1  $m2   (δ=1; confident 3,3 · tie 0 = ambiguity)"
  if [ "$se0" = 0 ] && [ "$se1" = 1 ] && [ "$se2" = 0 ] && [ "$m2" = 0 ]; then
    ok "selection + margins PROVEN — tie → lowest index, tie margin 0 (checks 11/12 held)"
  else
    bad "selection/margin diverged — the stone would have exited 11/12"
  fi

  echo
  printf '  %sATT-2 · output gather + sparse-routing backward (non-selected = exactly 0)%s\n' "$BOLD" "$RESET"
  kv "O[0,0]  O[1,0]" "$o00  $o10   (= V[sel]: 10, 20)"
  if [ "$o00" = 10 ] && [ "$o10" = 20 ]; then
    ok "ATT-2 PROVEN — gather + sparse gradient (selected exact, non-selected bit-unchanged) (checks 13/14/15 held)"
  else
    bad "gather diverged — the stone would have exited 13"
  fi

  echo
  printf '  %sATT-3 · training V (selection frozen) — routed rows converge, un-routed frozen%s\n' "$BOLD" "$RESET"
  kv "post-train loss Lf" "$lf   (converged exactly)"
  kv "routed   V[0][0]" "$vr   (trained 10 → 40)"
  kv "un-routed V[2][0]" "$vu   (never selected → 30, unmoved)"
  if [ "$lf" = 0 ] && [ "$vr" = 40 ] && [ "$vu" = 30 ]; then
    ok "ATT-3 PROVEN — loss → 0, routed row at target, un-routed row provably untouched (checks 16..19 held)"
  else
    bad "training did not converge / un-routed row moved — the stone would have exited 16..19"
  fi
  rm -f "$log"
}

# ── ACT 4c — THE COMPOSITION ACT (tensor_compose, one run) ───────────────────
# Runs the compose stone once and parses compose.results (12 LE Int words) by
# offset, rendering certified block injection: the certified block words, the
# injected (post-stage-2) words with the BIT-EQUALITY highlighted (certificate
# survival), the in-situ re-check, the stage-2 loss trajectory (block frozen), and
# the sentinel/guard verdict (provable freezing).
CMP_WORDS=()
CMP1_KEY="cklang_ai_cmp_1"
act_composition() {
  header "ACT IV·c · COMPOSITION — certified block injection, frozen  (tensor_compose)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$CMP1_KEY" "$COMPOSE_DIR" "$log")"
  local results="$WORK_ROOT/$CMP1_KEY/compose.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_compose_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_compose exit $code — $(interpret_compose_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "compose.results not found at $results"
    mark_fail "tensor_compose emitted no compose.results" 1
    rm -f "$log"; return
  fi

  mapfile -t CMP_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local cw0="${CMP_WORDS[0]}" cw1="${CMP_WORDS[1]}" pw0="${CMP_WORDS[2]}" pw1="${CMP_WORDS[3]}"
  local wni="${CMP_WORDS[4]}" wnf="${CMP_WORDS[5]}" s1l="${CMP_WORDS[6]}"
  local l0="${CMP_WORDS[7]}" l1="${CMP_WORDS[8]}" lf="${CMP_WORDS[9]}"
  local guard="${CMP_WORDS[10]}" insitu="${CMP_WORDS[11]}"

  printf '  %sstage 1 · train + certify the 2-lane block (Wb → [16,16], loss 1024→0)%s\n' "$BOLD" "$RESET"
  kv "certified Wb (witness)" "[$cw0, $cw1]   (fb(x) = $insitu, stage-1 final loss $s1l)"

  echo
  printf '  %sCMP-1 · certificate survival (injected FROZEN, then compared to the witness)%s\n' "$BOLD" "$RESET"
  kv "post-stage-2 Wb" "[$pw0, $pw1]"
  if [ "$pw0" = "$cw0" ] && [ "$pw1" = "$cw1" ] && [ "$insitu" = 32 ]; then
    ok "CMP-1 PROVEN — injected Wb BIT-EQUALS the witness [$cw0,$cw1]; fb(x) re-runs in situ → $insitu (checks 12/13 held)"
    note "det kernels ⇒ bit-identical weights ⇒ identical function ⇒ the block's prior ledger holds, un-re-run"
  else
    bad "injected Wb diverged from the witness / in-situ mismatch — the stone would have exited 12/13"
  fi

  echo
  printf '  %sCMP-2 · provable freezing (the block was never addressed by the Wn update)%s\n' "$BOLD" "$RESET"
  kv "guard sentinel" "$guard   (adjacent to Wn — layout-safety witness)"
  if [ "$guard" = 777 ] && [ "$pw0" = "$cw0" ] && [ "$pw1" = "$cw1" ]; then
    ok "CMP-2 PROVEN — block bit-unchanged AND the adjacent guard sentinel survived 777 (check 14 held)"
  else
    bad "freezing not proven — the block moved or the guard was clobbered (exit 12/14)"
  fi

  echo
  printf '  %sCMP-3 · the composition learns (block frozen; Wn learns c = 4)%s\n' "$BOLD" "$RESET"
  kv "stage-2 loss  L0 → L1 → Lf" "$l0 → $l1 → $lf   (÷4 each step, to exactly 0)"
  kv "Wn  init → final" "$wni → $wnf   (learned the composed scale c = 4)"
  if [ "$l0" = 16384 ] && [ "$l1" -lt "$l0" ] 2>/dev/null && [ "$lf" = 0 ] && [ "$wnf" = 4 ]; then
    ok "CMP-3 PROVEN — loss strictly decreased to 0 with the block frozen; Wn landed on 4 (checks 15..18 held)"
  else
    bad "the composition did not learn / converge — the stone would have exited 15..18"
  fi
  rm -f "$log"
}

# ── ACT 4d — THE BISECTION ACT (tensor_bisect, one run) ──────────────────────
# Runs the bisect stone once and parses bisect.results (12 LE Int words) by
# offset, rendering the bisectable training run: the two trajectories' divergence
# point (bit-equal through c, first differ at c+1, persists to the end), the
# bisection narrowing (culprit found in ceil(log2 N) from-zero replays), and the
# closed-form replay cost. The lo/hi walk is not emitted word-for-word; the act
# renders the culprit + replay count + the divergence/final witnesses.
BIS_WORDS=()
BIS1_KEY="cklang_ai_bis_1"
act_bisection() {
  header "ACT IV·d · BISECTION — trace a bad behavior to the exact sample  (tensor_bisect)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$BIS1_KEY" "$BISECT_DIR" "$log")"
  local results="$WORK_ROOT/$BIS1_KEY/bisect.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_bisect_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_bisect exit $code — $(interpret_bisect_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "bisect.results not found at $results"
    mark_fail "tensor_bisect emitted no bisect.results" 1
    rm -f "$log"; return
  fi

  mapfile -t BIS_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local div="${BIS_WORDS[0]}" culprit="${BIS_WORDS[1]}" replays="${BIS_WORDS[2]}" steps="${BIS_WORDS[3]}"
  local cf="${BIS_WORDS[4]}" xf="${BIS_WORDS[5]}"
  local c_c="${BIS_WORDS[6]}" x_c="${BIS_WORDS[7]}" c_c1="${BIS_WORDS[8]}" x_c1="${BIS_WORDS[9]}"
  local n="${BIS_WORDS[10]}" log2n="${BIS_WORDS[11]}"

  printf '  %sBIS-1 · divergence is a bit-event (two trajectories, same init, N = %s)%s\n' "$BOLD" "$n" "$RESET"
  kv "W at c (index $culprit)" "clean $c_c  ·  corrupted $x_c   (bit-equal — the last agreement)"
  kv "W at c+1 (divergence)" "clean $c_c1  ·  corrupted $x_c1   (FIRST differ — the bit-event)"
  kv "final W (persists)" "clean $cf  ·  corrupted $xf   (the bad behavior — models differ)"
  if [ "$c_c" = "$x_c" ] && [ "$c_c1" != "$x_c1" ] && [ "$div" = $((culprit + 1)) ] && [ "$cf" != "$xf" ]; then
    ok "BIS-1 PROVEN — bit-equal through c, first differ at c+1 = $div, divergence persists (checks 11..15 held)"
  else
    bad "divergence not a clean bit-event at c+1 — the stone would have exited 11..15"
  fi

  echo
  printf '  %sBIS-2 · bisection finds the culprit (replay-to-midpoint + bit-compare)%s\n' "$BOLD" "$RESET"
  kv "bisection narrowing" "[0,$n] → lands on sample $culprit"
  kv "replay count" "$replays   (= ceil(log2 $n) = $log2n — closed-form, the CCR discipline)"
  kv "total replayed steps" "$steps   (= Σ midpoints, closed-form)"
  if [ "$culprit" = 5 ] && [ "$replays" = "$log2n" ] && [ "$steps" = 15 ]; then
    ok "BIS-2 PROVEN — culprit = sample $culprit found in $replays = ⌈log2 $n⌉ replays ($steps steps) (checks 16..19 held)"
    note "divergence is a bit-event · replay is exact by DV · float training cannot bisect at all"
  else
    bad "bisection did not land on the culprit in the derived replay count — the stone would have exited 16..19"
  fi
  rm -f "$log"
}

# ── ACT 4e — THE UNLEARNING ACT (tensor_unlearn, one run) ────────────────────
# Runs the unlearn stone once and parses unlearn.results (17 LE Int words) by
# offset, rendering exact unlearning by replay: the original vs unlearned vs
# from-scratch-without-u words (the bit-equality of unlearned == from-scratch
# highlighted), the influence delta (what the removed sample did), the closed-form
# cost line (unlearned in M steps vs the full N-step retrain), and the BIS-3
# checkpoint-spaced bisection (onset in ceil(log2 N) replays, 1 replay step vs 15).
UNL_WORDS=()
UNL1_KEY="cklang_ai_unl_1"
act_unlearning() {
  header "ACT IV·e · UNLEARNING — remove a sample, PROVE its influence is gone  (tensor_unlearn)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$UNL1_KEY" "$UNLEARN_DIR" "$log")"
  local results="$WORK_ROOT/$UNL1_KEY/unlearn.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_unlearn_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_unlearn exit $code — $(interpret_unlearn_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "unlearn.results not found at $results"
    mark_fail "tensor_unlearn emitted no unlearn.results" 1
    rm -f "$log"; return
  fi

  mapfile -t UNL_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local orig="${UNL_WORDS[0]}" ul="${UNL_WORDS[1]}" fs="${UNL_WORDS[2]}" delta="${UNL_WORDS[3]}"
  local u="${UNL_WORDS[4]}" k="${UNL_WORDS[5]}" p="${UNL_WORDS[6]}"
  local ul_steps="${UNL_WORDS[7]}" fs_steps="${UNL_WORDS[8]}" n="${UNL_WORDS[9]}"
  local cp0="${UNL_WORDS[10]}" cp1="${UNL_WORDS[11]}" cp2="${UNL_WORDS[12]}" cp3="${UNL_WORDS[13]}"
  local onset="${UNL_WORDS[14]}" rsteps="${UNL_WORDS[15]}" replays="${UNL_WORDS[16]}"

  printf '  %sthe checkpoint idiom (K = %s) — sparse snapshots of the original run%s\n' "$BOLD" "$k" "$RESET"
  kv "cp [W_0 W_2 W_4 W_6]" "$cp0  $cp1  $cp2  $cp3   (resume from cp[⌊u/K⌋] = cp[2] = $cp2, step $p < u=$u)"

  echo
  printf '  %sUNL-1 · exact unlearning (resume-from-checkpoint replay ≡ retrain-without-u)%s\n' "$BOLD" "$RESET"
  kv "original  (WITH sample $u)" "W = $orig"
  kv "unlearned (resume + replay)" "W = $ul"
  kv "from-scratch (u skipped)" "W = $fs"
  if [ "$ul" = "$fs" ] && [ "$ul" = 32 ]; then
    ok "UNL-1 PROVEN — unlearned BIT-EQUALS from-scratch-without-u ($ul == $fs), to the bit (checks 12..14 held)"
    note "cp[2] lies before u ⇒ prefix identical by DV ⇒ resume+replay ≡ never-trained-on-it, exact"
  else
    bad "unlearned $ul != from-scratch $fs — the stone would have exited 13/14"
  fi

  echo
  printf '  %sUNL-2 · the influence delta (what the removed sample did — a deterministic artifact)%s\n' "$BOLD" "$RESET"
  kv "influence = original − unlearned" "$orig − $ul = $delta"
  if [ "$delta" != 0 ] && [ "$orig" != "$ul" ]; then
    ok "UNL-2 PROVEN — influence delta = $delta, nonzero (the unlearning was non-vacuous) (checks 15/16 held)"
  else
    bad "the influence delta was 0 (vacuous unlearn) — the stone would have exited 15/16"
  fi

  echo
  printf '  %sUNL-3 · cost in closed form (the checkpoint idiom pays off)%s\n' "$BOLD" "$RESET"
  kv "unlearned in" "$ul_steps steps  (= N−p−1 = $n−$p−1)  vs  $fs_steps to retrain from scratch (= N−1)"
  if [ "$ul_steps" = 3 ] && [ "$fs_steps" = 7 ]; then
    ok "UNL-3 PROVEN — unlearn $ul_steps steps vs from-scratch $fs_steps (checkpoint saved the $p-step prefix) (checks 17..19 held)"
  else
    bad "the closed-form cost did not hold — the stone would have exited 17..19"
  fi

  echo
  printf '  %sBIS-3 · checkpoint-spaced bisection (promoted from DEFERRED — rides the checkpoint idiom)%s\n' "$BOLD" "$RESET"
  kv "influence onset" "index $onset  (= u+1)  found in $replays = ⌈log2 $n⌉ replays"
  kv "total replay steps" "$rsteps   (checkpoint-spaced — vs tensor_bisect's from-STEP-0 total of 15)"
  if [ "$onset" = $((u + 1)) ] && [ "$replays" = 3 ] && [ "$rsteps" = 1 ]; then
    ok "BIS-3 PROVEN — onset = u+1 = $onset in $replays replays, $rsteps replay step (was 15 from zero) (checks 21..23 held)"
    note "unlearning IS retraining · exact by DV · the influence is a bit-diff · float-land cannot prove any of it"
  else
    bad "checkpoint-spaced bisection did not hold — the stone would have exited 21..23"
  fi
  rm -f "$log"
}

# ── ACT 4f — THE ISOLATION ACT (tensor_isolate, one run) ─────────────────────
# Runs the isolate stone once and parses isolate.results (18 LE Int words) by
# offset, rendering provable non-interference: the two partitions' targets and
# finals, the single-class sentinels that survived (partition B untouched by
# class-A training and vice versa), the interleaved guard survival, the per-class
# step counts, and the verdict that class B provably never touched partition A
# (and vice versa) across the full training run.
ISO_WORDS=()
ISO1_KEY="cklang_ai_iso_1"
act_isolation() {
  header "ACT IV·f · ISOLATION — a data class provably NEVER touches a partition  (tensor_isolate)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$ISO1_KEY" "$ISOLATE_DIR" "$log")"
  local results="$WORK_ROOT/$ISO1_KEY/isolate.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_isolate_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_isolate exit $code — $(interpret_isolate_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "isolate.results not found at $results"
    mark_fail "tensor_isolate emitted no isolate.results" 1
    rm -f "$log"; return
  fi

  mapfile -t ISO_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local wa="${ISO_WORDS[0]}" wb="${ISO_WORDS[1]}" ta="${ISO_WORDS[2]}" tb="${ISO_WORDS[3]}"
  local waa="${ISO_WORDS[4]}" wbb="${ISO_WORDS[5]}" sentB="${ISO_WORDS[6]}" sentA="${ISO_WORDS[7]}"
  local g0="${ISO_WORDS[8]}" gm="${ISO_WORDS[9]}" g1="${ISO_WORDS[10]}"
  local cA="${ISO_WORDS[11]}" cB="${ISO_WORDS[12]}" n="${ISO_WORDS[13]}"
  local lA="${ISO_WORDS[14]}" lB="${ISO_WORDS[15]}" waB="${ISO_WORDS[16]}" wbA="${ISO_WORDS[17]}"

  printf '  %stwo partitions in ONE model — hard-routed schedule (N = %s, [A,A,B,A,B,B,A,B])%s\n' "$BOLD" "$n" "$RESET"
  kv "partition A (class A)" "target $ta → final $wa   (curve 0,2,3,4)"
  kv "partition B (class B)" "target $tb → final $wb   (curve 0,4,6,7,8)"

  echo
  printf '  %sISO-1 · run-long non-interference (the sentinel law over a FULL run)%s\n' "$BOLD" "$RESET"
  kv "A-only phase → B sentinel" "$sentB   (555 seed — partition B bit-UNCHANGED by class-A training)"
  kv "B-only phase → A sentinel" "$sentA   (444 seed — partition A bit-UNCHANGED by class-B training)"
  kv "interleaved guards" "$g0  $gm  $g1   (707/717/727 flanking the partitions — layout-safe)"
  kv "A frozen during a B step" "$waB   (WA held at 4 through a class-B sample)"
  kv "B frozen during an A step" "$wbA   (WB held at 7 through a class-A sample)"
  if [ "$sentB" = 555 ] && [ "$sentA" = 444 ] && [ "$g0" = 707 ] && [ "$gm" = 717 ] && [ "$g1" = 727 ] \
     && [ "$wa" = "$waa" ] && [ "$wb" = "$wbb" ]; then
    ok "ISO-1 PROVEN — each partition's final BIT-EQUALS its own single-class trajectory; the excluded partition is bit-unchanged (checks 10..20 held)"
    note "isolation held: class B provably NEVER touched partition A (and vice versa) — across the whole run, a bit-fact"
  else
    bad "non-interference broke — a sentinel/guard moved or interleaving coupled the partitions (exit 10..20)"
  fi

  echo
  printf '  %sISO-2 · isolation did not lobotomize (both capabilities still learn)%s\n' "$BOLD" "$RESET"
  kv "class losses  A · B" "$lA · $lB   (converged exactly)"
  kv "per-class step counts" "A = $cA · B = $cB   (closed form, countA + countB = $n)"
  if [ "$lA" = 0 ] && [ "$lB" = 0 ] && [ "$cA" = 4 ] && [ "$cB" = 4 ]; then
    ok "ISO-2 PROVEN — both partitions converged to loss 0; per-class counts 4/4 (checks 21..24 held)"
  else
    bad "a partition did not converge / a count was off — the stone would have exited 21..24"
  fi
  rm -f "$log"
}

# ── ACT 4g — THE VERIFIABLE-FEDERATION ACT (tensor_fedv2, one run) ───────────
# Runs the fedv2 stone once and parses fedv2.results (34 LE Int words) by offset,
# rendering verifiable federation: the four shards' declared steps / submitted /
# replayed / verdict (2 honest PASS, 2 Byzantine FAIL for two different reasons), the
# verified merge vs the naive merge (the divergence highlighted — the statistics
# witness), the post-merge convergence, and the 'survived 2 Byzantine shards by
# proof, not statistics' verdict.
FV2_WORDS=()
FV21_KEY="cklang_ai_fv2_1"
act_fedv2() {
  header "ACT IV·g · VERIFIABLE FEDERATION — a bad shard caught by proof, not statistics  (tensor_fedv2)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$FV21_KEY" "$FEDV2_DIR" "$log")"
  local results="$WORK_ROOT/$FV21_KEY/fedv2.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_fedv2_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_fedv2 exit $code — $(interpret_fedv2_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "fedv2.results not found at $results"
    mark_fail "tensor_fedv2 emitted no fedv2.results" 1
    rm -f "$log"; return
  fi

  mapfile -t FV2_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local s0s="${FV2_WORDS[1]}" s0r="${FV2_WORDS[2]}" s0v="${FV2_WORDS[3]}"
  local s1s="${FV2_WORDS[5]}" s1r="${FV2_WORDS[6]}" s1v="${FV2_WORDS[7]}"
  local s2st="${FV2_WORDS[8]}" s2s="${FV2_WORDS[9]}" s2r="${FV2_WORDS[10]}" s2v="${FV2_WORDS[11]}"
  local s3st="${FV2_WORDS[12]}" s3s="${FV2_WORDS[13]}" s3r="${FV2_WORDS[14]}" s3v="${FV2_WORDS[15]}"
  local vcount="${FV2_WORDS[16]}" vmerge="${FV2_WORDS[17]}" nmerge="${FV2_WORDS[18]}"
  local postw="${FV2_WORDS[19]}" ploss="${FV2_WORDS[20]}" rsteps="${FV2_WORDS[21]}"
  local k="${FV2_WORDS[22]}"
  # FED-6 · the statistical-defense comparison arms (words 24..33).
  local srt0="${FV2_WORDS[24]}" srt1="${FV2_WORDS[25]}" srt2="${FV2_WORDS[26]}" srt3="${FV2_WORDS[27]}"
  local trimmed="${FV2_WORDS[28]}" median="${FV2_WORDS[29]}"
  local trimacc="${FV2_WORDS[30]}" trimrej="${FV2_WORDS[31]}"
  local step18="${FV2_WORDS[32]}" step20="${FV2_WORDS[33]}"

  printf '  %sFED-4 · the replay-check law (K = %s shards; submitted ≡ replay of declared work?)%s\n' "$BOLD" "$k" "$RESET"
  printf '  %sshard  submitted  replayed  verdict%s\n' "$DIM" "$RESET"
  printf '  %s 0        %-3s       %-3s     %s%s\n' "$DIM" "$s0s" "$s0r" "$([ "$s0v" = 1 ] && echo 'PASS (honest)' || echo 'FAIL')" "$RESET"
  printf '  %s 1        %-3s       %-3s     %s%s\n' "$DIM" "$s1s" "$s1r" "$([ "$s1v" = 1 ] && echo 'PASS (honest)' || echo 'FAIL')" "$RESET"
  printf '  %s 2        %-3s       %-3s     %s%s\n' "$DIM" "$s2s" "$s2r" "$([ "$s2v" = 0 ] && echo 'FAIL (wrong weights, '"$s2st"'-step)' || echo 'PASS')" "$RESET"
  printf '  %s 3        %-3s       %-3s     %s%s\n' "$DIM" "$s3s" "$s3r" "$([ "$s3v" = 0 ] && echo 'FAIL (steps lie, declared '"$s3st"')' || echo 'PASS')" "$RESET"
  if [ "$s0v" = 1 ] && [ "$s1v" = 1 ] && [ "$s0s" = "$s0r" ] && [ "$s1s" = "$s1r" ]; then
    ok "FED-4 PROVEN — both honest shards' submissions bit-equal their replays (exit 42, checks 10..15 held)"
  else
    bad "an honest shard did not verify — the stone would have exited 10..15"
  fi

  echo
  printf '  %sFED-5 · Byzantine detection by PROOF (both corrupt values inside the honest range [%s,%s])%s\n' "$BOLD" "$s0s" "$s1s" "$RESET"
  if [ "$s2v" = 0 ] && [ "$s3v" = 0 ]; then
    ok "both Byzantine shards FAILED their replay checks — s2 (28 != 24, wrong weights), s3 (8 != 4, steps lie)"
    note "sorted submissions [4,8,28,36]: the EXTREMES 4/36 are HONEST, the INTERIOR 8/28 BYZANTINE — outlier-trimming would keep exactly the wrong shards"
  else
    bad "a Byzantine shard was not detected — the stone would have exited 19/22"
  fi
  kv "verified count" "$vcount   (a power of two — the merge stays a division-free shift)"
  kv "VERIFIED merge  (Σ verd·sub)>>1" "$vmerge   (over the two honest shards — the tensor_fed law)"
  kv "NAIVE   merge  (Σ sub)>>2" "$nmerge   (over ALL four — what statistics would have risked)"
  if [ "$nmerge" != "$vmerge" ] && [ "$vmerge" = 20 ] && [ "$nmerge" = 19 ]; then
    ok "FED-5 PROVEN — verified merge $vmerge != naive merge $nmerge (the divergence; checks 23..27 held)"
  else
    bad "the merges did not diverge as derived — the stone would have exited 23..27"
  fi

  echo
  printf '  %ssurvival · post-merge union training from the verified merge%s\n' "$BOLD" "$RESET"
  kv "continue from verified" "$vmerge → … → W = $postw   (union steps, loss $ploss)"
  kv "replay cost (Σ declared)" "$rsteps steps   (closed-form — the CCR discipline)"
  if [ "$postw" = 32 ] && [ "$ploss" = 0 ]; then
    ok "the federation SURVIVED 2 Byzantine shards by proof, not statistics — post-merge W = 32, loss 0 (checks 28..30 held)"
  else
    bad "post-merge did not converge — the stone would have exited 28/29"
  fi

  echo
  printf '  %sFED-6 · statistics vs proof — the four-way comparison (submissions sorted [%s,%s,%s,%s])%s\n' \
    "$BOLD" "$srt0" "$srt1" "$srt2" "$srt3" "$RESET"
  printf '  %s%-17s %-20s %s%s\n' "$DIM" "merge rule" "accepted set" "final" "$RESET"
  printf '  %-17s %-20s final %s\n'       "naive mean"      "{0,1,2,3}"        "$nmerge"
  printf '  %-17s %s%-20s%s final %s   %s<- kept EXACTLY the Byzantine pair%s\n' \
    "trimmed mean"   "$YELLOW" "{2,3}(!)" "$RESET" "$trimmed" "$DIM" "$RESET"
  printf '  %-17s %s%-20s%s final %s\n' \
    "median"         "$YELLOW" "{2,3}(!)" "$RESET" "$median"
  printf '  %-17s %s%-20s%s final %s -> converges to 32, loss 0\n' \
    "replay-verified" "$GREEN" "{0,1}" "$RESET" "$vmerge"
  if [ "$trimmed" = 18 ] && [ "$median" = 18 ] && [ "$trimacc" = 0 ] && [ "$trimrej" = 2 ] \
     && [ "$trimmed" != "$vmerge" ] && [ "$step18" != "$step20" ]; then
    ok "FED-6 PROVEN — trim/median accepted the Byzantine interior (verdict-sum 0), dropped the honest extremes (verdict-sum 2); first-step divergence $step18 != $step20 (checks 32..37 held)"
    note "sorted [4,8,28,36]: statistics keeps the interior {8,28} = the Byzantine pair; proof keeps {4,36} = the honest pair — trim acceptance is INVERTED vs verification"
    note "replay kills computation-class attacks; data-class attacks need provenance — plan_training.md, the replay protocol"
  else
    bad "the comparison arms did not match the hand table — the stone would have exited 32..37"
  fi
  rm -f "$log"
}

# ── ACT 4e — THE XOR ACT (tensor_xor, one run) ───────────────────────────────
# Runs the XOR stone once and parses xor.results (29 LE Int words) by offset,
# rendering the first hidden layer / first nonlinearity: the trained MLP weights, the
# loss curve 14→1→0, the bit-constant ReLU mask, the final predictions (0,1,1,0), and
# the LINEAR control's 12→10→2 stagnation at the floor L*=2 (a line cannot learn XOR).
XOR_WORDS=()
XOR1_KEY="cklang_ai_xor_1"
act_xor() {
  header "ACT IV·e · XOR — the first hidden layer, the first nonlinearity  (tensor_xor)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$XOR1_KEY" "$XOR_DIR" "$log")"
  local results="$WORK_ROOT/$XOR1_KEY/xor.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_xor_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_xor exit $code — $(interpret_xor_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "xor.results not found at $results"
    mark_fail "tensor_xor emitted no xor.results" 1
    rm -f "$log"; return
  fi

  mapfile -t XOR_WORDS < <(od -An -td8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local w0="${XOR_WORDS[0]}" w1="${XOR_WORDS[1]}" w2="${XOR_WORDS[2]}"
  local w3="${XOR_WORDS[3]}" w4="${XOR_WORDS[4]}" w5="${XOR_WORDS[5]}"
  local o0="${XOR_WORDS[6]}" o1="${XOR_WORDS[7]}"
  local l0="${XOR_WORDS[8]}" l1="${XOR_WORDS[9]}" l2="${XOR_WORDS[10]}"
  local p0="${XOR_WORDS[11]}" p1="${XOR_WORDS[12]}" p2="${XOR_WORDS[13]}" p3="${XOR_WORDS[14]}"
  local k0="${XOR_WORDS[15]}" k1="${XOR_WORDS[16]}" k2="${XOR_WORDS[17]}" k3="${XOR_WORDS[18]}"
  local k4="${XOR_WORDS[19]}" k5="${XOR_WORDS[20]}" k6="${XOR_WORDS[21]}" k7="${XOR_WORDS[22]}"
  local ll0="${XOR_WORDS[23]}" ll1="${XOR_WORDS[24]}" ll2="${XOR_WORDS[25]}"
  local lw0="${XOR_WORDS[26]}" lw1="${XOR_WORDS[27]}" lw2="${XOR_WORDS[28]}"

  printf '  %sXOR-3 · the MLP converges — loss 14 → 1 → 0 (gradient THROUGH the ReLU)%s\n' "$BOLD" "$RESET"
  kv "MLP loss curve" "$l0 → $l1 → $l2   (strictly decreasing, hits 0 at step 2)"
  kv "final predictions" "($p0,$p1,$p2,$p3)   (targets: 0,1,1,0)"
  if [ "$l0" = 14 ] && [ "$l1" = 1 ] && [ "$l2" = 0 ] && [ "$p0" = 0 ] && [ "$p1" = 1 ] && [ "$p2" = 1 ] && [ "$p3" = 0 ]; then
    ok "XOR-1 + XOR-3 PROVEN — the MLP learned XOR: predictions == (0,1,1,0), loss → 0 (checks 10, 17..19 held)"
  else
    bad "the MLP did not converge / predictions off — the stone would have exited 10/17..19"
  fi

  echo
  printf '  %strained weights + the bit-constant ReLU mask (1 = active, 0 = blocked)%s\n' "$BOLD" "$RESET"
  kv "W1_final (rows x1,x2,bias)" "[[$w0,$w1],[$w2,$w3],[$w4,$w5]]   (bias-h2 cell moved 1 → 0)"
  kv "w2_final" "($o0,$o1)"
  kv "ReLU mask (4×2)" "[$k0,$k1] [$k2,$k3] [$k4,$k5] [$k6,$k7]   (constant across every forward)"
  if [ "$w5" = 0 ] && [ "$o0" = 1 ] && [ "$o1" = 1 ]; then
    ok "XOR-1 + XOR-3 PROVEN — weights on the hand table, W1 moved through the nonlinearity (checks 11/12/20/21 held)"
  else
    bad "weights diverged from the hand table — the stone would have exited 11/12/20/21"
  fi

  echo
  printf '  %sXOR-2 · the LINEAR negative control — a line CANNOT learn XOR%s\n' "$BOLD" "$RESET"
  kv "linear loss curve" "$ll0 → $ll1 → $ll2   (stagnates: dw >> 3 floors to 0)"
  kv "linear final w" "($lw0,$lw1,$lw2)   (bit-frozen fixed point)"
  if [ "$ll0" = 12 ] && [ "$ll1" = 10 ] && [ "$ll2" = 2 ] && [ "$lw0" = 0 ] && [ "$lw1" = 0 ] && [ "$lw2" = 1 ]; then
    ok "XOR-2 PROVEN — the line stagnates at the floor L* = 2 > 0 (checks 13..16 held) — the hidden layer is NECESSARY"
  else
    bad "the linear control did not stagnate at L* = 2 — the stone would have exited 13..16"
  fi
  rm -f "$log"
}

# ── ACT 4f — THE TTT ACT (tensor_ttt, one run) ───────────────────────────────
# Runs the tic-tac-toe stone once and parses ttt.results (28 LE Int words) by offset,
# rendering perfect-play learning over the frozen conjunction layer: the tactical
# dataset (2010 = win + block), the NON-monotone loss curve 4792 → … → 0 in 17 epochs,
# the perfect policy 2010/2010, and the deterministic weight fingerprint.
TTT_WORDS=()
TTT1_KEY="cklang_ai_ttt_1"
act_ttt() {
  header "ACT IV·f · TTT — perfect play over a frozen conjunction layer  (tensor_ttt)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$TTT1_KEY" "$TTT_DIR" "$log")"
  local results="$WORK_ROOT/$TTT1_KEY/ttt.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_ttt_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_ttt exit $code — $(interpret_ttt_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "ttt.results not found at $results"
    mark_fail "tensor_ttt emitted no ttt.results" 1
    rm -f "$log"; return
  fi

  # Words 0..26 are signed; word 27 (the FNV weight hash) is unsigned 64-bit.
  mapfile -t TTT_WORDS < <(od -An -td8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local whash; whash="$(od -An -tu8 -v -j 216 -N 8 "$results" | tr -d ' ')"
  local n="${TTT_WORDS[0]}" ep="${TTT_WORDS[1]}" steps="${TTT_WORDS[2]}" pol="${TTT_WORDS[3]}"
  local l0="${TTT_WORDS[4]}" l1="${TTT_WORDS[5]}" lf="${TTT_WORDS[6]}" nc="${TTT_WORDS[7]}"
  local wsum="${TTT_WORDS[26]}"

  printf '  %sTTT-1/2 · perfect-play labels + the tactical dataset%s\n' "$BOLD" "$RESET"
  kv "dataset" "$n tactical X-to-move states (immediate win OR must-block), ascending code order"
  printf '\n  %sTTT-4 · the head LEARNS — margin loss 4792 → 0 over a FROZEN conjunction layer%s\n' "$BOLD" "$RESET"
  kv "loss curve" "$(printf '%s ' "${TTT_WORDS[@]:8:18}")  ($nc words, NON-monotone — margin-perceptron)"
  kv "convergence" "loss $l0 → $l1 → … → $lf  in $ep epochs ($steps online steps)"
  if [ "$n" = 2010 ] && [ "$ep" = 17 ] && [ "$lf" = 0 ] && [ "$l0" = 4792 ]; then
    ok "TTT-3 + TTT-4 PROVEN — loss 4792 → 0 by the closed epoch 17 (checks 14..17 held)"
  else
    bad "the head did not converge on the declared curve — the stone would have exited 14..17"
  fi

  echo
  printf '  %sTTT-5/6/7 · perfect policy, the balanced-update invariant, determinism%s\n' "$BOLD" "$RESET"
  kv "policy" "$pol / $n legal-argmax == perfect move"
  kv "Σ Wh (final)" "$wsum   (the balanced-update invariant — 0 at every epoch)"
  kv "weight FNV-1a" "$whash   (deterministic; the whole file is cmp-able)"
  if [ "$pol" = 2010 ] && [ "$wsum" = 0 ] && [ "$whash" = 12898097497737624469 ]; then
    ok "TTT-5 + TTT-6 + TTT-7 PROVEN — policy 2010/2010, Σ Wh = 0, weight hash on the anchor (checks 18..20 held)"
  else
    bad "policy / invariant / determinism off — the stone would have exited 18..20"
  fi
  rm -f "$log"
}

# ── ACT 4g — THE TTT-UNLEARN ACT (tensor_ttt_unlearn, one run) ────────────────
# Runs the exact-unlearning-of-ONE-GAME stone once and parses ttt_unlearn.results
# (25 LE u64 words) by offset, rendering: the removed game's 3 tactical states, the
# checkpoint/resume law (K=1024, resume W_1024 at p=1024 < i0=1867), the
# bit-equality of unlearn-by-replay vs fresh-without (both hash 10470115634278858613),
# the nonzero influence delta (66 words), and the closed-form cost.
TTU_WORDS=()
TTU1_KEY="cklang_ai_ttt_unlearn_1"
act_ttt_unlearn() {
  header "ACT IV·g · TTT-UNLEARN — remove ONE game, PROVE its influence is gone  (tensor_ttt_unlearn)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$TTU1_KEY" "$TTTU_DIR" "$log")"
  local results="$WORK_ROOT/$TTU1_KEY/ttt_unlearn.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_ttt_unlearn_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_ttt_unlearn exit $code — $(interpret_ttt_unlearn_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "ttt_unlearn.results not found at $results"
    mark_fail "tensor_ttt_unlearn emitted no ttt_unlearn.results" 1
    rm -f "$log"; return
  fi

  # 25 unsigned 64-bit words (the FNV hashes exceed i64, so read them all unsigned).
  mapfile -t TTU_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local n="${TTU_WORDS[0]}" r="${TTU_WORDS[1]}" np="${TTU_WORDS[2]}" ep="${TTU_WORDS[3]}"
  local i0="${TTU_WORDS[4]}" kk="${TTU_WORDS[5]}" p="${TTU_WORDS[6]}" cpi="${TTU_WORDS[7]}"
  local oh="${TTU_WORDS[8]}" fh="${TTU_WORDS[9]}" uh="${TTU_WORDS[10]}" eq="${TTU_WORDS[11]}"
  local dnz="${TTU_WORDS[12]}" dw="${TTU_WORDS[13]}" dl1="${TTU_WORDS[14]}" dh="${TTU_WORDS[15]}"
  local uls="${TTU_WORDS[16]}" fss="${TTU_WORDS[17]}" reuse="${TTU_WORDS[18]}" pok="${TTU_WORDS[19]}"
  # `swh`, not `ws`: another function holds a `ws` ARRAY (line 440). Two
  # locals of the same name with different shapes is a reader trap and a
  # linter error; the name here says what it is — Σ Wh.
  local swh="${TTU_WORDS[20]}" fl="${TTU_WORDS[21]}"
  local rc0="${TTU_WORDS[22]}" rc1="${TTU_WORDS[23]}" rc2="${TTU_WORDS[24]}"

  printf '  %sTUL-1/2 · exact unlearning by checkpoint-resumed replay%s\n' "$BOLD" "$RESET"
  kv "removed game" "moves [1,7,3,8,6,0,4,2,5] — visited X-tactical states $rc0 / $rc1 / $rc2 ($r removed)"
  kv "dataset" "n=$n → n'=$np (the removal reshapes the ENTIRE stream; $ep fixed passes, no early stop)"
  kv "checkpoint" "K=$kk, resume cp=W_$p at step p=$p = cp[$cpi], strictly before i0=$i0 (prefix reuse $pok)"
  kv "unlearn hash" "$uh   fresh-without hash $fh   (bit-equal $eq)"
  if [ "$eq" = 1 ] && [ "$uh" = "$fh" ] && [ "$pok" = 1 ]; then
    ok "TUL-1 + TUL-2 PROVEN — unlearn-by-replay BIT-EQUALS fresh-without, prefix reuse non-tautological (checks 11..14 held)"
  else
    bad "unlearn did not bit-equal fresh / prefix reuse tautological — the stone would have exited 11..14"
  fi

  echo
  printf '  %sTUL-3/4/5 · nonzero influence, closed-form cost, invariant survives%s\n' "$BOLD" "$RESET"
  kv "influence delta" "orig hash $oh vs unlearn — $dw / 432 words differ (L1 $dl1, fnv $dh; nonzero $dnz)"
  kv "cost" "unlearn replayed $uls = 17n'−p vs from-scratch $fss = 17n' (reuse $reuse = p; fresh loss $fl)"
  kv "Σ Wh (unlearn)" "$swh   (the balanced-update invariant survives unlearning)"
  if [ "$dnz" = 1 ] && [ "$dw" = 66 ] && [ "$uls" = 33095 ] && [ "$fss" = 34119 ] && [ "$swh" = 0 ]; then
    ok "TUL-3 + TUL-4 + TUL-5 PROVEN — 66-word nonzero influence, cost 33095 vs 34119, Σ Wh = 0 (checks 15..20 held)"
  else
    bad "influence / cost / invariant off — the stone would have exited 15..20"
  fi
  rm -f "$log"
}

# ── ACT 4h — THE TTT-FED ACT (tensor_ttt_fed, one run) ────────────────────────
# Runs the verifiable-federation stone once and parses ttt_fed.results (35 LE u64
# words) by offset, rendering: the 4 shard split, the true/replay-vs-submitted
# hashes and the [1,1,0,0] verdicts, the two Byzantine roots (wrong-weights /
# steps-lie), the power-of-two shift-merge witnesses, and the FED-6 punchline — the
# native invariant filter accepts all four while replay refuses the two Byzantine.
TTF_WORDS=()
TTF1_KEY="cklang_ai_ttt_fed_1"
act_ttt_fed() {
  header "ACT IV·h · TTT-FED — verify computation by REPLAY, not statistics  (tensor_ttt_fed)"
  local log; log="$(mktemp)"
  local code; code="$(run_stone "$TTF1_KEY" "$TTTF_DIR" "$log")"
  local results="$WORK_ROOT/$TTF1_KEY/ttt_fed.results"

  if [ "$code" -ne 42 ]; then
    bad "exit $code — $(interpret_ttt_fed_exit "$code")"
    note "log: $(sed -n '$p' "$log" 2>/dev/null)"
    mark_fail "tensor_ttt_fed exit $code — $(interpret_ttt_fed_exit "$code")" "$code"
    rm -f "$log"; return
  fi
  if [ ! -f "$results" ]; then
    bad "ttt_fed.results not found at $results"
    mark_fail "tensor_ttt_fed emitted no ttt_fed.results" 1
    rm -f "$log"; return
  fi

  # 35 unsigned 64-bit words (the FNV hashes exceed i64, so read them all unsigned).
  mapfile -t TTF_WORDS < <(od -An -tu8 -v "$results" | tr -s ' ' '\n' | grep -v '^$')
  local n="${TTF_WORDS[0]}" kk="${TTF_WORDS[1]}"
  local s0="${TTF_WORDS[2]}" s1="${TTF_WORDS[3]}" s2="${TTF_WORDS[4]}" s3="${TTF_WORDS[5]}"
  local rh0="${TTF_WORDS[6]}" rh1="${TTF_WORDS[7]}" rh2="${TTF_WORDS[8]}" rh3="${TTF_WORDS[9]}"
  local sh0="${TTF_WORDS[10]}" sh1="${TTF_WORDS[11]}" sh2="${TTF_WORDS[12]}" sh3="${TTF_WORDS[13]}"
  local v0="${TTF_WORDS[14]}" v1="${TTF_WORDS[15]}" v2="${TTF_WORDS[16]}" v3="${TTF_WORDS[17]}"
  local vc="${TTF_WORDS[18]}" sft="${TTF_WORDS[19]}"
  local vm="${TTF_WORDS[20]}" nm="${TTF_WORDS[21]}" md="${TTF_WORDS[22]}"
  local vp="${TTF_WORDS[23]}" np="${TTF_WORDS[24]}"
  local ips="${TTF_WORDS[25]}" rvs="${TTF_WORDS[26]}"
  local b2i="${TTF_WORDS[28]}" b3i="${TTF_WORDS[30]}"
  local rmin="${TTF_WORDS[31]}" rmax="${TTF_WORDS[32]}" rsteps="${TTF_WORDS[33]}" wvm="${TTF_WORDS[34]}"

  printf '  %sTFD-1/2 · shard replay-check catches BOTH Byzantine roots%s\n' "$BOLD" "$RESET"
  kv "shard split" "n=$n into $kk contiguous shards — sizes $s0 / $s1 / $s2 / $s3"
  kv "shard 0 (honest)" "true/replay $rh0 == submitted $sh0 → verdict $v0"
  kv "shard 1 (honest)" "true/replay $rh1 == submitted $sh1 → verdict $v1"
  kv "shard 2 (WRONG-WEIGHTS)" "true/replay $rh2 != submitted $sh2 → verdict $v2"
  kv "shard 3 (STEPS-LIE)" "true/replay $rh3 != submitted $sh3 → verdict $v3"
  if [ "$v0" = 1 ] && [ "$v1" = 1 ] && [ "$v2" = 0 ] && [ "$v3" = 0 ]; then
    ok "TFD-1 + TFD-2 PROVEN — honest shards replay-EQUAL, both Byzantine roots replay-DIFFER → verdicts [1,1,0,0] (checks 10..16 held)"
  else
    bad "verdicts were not [1,1,0,0] — the stone would have exited 10..16"
  fi

  echo
  printf '  %sTFD-3 · the punchline — statistics ACCEPTS what verification REJECTS%s\n' "$BOLD" "$RESET"
  kv "invariant filter" "per-column-sum-0 pass-sum = $ips of 4 (accepts BOTH Byzantine)"
  kv "replay verdict" "verdict-sum = $rvs of 4 (refuses BOTH Byzantine)"
  kv "honest range" "[$( [ "$rmin" = 18446744073709551610 ] && echo -6 || echo "$rmin" ), $rmax] — byz2 in-range $b2i, byz3 in-range $b3i"
  if [ "$ips" = 4 ] && [ "$rvs" = 2 ] && [ "$b2i" = 1 ] && [ "$b3i" = 1 ]; then
    ok "TFD-3 PROVEN — the ONE cheap statistic accepts all 4 (pass-sum 4); only replay refuses the 2 Byzantine (verdict-sum 2) (checks 21..23 held)"
  else
    bad "the statistics-vs-replay contrast did not hold — the stone would have exited 21..23"
  fi

  echo
  printf '  %sTFD-4/5 · verified merge by power-of-two shift, replay cost%s\n' "$BOLD" "$RESET"
  kv "verified merge" "(Wh0+Wh1) >> $sft = $vm  policy $vp/2010  (count $vc = 2^$sft, Σ Wh $( [ "$wvm" = 18446744073709551539 ] && echo -77 || echo "$wvm" ))"
  kv "naive merge" "(Σ four) >> 2 = $nm  policy $np/2010  (differ $md — the trap: HIGHER yet unverified)"
  kv "replay cost" "Σ declared = $rsteps steps (verification DOUBLES the federation's training compute)"
  if [ "$sft" = 1 ] && [ "$md" = 1 ] && [ "$rsteps" = 34170 ]; then
    ok "TFD-4 + TFD-5 PROVEN — verified merge (shift 1) ≠ naive merge, replay cost 34170 in closed form (checks 17..20, 24 held)"
  else
    bad "merge / replay-cost witnesses off — the stone would have exited 17..20 or 24"
  fi
  rm -f "$log"
}

# ── ACT 5 — THE CROSS-INVOCATION ACT (DV-2, the runner-measured claim) ───────
# Runs the race N-1 MORE times in SEPARATE work dirs and bit-compares the 18
# trained-state words (bytes 64..208: 10 weights + replica 0's 8-lane curve)
# across all runs. The timing/statm words (bytes 0..64) are EXCLUDED — they vary
# by design. tensor_fed is ALSO compared, but its ENTIRE 96-byte fed.results is
# deterministic (no timing / statm), so the whole file is diffed. This is the ONE
# claim the runner itself measures (§7 DV-2).
act_cross() {
  header "ACT V · CROSS-INVOCATION — DV-2 measured over $RUNS runs"
  local base_results="$WORK_ROOT/$RACE1_KEY/race.results"
  local base_fed="$WORK_ROOT/$FED1_KEY/fed.results"
  local base_bp="$WORK_ROOT/$BP1_KEY/backprop.results"
  local base_att="$WORK_ROOT/$ATT1_KEY/attention.results"
  local base_cmp="$WORK_ROOT/$CMP1_KEY/compose.results"
  local base_bis="$WORK_ROOT/$BIS1_KEY/bisect.results"
  local base_unl="$WORK_ROOT/$UNL1_KEY/unlearn.results"
  local base_iso="$WORK_ROOT/$ISO1_KEY/isolate.results"
  local base_fv2="$WORK_ROOT/$FV21_KEY/fedv2.results"
  local base_xor="$WORK_ROOT/$XOR1_KEY/xor.results"
  local base_ttt="$WORK_ROOT/$TTT1_KEY/ttt.results"
  local base_ttu="$WORK_ROOT/$TTU1_KEY/ttt_unlearn.results"
  local base_ttf="$WORK_ROOT/$TTF1_KEY/ttt_fed.results"
  if [ ! -f "$base_results" ]; then
    bad "run 1 produced no race.results — cannot measure DV-2"
    mark_fail "DV-2: run 1 missing race.results" 1
    return
  fi
  note "tensor_race:      18 state words (bytes 64..208) — weights + replica-0 curve"
  note "tensor_fed:       all 12 words (bytes 0..96) — every word deterministic"
  note "tensor_backprop:  all 12 words (bytes 0..96) — every word deterministic"
  note "tensor_attention: all 20 words (bytes 0..160) — every word deterministic"
  note "tensor_compose:   all 12 words (bytes 0..96) — every word deterministic"
  note "tensor_bisect:    all 12 words (bytes 0..96) — every word deterministic"
  note "tensor_unlearn:   all 17 words (bytes 0..136) — every word deterministic"
  note "tensor_isolate:   all 18 words (bytes 0..144) — every word deterministic"
  note "tensor_fedv2:     all 34 words (bytes 0..272) — every word deterministic"
  note "tensor_xor:       all 29 words (bytes 0..232) — every word deterministic"
  note "tensor_ttt:       all 28 words (bytes 0..224) — every word deterministic"
  note "tensor_ttt_unlearn: all 25 words (bytes 0..200) — every word deterministic"
  note "tensor_ttt_fed:   all 35 words (bytes 0..280) — every word deterministic"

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

    # tensor_backprop: the whole file is deterministic — compare it in full.
    if [ -f "$base_bp" ]; then
      local bkey="cklang_ai_bp_$n"
      local blog; blog="$(mktemp)"
      local bcode; bcode="$(run_stone "$bkey" "$BACKPROP_DIR" "$blog")"
      local bf="$WORK_ROOT/$bkey/backprop.results"
      if [ "$bcode" -ne 42 ]; then
        bad "backprop run $n: exit $bcode — $(interpret_backprop_exit "$bcode")"
        mark_fail "tensor_backprop (run $n) exit $bcode" "$bcode"
        identical="no"
      elif cmp -s "$base_bp" "$bf"; then
        ok "bp   run 1 vs run $n: ALL 12 words BYTE-IDENTICAL"
      else
        bad "bp   run 1 vs run $n: backprop.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: backprop run 1 vs run $n diverged" 1
      fi
      rm -f "$blog"
    fi

    # tensor_attention: the whole file is deterministic — compare it in full.
    if [ -f "$base_att" ]; then
      local akey="cklang_ai_att_$n"
      local alog; alog="$(mktemp)"
      local acode; acode="$(run_stone "$akey" "$ATTENTION_DIR" "$alog")"
      local af="$WORK_ROOT/$akey/attention.results"
      if [ "$acode" -ne 42 ]; then
        bad "attention run $n: exit $acode — $(interpret_attention_exit "$acode")"
        mark_fail "tensor_attention (run $n) exit $acode" "$acode"
        identical="no"
      elif cmp -s "$base_att" "$af"; then
        ok "att  run 1 vs run $n: ALL 20 words BYTE-IDENTICAL"
      else
        bad "att  run 1 vs run $n: attention.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: attention run 1 vs run $n diverged" 1
      fi
      rm -f "$alog"
    fi

    # tensor_compose: the whole file is deterministic — compare it in full.
    if [ -f "$base_cmp" ]; then
      local ckey="cklang_ai_cmp_$n"
      local clog; clog="$(mktemp)"
      local ccode; ccode="$(run_stone "$ckey" "$COMPOSE_DIR" "$clog")"
      local cf="$WORK_ROOT/$ckey/compose.results"
      if [ "$ccode" -ne 42 ]; then
        bad "compose run $n: exit $ccode — $(interpret_compose_exit "$ccode")"
        mark_fail "tensor_compose (run $n) exit $ccode" "$ccode"
        identical="no"
      elif cmp -s "$base_cmp" "$cf"; then
        ok "cmp  run 1 vs run $n: ALL 12 words BYTE-IDENTICAL"
      else
        bad "cmp  run 1 vs run $n: compose.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: compose run 1 vs run $n diverged" 1
      fi
      rm -f "$clog"
    fi

    # tensor_bisect: the whole file is deterministic — compare it in full.
    if [ -f "$base_bis" ]; then
      local dkey="cklang_ai_bis_$n"
      local dlog; dlog="$(mktemp)"
      local dcode; dcode="$(run_stone "$dkey" "$BISECT_DIR" "$dlog")"
      local df="$WORK_ROOT/$dkey/bisect.results"
      if [ "$dcode" -ne 42 ]; then
        bad "bisect run $n: exit $dcode — $(interpret_bisect_exit "$dcode")"
        mark_fail "tensor_bisect (run $n) exit $dcode" "$dcode"
        identical="no"
      elif cmp -s "$base_bis" "$df"; then
        ok "bis  run 1 vs run $n: ALL 12 words BYTE-IDENTICAL"
      else
        bad "bis  run 1 vs run $n: bisect.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: bisect run 1 vs run $n diverged" 1
      fi
      rm -f "$dlog"
    fi

    # tensor_unlearn: the whole file is deterministic — compare it in full.
    if [ -f "$base_unl" ]; then
      local ukey="cklang_ai_unl_$n"
      local ulog; ulog="$(mktemp)"
      local ucode; ucode="$(run_stone "$ukey" "$UNLEARN_DIR" "$ulog")"
      local uf="$WORK_ROOT/$ukey/unlearn.results"
      if [ "$ucode" -ne 42 ]; then
        bad "unlearn run $n: exit $ucode — $(interpret_unlearn_exit "$ucode")"
        mark_fail "tensor_unlearn (run $n) exit $ucode" "$ucode"
        identical="no"
      elif cmp -s "$base_unl" "$uf"; then
        ok "unl  run 1 vs run $n: ALL 17 words BYTE-IDENTICAL"
      else
        bad "unl  run 1 vs run $n: unlearn.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: unlearn run 1 vs run $n diverged" 1
      fi
      rm -f "$ulog"
    fi

    # tensor_isolate: the whole file is deterministic — compare it in full.
    if [ -f "$base_iso" ]; then
      local ikey="cklang_ai_iso_$n"
      local ilog; ilog="$(mktemp)"
      local icode; icode="$(run_stone "$ikey" "$ISOLATE_DIR" "$ilog")"
      local if_="$WORK_ROOT/$ikey/isolate.results"
      if [ "$icode" -ne 42 ]; then
        bad "isolate run $n: exit $icode — $(interpret_isolate_exit "$icode")"
        mark_fail "tensor_isolate (run $n) exit $icode" "$icode"
        identical="no"
      elif cmp -s "$base_iso" "$if_"; then
        ok "iso  run 1 vs run $n: ALL 18 words BYTE-IDENTICAL"
      else
        bad "iso  run 1 vs run $n: isolate.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: isolate run 1 vs run $n diverged" 1
      fi
      rm -f "$ilog"
    fi

    # tensor_fedv2: the whole file is deterministic — compare it in full.
    if [ -f "$base_fv2" ]; then
      local vkey="cklang_ai_fv2_$n"
      local vlog; vlog="$(mktemp)"
      local vcode; vcode="$(run_stone "$vkey" "$FEDV2_DIR" "$vlog")"
      local vf="$WORK_ROOT/$vkey/fedv2.results"
      if [ "$vcode" -ne 42 ]; then
        bad "fedv2 run $n: exit $vcode — $(interpret_fedv2_exit "$vcode")"
        mark_fail "tensor_fedv2 (run $n) exit $vcode" "$vcode"
        identical="no"
      elif cmp -s "$base_fv2" "$vf"; then
        ok "fv2  run 1 vs run $n: ALL 34 words BYTE-IDENTICAL"
      else
        bad "fv2  run 1 vs run $n: fedv2.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: fedv2 run 1 vs run $n diverged" 1
      fi
      rm -f "$vlog"
    fi

    # tensor_xor: the whole file is deterministic — compare it in full.
    if [ -f "$base_xor" ]; then
      local xkey="cklang_ai_xor_$n"
      local xlog; xlog="$(mktemp)"
      local xcode; xcode="$(run_stone "$xkey" "$XOR_DIR" "$xlog")"
      local xf="$WORK_ROOT/$xkey/xor.results"
      if [ "$xcode" -ne 42 ]; then
        bad "xor run $n: exit $xcode — $(interpret_xor_exit "$xcode")"
        mark_fail "tensor_xor (run $n) exit $xcode" "$xcode"
        identical="no"
      elif cmp -s "$base_xor" "$xf"; then
        ok "xor  run 1 vs run $n: ALL 29 words BYTE-IDENTICAL"
      else
        bad "xor  run 1 vs run $n: xor.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: xor run 1 vs run $n diverged" 1
      fi
      rm -f "$xlog"
    fi

    # tensor_ttt: the whole 224-byte file is deterministic — compare it in full.
    if [ -f "$base_ttt" ]; then
      local tkey="cklang_ai_ttt_$n"
      local tlog; tlog="$(mktemp)"
      local tcode; tcode="$(run_stone "$tkey" "$TTT_DIR" "$tlog")"
      local tf="$WORK_ROOT/$tkey/ttt.results"
      if [ "$tcode" -ne 42 ]; then
        bad "ttt run $n: exit $tcode — $(interpret_ttt_exit "$tcode")"
        mark_fail "tensor_ttt (run $n) exit $tcode" "$tcode"
        identical="no"
      elif cmp -s "$base_ttt" "$tf"; then
        ok "ttt  run 1 vs run $n: ALL 28 words BYTE-IDENTICAL"
      else
        bad "ttt  run 1 vs run $n: ttt.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: ttt run 1 vs run $n diverged" 1
      fi
      rm -f "$tlog"
    fi

    # tensor_ttt_unlearn: the whole 200-byte file is deterministic — compare in full.
    if [ -f "$base_ttu" ]; then
      local ukey="cklang_ai_ttt_unlearn_$n"
      local ulog2; ulog2="$(mktemp)"
      local u2code; u2code="$(run_stone "$ukey" "$TTTU_DIR" "$ulog2")"
      local uf2="$WORK_ROOT/$ukey/ttt_unlearn.results"
      if [ "$u2code" -ne 42 ]; then
        bad "ttt_unlearn run $n: exit $u2code — $(interpret_ttt_unlearn_exit "$u2code")"
        mark_fail "tensor_ttt_unlearn (run $n) exit $u2code" "$u2code"
        identical="no"
      elif cmp -s "$base_ttu" "$uf2"; then
        ok "ttu  run 1 vs run $n: ALL 25 words BYTE-IDENTICAL"
      else
        bad "ttu  run 1 vs run $n: ttt_unlearn.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: ttt_unlearn run 1 vs run $n diverged" 1
      fi
      rm -f "$ulog2"
    fi

    # tensor_ttt_fed: the whole 280-byte file is deterministic — compare in full.
    if [ -f "$base_ttf" ]; then
      local fkey2="cklang_ai_ttt_fed_$n"
      local flog2; flog2="$(mktemp)"
      local f2code; f2code="$(run_stone "$fkey2" "$TTTF_DIR" "$flog2")"
      local ff2="$WORK_ROOT/$fkey2/ttt_fed.results"
      if [ "$f2code" -ne 42 ]; then
        bad "ttt_fed run $n: exit $f2code — $(interpret_ttt_fed_exit "$f2code")"
        mark_fail "tensor_ttt_fed (run $n) exit $f2code" "$f2code"
        identical="no"
      elif cmp -s "$base_ttf" "$ff2"; then
        ok "ttf  run 1 vs run $n: ALL 35 words BYTE-IDENTICAL"
      else
        bad "ttf  run 1 vs run $n: ttt_fed.results DIFFER"
        identical="no"
        mark_fail "DV-2 FALSIFIED: ttt_fed run 1 vs run $n diverged" 1
      fi
      rm -f "$flog2"
    fi
  done

  echo
  CROSS_IDENTICAL="$identical"   # the comparison ACT cites this DV-2 verdict
  if [ "$identical" = yes ]; then
    ok "DV-2 MEASURED: trained state bit-identical across all $RUNS invocations (race + fed + backprop + attention + compose + bisect + unlearn + isolate + fedv2 + xor + ttt + ttt_unlearn + ttt_fed)"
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
  header "ACT VI · TESTS — the native CkLang test suites (scoreboard)"
  run_suite "$MATVEC_DIR"   cklang_ai_t_matvec   "tensor_matvec"
  run_suite "$TRAIN_DIR"    cklang_ai_t_train    "tensor_train"
  run_suite "$RACE_DIR"     cklang_ai_t_race     "tensor_race"
  run_suite "$FED_DIR"      cklang_ai_t_fed      "tensor_fed"
  run_suite "$BACKPROP_DIR" cklang_ai_t_backprop "tensor_backprop"
  run_suite "$ATTENTION_DIR" cklang_ai_t_attention "tensor_attention"
  run_suite "$COMPOSE_DIR"  cklang_ai_t_compose  "tensor_compose"
  run_suite "$BISECT_DIR"   cklang_ai_t_bisect   "tensor_bisect"
  run_suite "$UNLEARN_DIR"  cklang_ai_t_unlearn  "tensor_unlearn"
  run_suite "$ISOLATE_DIR"  cklang_ai_t_isolate  "tensor_isolate"
  run_suite "$FEDV2_DIR"    cklang_ai_t_fedv2    "tensor_fedv2"
  run_suite "$XOR_DIR"      cklang_ai_t_xor      "tensor_xor"
  run_suite "$TTT_DIR"      cklang_ai_t_ttt      "tensor_ttt"
  run_suite "$TTTU_DIR"     cklang_ai_t_ttt_unl  "tensor_ttt_unlearn"
  run_suite "$TTTF_DIR"     cklang_ai_t_ttt_fed  "tensor_ttt_fed"
}

# ── ACT 6b — THE COMPARISON (three design choices vs the float-autograd mainstream) ──
# Renders how the CkLang tensor/ML substrate stands against the main players
# (PyTorch · TensorFlow · JAX) along the three axioms that define it: integer-only
# maths, pre-allocated memory, in-place gradient descent. Every CkLang cell is a
# number an EARLIER act already parsed from a stone (guarded — a failed act leaves a
# "?"), so this ACT still INVENTS NOTHING: it reads the stones' words, it does not
# re-measure. Every FRAMEWORK cell is a DOCUMENTED design property of that framework
# — a cited architectural fact, NOT a benchmark measured here. The honesty line is
# strict: badges (PROVEN / MEASURED) appear ONLY on CkLang cells; framework cells are
# plainly-labelled "float-autograd:" design facts with no number claimed.
#
# Framework facts asserted (all documented, uncontroversial):
#   • default dtype is IEEE-754 float32 (torch/tf/jax); float + is non-associative,
#     so reduction order changes the result bit-for-bit — determinism is best-effort
#     (PyTorch "Reproducibility" docs), never bit-exact across device/release.
#   • autograd records a tape and a caching allocator holds live tensors; memory
#     scales with graph depth / batch — gradient-checkpointing exists to fight it.
#   • autograd forbids in-place mutation of graph tensors (the version-counter guard);
#     each step allocates fresh gradient tensors.
cmp_axiom() { # title, ck_badge, ck_fact, float_fact, implication
  printf '  %s%s%s\n' "$BOLD" "$1" "$RESET"
  printf '    %s  %sCkLang%s   %s\n' "$(badge "$2")" "$CYAN" "$RESET" "$3"
  printf '    %sfloat-autograd:%s %s\n' "$DIM" "$RESET" "$4"
  printf '    %s⇒ %s%s\n' "$GREEN" "$5" "$RESET"
  echo
}
cmp_buy() { # capability, ck_badge, ck_fact, float_fact
  printf '  %s  %s%-22s%s %s\n' "$(badge "$2")" "$BOLD" "$1" "$RESET" "$3"
  printf '  %s                         float-autograd: %s%s\n' "$DIM" "$4" "$RESET"
}

act_comparison() {
  header "ACT VII · THE COMPARISON — CkLang vs the float-autograd mainstream (PyTorch · TF · JAX)"
  note "CkLang cells are MEASURED / PROVEN this run (each traces to a stone above)."
  note "framework cells are DOCUMENTED design properties — cited, NOT benchmarked here."
  echo

  # Numbers the earlier acts already parsed (guarded: a failed act renders "?").
  local ops="${WORDS[1]:-?}" derived="${WORDS[2]:-?}"
  local s0="${WORDS[3]:-?}" s1="${WORDS[4]:-?}" s2="${WORDS[5]:-?}"
  local nrep="${WORDS[6]:-10}" dv2="${CROSS_IDENTICAL:-?}"
  local ul="${UNL_WORDS[1]:-?}" fs="${UNL_WORDS[2]:-?}" infl="${UNL_WORDS[3]:-?}"
  local cul="${BIS_WORDS[1]:-?}" rep="${BIS_WORDS[2]:-?}" bn="${BIS_WORDS[10]:-?}" l2n="${BIS_WORDS[11]:-?}"
  local v0="${FV2_WORDS[3]:-?}" v1="${FV2_WORDS[7]:-?}" v2="${FV2_WORDS[11]:-?}" v3="${FV2_WORDS[15]:-?}"
  local vm="${FV2_WORDS[17]:-?}" nm="${FV2_WORDS[18]:-?}"
  local sB="${ISO_WORDS[6]:-?}" sA="${ISO_WORDS[7]:-?}"

  local dv2txt; case "$dv2" in
    yes) dv2txt="byte-identical across $RUNS invocations" ;;
    no)  dv2txt="DIVERGED across invocations (see ACT V)" ;;
    *)   dv2txt="cross-invocation not measured" ;;
  esac

  printf '  %s─ THE THREE AXIOMS, each with its measured consequence ─%s\n\n' "$DIM" "$RESET"

  cmp_axiom \
    "AXIOM 1 · INTEGER MATHS ONLY  (the tensor substrate is fixed-point S=16 — zero float)" \
    PROVEN \
    "$nrep in-process replicas bit-identical (DV-1); 13 stones $dv2txt (DV-2)" \
    "IEEE-754 float32 default; + is non-associative → reduction order changes the bits; run-to-run / cross-device drift; determinism is best-effort, never bit-exact" \
    "training is a REPRODUCIBLE FUNCTION, not a run-to-run distribution"

  cmp_axiom \
    "AXIOM 2 · PRE-ALLOCATED MEMORY  (the working set is fixed before step 1)" \
    MEASURED \
    "resident FLAT over 100k steps — statm s0=s1=s2 = $s0/$s1/$s2 pages (MSR-1)" \
    "caching allocator + autograd tape grow with graph depth / batch; gradient-checkpointing exists to fight it; no static memory bound" \
    "the hot loop never calls the OS — a hard real-time / embedded-shaped footprint"

  cmp_axiom \
    "AXIOM 3 · IN-PLACE GRADIENT DESCENT  (one weight array, mutated N times)" \
    MEASURED \
    "ops counted == closed-form derived ($ops == $derived) (CCR-1); weights mutated in situ" \
    "autograd forbids in-place mutation of graph tensors (version-counter guard); each step allocates fresh gradient tensors; .data escapes break the graph" \
    "no tape, no per-step allocation — the op count is known in closed form"

  printf '  %s─ WHAT THE THREE AXIOMS BUY — things float autograd CANNOT do bit-exactly ─%s\n\n' "$DIM" "$RESET"

  cmp_buy "EXACT UNLEARNING" PROVEN \
    "unlearn-by-replay BIT-EQUALS from-scratch-without ($ul == $fs; influence $infl) — UNL-1/TUL-1" \
    "only approximate (gradient-influence estimates); cannot prove a sample's influence is gone"

  cmp_buy "SAMPLE BISECTION" PROVEN \
    "culprit sample = $cul found in $rep = ⌈log2 $bn⌉ = $l2n exact replays — BIS-1/2" \
    "divergence is float noise, not a bit-event; you cannot bisect training to one sample"

  cmp_buy "VERIFIABLE FEDERATION" PROVEN \
    "recompute == submitted to the bit; verdicts [${v0}${v1}${v2}${v3}] catch 2 Byzantine; verified $vm ≠ naive $nm — FED-4/5, TFD" \
    "replay never bit-matches → must trust statistics, which the stones show ACCEPT the Byzantine shards"

  cmp_buy "PROVABLE ISOLATION" PROVEN \
    "the excluded partition is bit-unchanged (sentinels $sB / $sA survive a full run) — ISO-1" \
    "no bit-fact to check; non-interference is unobservable under float drift"

  echo
  note "the axioms are the CAUSE; the four capabilities are the EFFECT — each is a"
  note "consequence of maths that is exact, memory that is fixed, and state that is mutated in place."
  note "this ACT does not claim CkLang is FASTER — it shows what determinism makes POSSIBLE."
}

# ── ACT 7 — THE SUMMARY PANEL (the claims ledger) ────────────────────────────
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
  ledger_line DEFERRED "FED-3" "narrowed by tensor_fedv2: multi-PROCESS / cross-MACHINE shards + coordinator trust (the verification law is proven, process-shape-independent; nonlinear/K>1 stays approximate)"
  ledger_line PROVEN   "MM-1"  "forward A·B vs hand table (tensor_backprop exit 42 / else 10..13)"
  ledger_line PROVEN   "MM-2"  "backward IS forward over transposed views: dA=dC·Bᵀ, dB=Aᵀ·dC (else 14/15/16)"
  ledger_line PROVEN   "MM-3"  "a matmul-substrate descent step decreases loss 6400→538 (else 17/18/19)"
  ledger_line DEFERRED "MM-4"  "batched / multi-step / nonlinear matmul training (needs += batch, activations)"
  ledger_line PROVEN   "ATT-1" "hard attention forward: scores-via-matmul + argmax (incl. tie) + gather (tensor_attention exit 42 / else 10..13)"
  ledger_line PROVEN   "ATT-2" "sparse-gradient exactness: selected rows exact, non-selected BIT-UNCHANGED (else 14/15)"
  ledger_line PROVEN   "ATT-3" "attention-substrate training: loss → 0 exactly, un-routed rows provably untouched (else 16..19)"
  ledger_line DEFERRED "ATT-4" "soft / 2^x-shift scoring, sequence stacking, multi-head (needs value-type + more geometry)"
  ledger_line PROVEN   "CMP-1" "certificate survival: injected block bit-equals witness + in-situ re-check reproduces certified output (tensor_compose exit 42 / else 12/13)"
  ledger_line PROVEN   "CMP-2" "provable freezing: block bit-unchanged + adjacent guard sentinel survives (else 14)"
  ledger_line PROVEN   "CMP-3" "the composition learns: stage-2 loss → 0 exactly with the block frozen, Wn lands on c (else 15..18)"
  ledger_line DEFERRED "CMP-4" "adapters / representation mismatch / effective composition in general (empirical; only freezing + survival claimed)"
  ledger_line PROVEN   "BIS-1" "divergence is a bit-event: histories bit-equal through c, first differ at c+1, persists (tensor_bisect exit 42 / else 11..15)"
  ledger_line PROVEN   "BIS-2" "bisection finds the culprit: lands on c in ⌈log2 N⌉ replays, closed-form cost, deterministic (else 16..19)"
  ledger_line PROVEN   "BIS-3" "checkpoint-spaced bisection: influence onset in ⌈log2 N⌉ replays, 1 replay step vs from-zero 15 (tensor_unlearn exit 42 / else 21..23)"
  ledger_line PROVEN   "UNL-1" "exact unlearning: resume-from-checkpoint replay without u bit-equals from-scratch-without-u (tensor_unlearn exit 42 / else 10..14)"
  ledger_line PROVEN   "UNL-2" "the influence delta (original − unlearned = 8) emitted, nonzero — the non-vacuity witness (else 15/16)"
  ledger_line PROVEN   "UNL-3" "cost in closed form: unlearn N−p−1 = 3 updates vs from-scratch N−1 = 7, counted dynamically (else 17..19)"
  ledger_line DEFERRED "UNL-4" "approximate / gradient-influence unlearning, multi-sample removal (float-land research; only exact replay claimed)"
  ledger_line PROVEN   "ISO-1" "run-long non-interference: the excluded partition bit-unchanged across a full run — single-class sentinels + interleaved guards + trajectory match (tensor_isolate exit 42 / else 10..20)"
  ledger_line PROVEN   "ISO-2" "isolation did not lobotomize: both partitions converge exactly (loss 0/0), per-class counts closed-form 4/4 (else 21..24)"
  ledger_line DEFERRED "ISO-3" "soft / partial routing (a sample updating both partitions with weights) — only hard routing is claimed"
  ledger_line PROVEN   "FED-4" "the replay-check law: an honest shard's submission bit-equals a replay of its declared work (tensor_fedv2 exit 42 / else 10..16)"
  ledger_line PROVEN   "FED-5" "Byzantine detection by proof: 2 corrupt shards FAIL their replay checks; the verified-subset merge survives to the optimum; naive merge diverges (else 17..30)"
  ledger_line PROVEN   "XOR-1" "MLP forward exactness: predictions land on (0,1,1,0), weights on the hand table (tensor_xor exit 42 / else 10..12)"
  ledger_line PROVEN   "XOR-2" "the linear negative control stagnates at the proven floor L* = 2 > 0 — a line cannot learn XOR (else 13..16)"
  ledger_line PROVEN   "XOR-3" "convergence + the mask law: loss 14→1→0 exactly, ReLU mask bit-constant, W1 moved through the nonlinearity, converged fixed point (else 17..22)"
  ledger_line PROVEN   "TTT-1" "perfect-play labels: retrograde reproduces the 5 named labels, outcome(empty)=0, label domain 2423 (tensor_ttt exit 42 / else 10..11)"
  ledger_line PROVEN   "TTT-2" "the tactical dataset is exactly 2010 states (1498 win + 512 block), ascending code order (else 12..13)"
  ledger_line PROVEN   "TTT-3" "forward + initial margin loss from Wh=0 is 4792 = Σ(|legal|−1); the step-0 update writes column 22 balanced (else 14)"
  ledger_line PROVEN   "TTT-4" "convergence: loss reaches EXACTLY 0 by epoch 17, the 18-word NON-monotone curve matches (checkpoint-anchored) (else 15..17)"
  ledger_line PROVEN   "TTT-5" "policy exactness: argmax over legal cells == perfect move on all 2010 (else 18)"
  ledger_line PROVEN   "TTT-6" "balanced-update invariant: Σ Wh ≡ 0 at every epoch checkpoint (else 19)"
  ledger_line PROVEN   "TTT-7" "determinism: two in-process runs byte-identical — 28 words + final Wh (else 20)"
  ledger_line PROVEN   "TUL-1" "exact unlearning: resume-from-W_1024 replay without the game bit-equals from-scratch-without (both hash 10470115634278858613) (tensor_ttt_unlearn exit 42 / else 12..14)"
  ledger_line PROVEN   "TUL-2" "non-tautological prefix reuse: original W_1024 bit-equals the shortened list's own W_1024 (else 11)"
  ledger_line PROVEN   "TUL-3" "influence delta as artifact: original vs unlearned differ in 66 of 432 words (L1 68), nonzero (else 15..16)"
  ledger_line PROVEN   "TUL-4" "cost in closed form: unlearn replayed 33095 = 17n'−p vs from-scratch 34119 = 17n', reuse 1024 = p (else 17..19)"
  ledger_line PROVEN   "TUL-5" "the balanced-sum invariant survives unlearning: Σ Wh_unlearn = 0 (else 20)"
  ledger_line PROVEN   "TFD-1" "shard replay-check law: each honest shard's submission bit-equals a replay of its declared (range, 17, lr) from Wh=0; verdicts PASS (tensor_ttt_fed exit 42 / else 10..12)"
  ledger_line PROVEN   "TFD-2" "Byzantine detection by proof, two roots: shard 2 wrong-weights + shard 3 steps-lie both FAIL replay → [1,1,0,0] (else 13..16)"
  ledger_line PROVEN   "TFD-3" "invisible to statistics: both Byzantine preserve the column-sum-0 invariant and lie in [−6,10]; filter accepts all 4 (pass-sum 4), replay accepts 2 (verdict-sum 2) (else 21..23)"
  ledger_line PROVEN   "TFD-4" "verified merge by power-of-two shift: count 2 → (Wh0+Wh1)>>1 = 5158262737156228050 ≠ naive (Σ)>>2 = 13006810372456514591 (else 17..20)"
  ledger_line MEASURED "TFD-5" "replay cost Σ declared = 34170 (verification doubles compute); verified-merge policy 1756/2010 MEASURED (naive 1807 HIGHER — the trap) (else 24)"
  ledger_line DEFERRED "XOR-4" "general ReLU training with a MOVING mask, multi-layer / wider nets, other activations (constant-mask single-hidden-layer only claimed)"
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
  act_matmul
  act_attention
  act_composition
  act_bisection
  act_unlearning
  act_isolation
  act_fedv2
  act_xor
  act_ttt
  act_ttt_unlearn
  act_ttt_fed
  act_cross
  act_tests
  act_comparison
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

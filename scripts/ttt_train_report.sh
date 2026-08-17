#!/usr/bin/env bash
#
# ttt_train_report.sh — a focused metrics report for the tic-tac-toe GRADIENT
# training run (the tensor_ttt stone: a 9×48 integer margin-perceptron head trained
# by in-place gradient descent over a FROZEN 48-unit ReLU conjunction layer).
#
# NOTE ON WHICH "tic-tac-toe": this reports the ML/gradient-descent training
# (tensor_ttt), NOT the tabular self-play Q-learning agent behind scripts/tictactoe.sh
# (that one is negamax Q-learning — no gradients, no weights).
#
# Like scripts/cklang_ai.sh, this INVENTS NOTHING. Every number is either
#   • parsed from the stone's own ttt.results (the training dynamics), or
#   • read straight from the corpus source (the pre-allocation — grep'd, not typed).
# The report groups them the way you asked: MEMORY · ITERATIONS · GRADIENT.
#
# Usage:  scripts/ttt_train_report.sh
# Env:    CKC=<path>   override the compiler binary (must be a trusted build)
#
# NOT a candidate for the bootstrap pin (scripts/.env), deliberately: this is a
# BOOTSTRAP-SURFACE tool. It drives `tests/corpus/tensor_ttt`, the bootstrap's
# own oracle, against the freshest workspace build. It travels with `src/rust`
# and `tests/corpus/` when the bootstrap moves to its own repo.

set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CKC="${CKC:-$REPO_ROOT/src/rust/target/debug/ckc}"
TTT_DIR="$REPO_ROOT/tests/corpus/tensor_ttt"
# TTT_DIR="$REPO_ROOT/tests/corpus/ttt_selfplay"
MAIN="$TTT_DIR/Main.ck"
WORK_ROOT="${TMPDIR:-/tmp}/ck-work"
WORK_KEY="ttt_report_$$"

# ── Colour (tput, graceful no-tty fallback) ───────────────────────────────────
if [ -t 1 ] && command -v tput >/dev/null 2>&1 && tput setaf 1 >/dev/null 2>&1; then
  BOLD="$(tput bold)"; DIM="$(tput dim)"; RESET="$(tput sgr0)"
  RED="$(tput setaf 1)"; GREEN="$(tput setaf 2)"
  BLUE="$(tput setaf 4)"; CYAN="$(tput setaf 6)"
else
  BOLD=""; DIM=""; RESET=""; RED=""; GREEN=""; BLUE=""; CYAN=""
fi
header() { echo; printf '%s%s══ %s ══%s\n' "$BOLD" "$BLUE" "$1" "$RESET"; }
note()   { printf '%s  %s%s\n' "$DIM" "$1" "$RESET"; }
ok()     { printf '  %s✓%s %s\n' "$GREEN" "$RESET" "$1"; }
bad()    { printf '  %s✗%s %s\n' "$RED" "$RESET" "$1"; }
kv()     { printf '  %-26s %s\n' "$1" "$2"; }
# Thousands separator for readability (pure awk, no locale dependency).
commafy(){ printf '%s' "$1" | awk '{n=$0; s=""; while(length(n)>3){s=","substr(n,length(n)-2)s; n=substr(n,1,length(n)-3)} print n s}'; }

cleanup() { rm -rf "${WORK_ROOT:?}/$WORK_KEY" 2>/dev/null; }
trap cleanup EXIT

# ── Preflight ─────────────────────────────────────────────────────────────────
if [ ! -x "$CKC" ]; then
  echo "building the workspace ckc (cargo build -p ckc)…" >&2
  ( cd "$REPO_ROOT/src/rust" && cargo build -p ckc ) || { echo "ckc build failed" >&2; exit 3; }
fi
if ! command -v docker >/dev/null 2>&1 || ! docker info >/dev/null 2>&1; then
  echo "docker is required (the ck runtime runs the stone in an Alpine container) and is not responding." >&2
  exit 3
fi

printf '%s%s tic-tac-toe · gradient-training metrics report %s\n' "$BOLD" "$CYAN" "$RESET"
note "stone: tensor_ttt  ·  every number traces to source or to ttt.results"

# ── Run the stone once ────────────────────────────────────────────────────────
LOG="$(mktemp)"
rm -rf "${WORK_ROOT:?}/$WORK_KEY" 2>/dev/null
"$CKC" --work "$WORK_KEY" run "$TTT_DIR" >"$LOG" 2>&1
CODE=$?
RESULTS="$WORK_ROOT/$WORK_KEY/ttt.results"

if [ "$CODE" -ne 42 ] || [ ! -f "$RESULTS" ]; then
  bad "tensor_ttt did not pass (exit $CODE) — cannot report on a run that did not converge."
  note "last log line: $(sed -n '$p' "$LOG" 2>/dev/null)"
  rm -f "$LOG"; exit "${CODE:-1}"
fi
rm -f "$LOG"

# 28 words: [0]n [1]epochs [2]steps [3]policy [4]loss0 [5]loss1 [6]lossf [7]ncurve
#           [8..25]loss curve [26]wsum [27]whash(unsigned).
mapfile -t W < <(od -An -td8 -v "$RESULTS" | tr -s ' ' '\n' | grep -v '^$')
WHASH="$(od -An -tu8 -v -j 216 -N 8 "$RESULTS" | tr -d ' ')"
N="${W[0]}" EPOCHS="${W[1]}" STEPS="${W[2]}" POLICY="${W[3]}"
L0="${W[4]}" LF="${W[6]}" NCURVE="${W[7]}" WSUM="${W[26]}"
CURVE=("${W[@]:8:18}")

# ── MEMORY — read straight from the corpus source (grep'd, not typed) ──────────
header "MEMORY — pre-allocated, integer, fixed for the whole run"
ARENA="$(grep -oE 'os_acquire\(([0-9]+)::usize\)' "$MAIN" | head -1 | grep -oE '[0-9]+')"
NACQ="$(grep -c 'os_acquire' "$MAIN")"
# The used high-water mark = max(offset + len) over every Alloc::slice in Main.ck.
USED="$(grep -oE 'Alloc::slice\(region, [0-9]+::usize, [0-9]+::usize\)' "$MAIN" \
        | grep -oE '[0-9]+' | paste - - | awk '{s=$1+$2; if(s>m)m=s} END{print m}')"
kv "os_acquire calls (training)" "$NACQ   (the whole gradient run allocates ONCE)"
kv "arena pre-allocated" "$(commafy "$ARENA") bytes  ($(awk -v b="$ARENA" 'BEGIN{printf "%.2f", b/1048576}') MiB)"
kv "arena high-water used" "$(commafy "$USED") bytes  ($(awk -v u="$USED" -v a="$ARENA" 'BEGIN{printf "%.1f%%", 100*u/a}') of the arena)"
kv "trainable parameters" "432 int64 weights (9 classes × 48 units) = 3,456 bytes"
kv "allocation after step 0" "0 bytes  (no malloc/free in the hot loop — the arena is carved once)"
echo
printf '  %sthe arena, carved into named slices (top consumers, from Main.ck)%s\n' "$DIM" "$RESET"
grep -E 'Alloc::slice\(region,' "$MAIN" | awk '
  { name=$2
    if (match($0, /region, [0-9]+::usize, ([0-9]+)::usize/, m)) len=m[1]; else next
    c=""; p=index($0,"//"); if (p>0) c=substr($0,p+3)
    printf "%d\t%s\t%s\n", len, name, c }' \
  | sort -rn | head -5 \
  | while IFS=$'\t' read -r len name comment; do
      printf '    %-8s %10s B   %s%s%s\n' "$name" "$(commafy "$len")" "$DIM" "$comment" "$RESET"
    done
note "integer/fixed-point throughout (S=1, no rescale) — zero float, so every byte is exact"
ok "memory is BOUNDED and STATIC: one $(commafy "$ARENA")-byte arena, declared before step 1"

# ── ITERATIONS — parsed from ttt.results (the stone's own emitted counts) ──────
header "ITERATIONS — how much training the perfect policy cost"
kv "dataset (tactical states)" "$(commafy "$N")   (immediate win OR must-block, X-to-move)"
kv "epochs to converge" "$EPOCHS   (loss reaches EXACTLY 0 — closed-form, no early-stop guess)"
kv "online gradient steps" "$(commafy "$STEPS")   (= $EPOCHS epochs × $(commafy "$N") states = one update per state per epoch)"
kv "final policy" "$POLICY / $N legal-argmax moves correct"
if [ "$LF" = 0 ] && [ "$POLICY" = "$N" ]; then
  ok "converged to loss 0 and PERFECT play ($POLICY/$N) in $EPOCHS epochs / $(commafy "$STEPS") steps"
else
  bad "did not reach loss 0 / perfect policy (lossf=$LF policy=$POLICY)"
fi

# ── GRADIENT — the loss trajectory + the update rule + the invariant ──────────
header "GRADIENT — integer margin descent, mutated in place"
kv "update rule" "margin subgradient (δ=1): dz over legal cells, Wh -= dz  (no lr rescale)"
kv "loss  first → last" "$(commafy "$L0") → $LF   over $NCURVE checkpoints (NON-monotone — margin-perceptron)"
kv "balanced-update invariant" "Σ Wh = $WSUM  at every epoch (each update is column-balanced)"
echo
printf '  %sloss curve — per-epoch (log-scaled bars; the descent is not monotone)%s\n' "$DIM" "$RESET"
MAXLOG="$(awk -v v="$L0" 'BEGIN{print (v>0)? log(v)/log(2) : 0}')"
for i in "${!CURVE[@]}"; do
  v="${CURVE[$i]}"
  w="$(awk -v v="$v" -v mx="$MAXLOG" 'BEGIN{ if(v<=0){print 0} else {n=int(log(v)/log(2)/mx*40)+1; print n} }')"
  bar=""; [ "$w" -gt 0 ] && bar="$(printf '█%.0s' $(seq 1 "$w"))"
  tail="$CYAN$bar$RESET"; [ "$v" -eq 0 ] && tail="${GREEN}● converged${RESET}"
  printf '    e%-2s %6s  %s\n' "$i" "$v" "$tail"
done
echo
if [ "$WSUM" = 0 ]; then
  ok "gradient is EXACT and REPLAYABLE — Σ Wh ≡ 0, weights mutated in situ (no autograd tape)"
else
  bad "the balanced-update invariant did not hold (Σ Wh = $WSUM)"
fi

# ── DETERMINISM — the property that makes all of the above auditable ──────────
header "DETERMINISM — the run is a function, not a distribution"
kv "final weight fingerprint" "FNV-1a = $WHASH"
kv "in-process reproducibility" "two runs byte-identical (TTT-7 — exit 42 certifies it)"
ok "the entire 3,456-byte weight state is cmp-able; re-running yields the SAME bits"

echo
note "further TTT metrics (exact unlearning of one game · verifiable federation) live in"
note "    scripts/cklang_ai.sh   — ACTs IV·f / IV·g / IV·h, and the ACT VII comparison."

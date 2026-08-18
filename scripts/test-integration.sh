#!/usr/bin/env bash
# THE manual integration sweep — every `crates/*/tests/*.rs` oracle, and NOTHING
# else. **This is not a gate leg. `scripts/test.sh` does not run it.**
#
# WHY IT IS NOT A LEG (owner, 2026-08-18)
#   It costs ~37s. The four legs cost 0.7s, 3.6s, 5.0s and 1.9s. That is not a
#   property of the work — it is the shape of the thing being replaced: 57
#   binaries that each statically link the whole compiler, run ONE AT A TIME by
#   cargo, each sitting on twelve idle threads while the next waits. Folding
#   that into the gate would make the common path eight times slower to cover a
#   remainder that shrinks every time a leg script lands.
#
# WHAT IT COVERS THAT THE LEGS DO NOT
#   Most of it, and not by a little:
#     · corpus.rs           — 233 apps + their trap.md, a LARGER set than the
#                             106 the corpus leg runs
#     · conformance.rs      — 312 fixtures across lex / parser / resolve / types,
#                             per-STAGE where capability cells are whole-program
#     · architecture/       — R1-R12: the crate graph, the LoC caps, the
#                             allow-list justifications, the alloc inventory
#     · sizes_pin.rs, frame_reconcile.rs — byte-exact size and layout pins
#     · grammar_stage1/structure.rs — Grammar.ckx's measurement table, G1/G2
#     · ~30 behaviour gates — stdout goldens, exit codes, stdlib_type_clean
#   `capability.rs` is the one real overlap with a leg, and it is the migration
#   mid-flight: both shapes are alive until the binary is deleted.
#
# WHEN TO RUN IT
#   Before landing a slice. The effect-row slice (2026-08-18) was four legs ALL
#   GREEN over NINE reds that lived only here — a broken trap.md in five apps, a
#   false grammar measurement, four behaviour goldens, a missing R1 edge, and an
#   R3 LoC violation that the standing `lib.rs` red was masking. Two of those
#   were defects the slice itself introduced. Green legs are not a green tree.
#
# WHAT IT DELIBERATELY DOES NOT RUN
#   `--lib` and `--doc`. Target selection is `--test '*'`, which is every
#   INTEGRATION target and only those, so the 1354 unit tests `test-unit-tests.sh`
#   already ran are not run a second time.
#
# IF YOU EVER WANT IT FAST ENOUGH TO BE A LEG, the serialization is the whole
# cost, not the work: running the built binaries concurrently (12 at a time, one
# thread each — the same total budget) measured **10.9s against 36.6s**, with an
# identical 251/1/1. That was measured once and NOT validated for concurrency
# safety; several of these binaries link and execute programs, and some use a
# container or a port, so they may not tolerate running beside each other. Prove
# that before trusting it.
#
# THE KNOWN-RED ALLOW-LIST is checked in BOTH directions, like every ratchet in
# this repo. An unexpected failure is red, and so is an ALLOWED failure that
# stopped failing: a standing red that quietly goes green must be removed from
# the list in the commit that fixed it, or the list rots into a place failures
# hide. Each entry carries its justification inline.
#
# `--no-fail-fast` is a CORRECTNESS requirement, not a speed knob: without it
# cargo stops at the first failing binary and every one after it silently never
# runs, so ONE stale red hides an unbounded number of others.
#
# Usage: scripts/test-integration.sh [-v|--verbose] [filter]
#   -v          stream cargo's own output and the per-phase timing. Default is
#               quiet: the counts, failures, and the total.
#   filter      a libtest name filter (dev loop)
#
#

echo "NO, don't run, breaks my machine!";
exit 1;

set -euo pipefail

SELF="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SELF/.." && pwd)"
RUST_ROOT="$REPO_ROOT/src/rust"

# ---- the known-red allow-list ------------------------------------------------
# One test name per entry, each with the reason it is allowed to be red. These
# are asserted EXACTLY, in both directions: a name here that stops failing fails
# this leg, and a failure not named here fails it too.
#
# EMPTY, 2026-08-18. Its one entry was `r3_no_file_exceeds_loc_cap`, held open
# by `ck_driver/src/lib.rs` at 1323 lines against a cap of 862. The driver root
# is split (`outcome.rs`, `run_cmd.rs`) and lib.rs is 695, so R3 passes on its
# own and the entry is gone rather than parked. Keep it empty: an entry here
# makes the sweep's summary count tests, not violations, so an allow-listed rule
# reports "1 known-red" whether one file breaks it or five (d991f0e5).
KNOWN_RED=()

verbose=0
say() { [[ "$verbose" == "1" ]] && printf '%s\n' "$*"; return 0; }

while [[ $# -gt 0 ]]; do
    case "$1" in
        -h | --help)
            sed -n '2,/^set -euo/p' "$0" | sed 's/^# \{0,1\}//;$d'
            exit 0
            ;;
        -v | --verbose) verbose=1; shift ;;
        --) shift; break ;;
        -*) echo "test-integration: unknown flag \`$1\`; try -h" >&2; exit 64 ;;
        *) break ;;
    esac
done
filter="${1:-}"

now_ms() { date +%s%3N; }
since() { printf '%d.%03ds' "$(( ($(now_ms) - $1) / 1000 ))" "$(( ($(now_ms) - $1) % 1000 ))"; }
t_run_start=$(now_ms)

# ---- the compiler these tests are OF ----------------------------------------
# shellcheck source=lib/toolchain-guard.sh
source "$REPO_ROOT/scripts/lib/toolchain-guard.sh"
assert_pinned_toolchain "$RUST_ROOT"

# ---- the machine: one mask, shared with every other gate --------------------
# shellcheck source=lib/rotate-cpus.sh
source "$REPO_ROOT/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test-integration"
compute_rotating_mask
workers=12
online=$(echo "$cpu_list" | tr ',' '\n' | grep -c .)
[[ "$online" -lt "$workers" ]] && workers="$online"
say "integration: rotation #${rotation_idx} — excluding physical core ${excluded_core}" \
    "(logical:${excluded_cpus}) — ${workers} threads on: ${cpu_list}"

# `--test-threads` is the SAME 12 as `.cargo/config.toml`'s `[build] jobs`, and
# it is not redundant with the mask: libtest sizes its pool from
# `available_parallelism`, so under a 29-CPU mask it would start 29 threads PER
# BINARY. This leg runs ~57 of them, so without the cap it is exactly the
# synthetic load CLAUDE.md §5 forbids.
LOG="$(mktemp "${TMPDIR:-/tmp}/ck-integration.XXXXXX")"
trap 'rm -f "$LOG"' EXIT

# ---- 1. build ---------------------------------------------------------------
# Split from the run so the timing says which half cost what: these binaries
# each statically link the whole compiler, so a cold build dominates and a warm
# one is nearly free. A build failure is reported here rather than as a
# mysterious absence of test results.
t_phase=$(now_ms)
say "integration: cargo test --workspace --test '*' --no-run"
if [[ "$verbose" == "1" ]]; then
    taskset -c "$cpu_list" cargo test --manifest-path "$RUST_ROOT/Cargo.toml" \
        --workspace --test '*' --no-run 2>&1 | tee -a "$LOG"
    build_rc="${PIPESTATUS[0]}"
else
    build_rc=0
    taskset -c "$cpu_list" cargo test --manifest-path "$RUST_ROOT/Cargo.toml" \
        --workspace --test '*' --no-run >> "$LOG" 2>&1 || build_rc=$?
fi
t_build=$(since "$t_phase")

if [[ "$build_rc" -ne 0 ]]; then
    [[ "$verbose" == "1" ]] || cat "$LOG" >&2
    echo >&2
    echo "FAILED — the integration binaries do not build — $(since "$t_run_start")" >&2
    exit 1
fi

# ---- 2. run -----------------------------------------------------------------
t_phase=$(now_ms)
say "integration: cargo test --workspace --test '*' --no-fail-fast"
if [[ "$verbose" == "1" ]]; then
    taskset -c "$cpu_list" cargo test --manifest-path "$RUST_ROOT/Cargo.toml" \
        --workspace --test '*' --no-fail-fast ${filter:+"$filter"} \
        -- --test-threads="$workers" 2>&1 | tee -a "$LOG" || true
else
    taskset -c "$cpu_list" cargo test --manifest-path "$RUST_ROOT/Cargo.toml" \
        --workspace --test '*' --no-fail-fast ${filter:+"$filter"} \
        -- --test-threads="$workers" >> "$LOG" 2>&1 || true
fi
t_test=$(since "$t_phase")

# ---- 3. reconcile the failures against the allow-list -----------------------
# Counted from cargo's own `test result:` lines rather than from its exit code,
# so the summary states what RAN. The VERDICT comes from the failure NAMES, not
# from the count: one allowed red and one new red are the same number and
# opposite answers.
counts="$(awk '/^test result:/ { p += $4; f += $6; i += $8 }
               END { printf "%d %d %d", p, f, i }' "$LOG")"
read -r passed failed ignored <<< "$counts"

mapfile -t observed < <(awk '/^test .* \.\.\. FAILED$/ { print $2 }' "$LOG" | sort -u)
# Guarded: `printf '%s\n'` with no arguments still emits ONE newline, so an
# unguarded mapfile over an empty KNOWN_RED yields a single empty element — a
# phantom entry that counts as "1 known-red" and is then reported as recovered.
allowed=()
if [[ ${#KNOWN_RED[@]} -gt 0 ]]; then
    mapfile -t allowed < <(printf '%s\n' "${KNOWN_RED[@]}" | sort -u)
fi

unexpected=()
for name in "${observed[@]}"; do
    printf '%s\n' "${allowed[@]}" | grep -qxF "$name" || unexpected+=("$name")
done
recovered=()
for name in "${allowed[@]}"; do
    printf '%s\n' "${observed[@]}" | grep -qxF "$name" || recovered+=("$name")
done

total="$(since "$t_run_start")"
say "$(printf 'timing: build %s · test %s' "$t_build" "$t_test")"

rc=0
if [[ ${#unexpected[@]} -gt 0 ]]; then
    [[ "$verbose" == "1" ]] || cat "$LOG" >&2
    echo >&2
    printf 'FAILED — %d test(s) failed that are not on the known-red allow-list:\n' "${#unexpected[@]}" >&2
    printf '  - %s\n' "${unexpected[@]}" >&2
    rc=1
fi
if [[ ${#recovered[@]} -gt 0 ]]; then
    echo >&2
    printf 'FAILED — %d known-red entr(y/ies) now PASS. A ratchet that is not tightened\n' "${#recovered[@]}" >&2
    printf 'is a ceiling: delete these from KNOWN_RED in the same commit as the fix.\n' >&2
    printf '  - %s\n' "${recovered[@]}" >&2
    rc=1
fi

if [[ "$rc" -eq 0 ]]; then
    echo "ALL GREEN ($passed passed, ${#allowed[@]} known-red, $ignored ignored) — $total"
    exit 0
fi
echo >&2
echo "FAILED — $failed failed, $passed passed, $ignored ignored — $total" >&2
exit 1

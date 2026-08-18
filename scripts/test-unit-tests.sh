#!/usr/bin/env bash
# THE unit-test gate — every `#[cfg(test)]` module inside the crates, plus the
# doctests, and NOTHING else.
#
# WHAT THIS LEG IS FOR
#   These are the tests that legitimately live in Rust: they exercise Rust
#   internals (a parser's recovery path, a table builder, an ELF reader) through
#   Rust APIs, and they are supposed to die the day Rust dies (Law 5). Sixteen
#   crates carry them.
#
# WHAT IT DELIBERATELY DOES NOT RUN
#   `crates/*/tests/*.rs` — the 44 integration binaries in `ck_driver` and the
#   13 elsewhere. Those are ORACLES about the language, not about Rust: the
#   corpus run gate, the capability matrix, the sizes pins. Each is getting its
#   own script (`test-corpus-test-run.sh`, `test-capability.sh`, …) so it can be
#   pointed at `ckc.ck` too, and running them here would mean each of the 57
#   binaries statically links the whole compiler before a single unit test runs.
#   `--lib` is what makes this leg the fast one.
#
#   `--bins` is also excluded, for the same reason and with less to lose: the
#   one bin (`ckc`) is a seven-line `main` with no tests, so building it here
#   would be a link of the entire compiler to run nothing.
#
# DOCTESTS ARE PART OF IT. A bare ``` fence in a doc comment is a Rust doctest,
# and the suite this leg replaces ran them (a plain `cargo test` does). They
# need their own invocation because cargo refuses `--doc` beside any other
# target selector, so this is two runs and two counts, not one.
#
# `--no-fail-fast` is a CORRECTNESS requirement, not a speed knob: without it
# cargo stops at the first failing test binary and every crate after it silently
# never runs, so ONE stale red hides an unbounded number of others.
#
# Usage: scripts/test-unit-tests.sh [-v|--verbose] [filter]
#   -v          stream cargo's own output and the per-phase timing. Default is
#               quiet: the counts, failures, and the total.
#   filter      a libtest name filter, passed to both runs (dev loop)

set -euo pipefail

SELF="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SELF/.." && pwd)"
RUST_ROOT="$REPO_ROOT/src/rust"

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
        -*) echo "test-unit-tests: unknown flag \`$1\`; try -h" >&2; exit 64 ;;
        *) break ;;
    esac
done
filter="${1:-}"

now_ms() { date +%s%3N; }
since() { printf '%d.%03ds' "$(( ($(now_ms) - $1) / 1000 ))" "$(( ($(now_ms) - $1) % 1000 ))"; }
t_run_start=$(now_ms)

# ---- the compiler these tests are OF ----------------------------------------
# A pin in a file is not a guarantee: `RUSTUP_TOOLCHAIN` silently overrides
# `rust-toolchain.toml`, and on this machine it once did — the gates kept
# running on a rustc whose `Vec::into_iter` drop glue miscompiles. Checked
# before anything is built, because a green run on the wrong compiler proves
# nothing.
# shellcheck source=lib/toolchain-guard.sh
source "$REPO_ROOT/scripts/lib/toolchain-guard.sh"
assert_pinned_toolchain "$RUST_ROOT"

# ---- the machine: one mask, shared with every other gate --------------------
# shellcheck source=lib/rotate-cpus.sh
source "$REPO_ROOT/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "test-unit-tests"
compute_rotating_mask
workers=12
online=$(echo "$cpu_list" | tr ',' '\n' | grep -c .)
[[ "$online" -lt "$workers" ]] && workers="$online"
say "unit-tests: rotation #${rotation_idx} — excluding physical core ${excluded_core}" \
    "(logical:${excluded_cpus}) — ${workers} threads on: ${cpu_list}"

# `--test-threads` is the SAME 12 as `.cargo/config.toml`'s `[build] jobs`, and
# it is not redundant with the mask: libtest sizes its pool from
# `available_parallelism`, so under a 29-CPU mask it would start 29 threads per
# test binary. One number, one policy — the cap is what keeps a gate
# distinguishable from the synthetic load CLAUDE.md §5 forbids.
LOG="$(mktemp "${TMPDIR:-/tmp}/ck-unit-tests.XXXXXX")"
trap 'rm -f "$LOG"' EXIT

run_cargo() { # $1 = phase label, $2... = cargo args
    local label="$1"
    shift
    say "unit-tests: cargo test $*"
    if [[ "$verbose" == "1" ]]; then
        taskset -c "$cpu_list" cargo test --manifest-path "$RUST_ROOT/Cargo.toml" \
            "$@" --no-fail-fast ${filter:+"$filter"} -- --test-threads="$workers" \
            2>&1 | tee -a "$LOG"
        return "${PIPESTATUS[0]}"
    fi
    taskset -c "$cpu_list" cargo test --manifest-path "$RUST_ROOT/Cargo.toml" \
        "$@" --no-fail-fast ${filter:+"$filter"} -- --test-threads="$workers" \
        >> "$LOG" 2>&1
}

# ---- 1. the crates' own unit tests ------------------------------------------
t_phase=$(now_ms)
lib_rc=0
run_cargo lib --workspace --lib || lib_rc=$?
t_lib=$(since "$t_phase")

# ---- 2. the doctests --------------------------------------------------------
t_phase=$(now_ms)
doc_rc=0
run_cargo doc --workspace --doc || doc_rc=$?
t_doc=$(since "$t_phase")

# ---- 3. one report ----------------------------------------------------------
# Counted from cargo's own `test result:` lines rather than from its exit code,
# so the summary states what RAN. `--no-fail-fast` means several binaries can
# fail, and their totals all belong in the count.
counts="$(awk '/^test result:/ { p += $4; f += $6; i += $8 }
               END { printf "%d %d %d", p, f, i }' "$LOG")"
read -r passed failed ignored <<< "$counts"
total="$(since "$t_run_start")"

say "$(printf 'timing: lib %s · doctests %s' "$t_lib" "$t_doc")"

if [[ "$lib_rc" -eq 0 && "$doc_rc" -eq 0 ]]; then
    echo "ALL GREEN ($passed passed, $ignored ignored) — $total"
    exit 0
fi

# A red run prints cargo's whole log: the failure detail IS the report, and
# summarizing it here would mean re-rendering panics cargo already rendered.
if [[ "$verbose" != "1" ]]; then
    cat "$LOG" >&2
fi
echo >&2
echo "FAILED — $failed failed, $passed passed, $ignored ignored — $total" >&2
exit 1

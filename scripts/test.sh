#!/usr/bin/env bash
# THE gate — the leg scripts, in sequence, one report.
#
# Each leg is a real script you can run on its own; this file only sequences
# them and adds up what they said. It owns no test logic of its own, because a
# unifier that also tests things becomes the place assertions go to hide.
#
#     scripts/test-unit-tests.sh        the crates' `#[cfg(test)]` + doctests
#     scripts/test-corpus-test-run.sh   106 apps: one build, one container, one exec
#     scripts/test-capability.sh        475 capability cells, no container
#     scripts/test-docs.sh              the book's DELIVERED claims, reconciled
#     scripts/test-stdlib.sh            the stdlib oracle type-checks clean
#
# EVERY LEG RUNS, ALWAYS. A gate that stops at the first red reports "1 failure"
# when the truth is three, and which red you see depends on the order they were
# listed in. That is not a gate. This runs all of them and reports all of them —
# the same reason `--no-fail-fast` is a correctness requirement inside a leg.
#
# THE ROTATION IS EACH LEG'S OWN. Every leg computes the shared rotating CPU
# mask itself (`scripts/lib/rotate-cpus.sh`) and refuses if the degraded core is
# back online, so there is nothing left for a wrapper to do — which is why
# `test-rotate.sh` and `rotate-exec.sh` are gone and this script is invoked
# directly.
#
# WHAT THIS GATE DOES NOT COVER YET is printed on every run, green or red. The
# leg scripts are replacing 57 Rust integration binaries one at a time, and
# until the last one lands a green here is a green over PART of the tree. A gate
# that lets that go unsaid is teaching its reader to over-read it (Law 3).
#
# `scripts/test-integration.sh` sweeps exactly that remainder. It is NOT a leg
# and is not run from here (owner, 2026-08-18): it costs ~37s against 0.7-5s for
# every leg, because those 57 binaries each statically link the whole compiler
# and cargo runs them one at a time. Run it by hand before landing a slice —
# during the effect-row slice it was the only thing that saw nine reds these
# four legs called green.
#
# Usage: scripts/test.sh [-v|--verbose] [leg ...]
#   -v          hand `--verbose` to every leg
#   leg ...     run only these legs, by name: unit | corpus | capability | docs | stdlib

set -euo pipefail

SELF="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

# name | script | what it proves
LEG_NAMES=(unit corpus capability docs stdlib)
declare -A LEG_SCRIPT=(
    [unit]="$SELF/test-unit-tests.sh"
    [corpus]="$SELF/test-corpus-test-run.sh"
    [capability]="$SELF/test-capability.sh"
    [docs]="$SELF/test-docs.sh"
    [stdlib]="$SELF/test-stdlib.sh"
)
declare -A LEG_WHAT=(
    [unit]="the crates' unit tests + doctests"
    [corpus]="tests/corpus_test_run — compile, run, reconcile"
    [capability]="tests/capability — the capability matrix"
    [docs]="docs/ — every DELIVERED claim in the book"
    [stdlib]="tests/corpus/stdlib — the oracle type-checks clean"
)

# The oracles still living inside `cargo test`'s integration binaries, with no
# leg script yet. Named individually rather than counted, because "and some
# others" is how a coverage hole becomes permanent. Delete a line the day its
# leg lands — that is the only way this list stays true.
PENDING=(
    "conformance.rs      — 312 .cktest fixtures (tests/lex, parser, resolve, types)"
    "corpus.rs           — 233 apps compile-checked + their trap.md reconciled"
    "sizes_pin.rs        — the sizes pins, byte for byte"
    "frame_reconcile.rs  — the frame-layout pins"
    "grammar_stage1/structure.rs, architecture/, unbounded_inventory.rs, door,"
    "and ~30 behaviour gates under crates/ck_driver/tests/"
)

verbose=()
legs=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        -h | --help)
            sed -n '2,/^set -euo/p' "$0" | sed 's/^# \{0,1\}//;$d'
            exit 0
            ;;
        -v | --verbose) verbose=(--verbose); shift ;;
        --) shift; break ;;
        -*) echo "test: unknown flag \`$1\`; try -h" >&2; exit 64 ;;
        *) break ;;
    esac
done
for name in "$@"; do
    [[ -n "${LEG_SCRIPT[$name]:-}" ]] || {
        echo "test: no leg \`$name\` — one of: ${LEG_NAMES[*]}" >&2
        exit 64
    }
    legs+=("$name")
done
[[ ${#legs[@]} -gt 0 ]] || legs=("${LEG_NAMES[@]}")

now_ms() { date +%s%3N; }
since() { printf '%d.%03ds' "$(( ($(now_ms) - $1) / 1000 ))" "$(( ($(now_ms) - $1) % 1000 ))"; }
t_run_start=$(now_ms)

declare -A took=() verdict=()
failed=0
for name in "${legs[@]}"; do
    printf '\n=== %s — %s\n' "$name" "${LEG_WHAT[$name]}"
    t_leg=$(now_ms)
    if "${LEG_SCRIPT[$name]}" "${verbose[@]}"; then
        verdict[$name]=GREEN
    else
        verdict[$name]=RED
        failed=$((failed + 1))
    fi
    took[$name]=$(since "$t_leg")
done

printf '\n===============================================================\n'
for name in "${legs[@]}"; do
    printf '%-6s %-12s %8s   %s\n' "${verdict[$name]}" "$name" "${took[$name]}" "${LEG_WHAT[$name]}"
done
printf '%s in %s\n' "$( ((failed == 0)) && echo "ALL GREEN — ${#legs[@]} legs" || echo "RED — $failed of ${#legs[@]} legs")" \
    "$(since "$t_run_start")"

printf '\nNOT COVERED BY THIS GATE YET — sweep with scripts/test-integration.sh:\n'
printf '  %s\n' "${PENDING[@]}"

exit $((failed > 0))

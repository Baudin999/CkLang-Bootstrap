#!/usr/bin/env bash
# THE stdlib gate — the oracle every app compiles against type-checks clean.
#
# SHAPE
#   One compiler build. No container. One check.
#
#     1. `cargo build -p ckc --profile bootstrap`       — once, optimized
#     2. `ckc check tests/corpus/stdlib` as its own app — zero diagnostics
#
# WHY A LEG AND NOT A CELL. A cell is an app, and an app's check keeps only the
# diagnostics that land in app-owned files: the stdlib answers to its own
# `trap.md`, not to the app (`ck_driver::load::closure_load`). So no cell can
# see a type error inside `List.ck`, and one sat there, silent, while every
# cell stayed green: impl-method parameters that lifted to `Unknown` hid bodies
# reading fields that do not exist. Checking the stdlib AS the app is the one
# view in which its own diagnostics are the app's.
#
# ZERO, not a ratchet. The stdlib is the reference the book and every cell are
# measured against; an error in it is a claim the oracle makes and cannot keep.
#
# Usage: scripts/test-stdlib.sh [-v|--verbose]
set -euo pipefail

SELF="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SELF/.." && pwd)"
CKC="$REPO_ROOT/src/rust/target/bootstrap/ckc"
STDLIB="$REPO_ROOT/tests/corpus/stdlib"

verbose=0
for a in "$@"; do case "$a" in -v|--verbose) verbose=1 ;; esac; done
say() { ((verbose)) && echo "$@"; return 0; }

# shellcheck source=lib/rotate-cpus.sh
. "$REPO_ROOT/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "stdlib" || exit $?
compute_rotating_mask   # sets cpu_list

say "stdlib: cargo build -p ckc --profile bootstrap"
taskset -c "$cpu_list" cargo build --manifest-path "$REPO_ROOT/src/rust/Cargo.toml" \
    -p ckc --profile bootstrap >/dev/null 2>&1 || {
    echo "stdlib: the compiler did not build; the stdlib cannot be checked against it" >&2
    exit 1
}
[ -x "$CKC" ] || { echo "stdlib: no compiler at $CKC after build" >&2; exit 1; }

say "stdlib: ckc check $STDLIB"
out="$(taskset -c "$cpu_list" "$CKC" check "$STDLIB" --stdlib "$STDLIB" 2>&1)" || true
if grep -q '^error\[' <<<"$out" || ! grep -q ' is clean$' <<<"$out"; then
    printf '%s\n' "$out" >&2
    echo "stdlib: RED — tests/corpus/stdlib does not type-check clean" >&2
    exit 1
fi
echo "stdlib: tests/corpus/stdlib type-checks clean"

#!/usr/bin/env bash
# THE docs gate — every DELIVERED claim in `docs/` reconciled against what the
# compiler actually does with it.
#
# SHAPE
#   One compiler build. No container. N fixtures across the rotating CPU mask.
#
#     1. `cargo build -p ckc --profile bootstrap`   — once, optimized
#     2. `docs/verify.sh`                           — the fixtures, reconciled
#
# WHY A LEG AND NOT A SCRIPT SOMEONE RUNS. `docs/` is prose, and prose does not
# notice when it stops being true — which is precisely why this repo deleted its
# `docs/` once already (CLAUDE.md §6). A book is admissible here only while a
# machine reads it on every gate run; the moment this leg is skippable, the book
# is back to being a set of remembered claims.
#
# STRICT IN BOTH DIRECTIONS, like the capability matrix. A fixture that pins a
# DESIGNED gap (`docs/examples/for_does_not_lower`) fails when that gap CLOSES —
# because the chapter documenting the gap is then wrong, and must be edited in
# the same commit. A book that only failed on regressions would quietly
# accumulate obsolete "not supported yet" paragraphs.
#
# Usage: scripts/test-docs.sh [-v|--verbose]
set -euo pipefail

SELF="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SELF/.." && pwd)"
CKC="$REPO_ROOT/src/rust/target/bootstrap/ckc"

verbose=0
for a in "$@"; do case "$a" in -v|--verbose) verbose=1 ;; esac; done
say() { ((verbose)) && echo "$@"; return 0; }

# The rotation is this leg's own — every leg computes the shared mask itself and
# refuses if the degraded core is back online, so there is no wrapper to forget.
# shellcheck source=lib/rotate-cpus.sh
. "$REPO_ROOT/scripts/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "docs" || exit $?
compute_rotating_mask   # sets cpu_list

say "docs: cargo build -p ckc --profile bootstrap"
taskset -c "$cpu_list" cargo build --manifest-path "$REPO_ROOT/src/rust/Cargo.toml" \
    -p ckc --profile bootstrap ${verbose:+} >/dev/null 2>&1 || {
    echo "docs: the compiler did not build; the book cannot be checked against it" >&2
    exit 1
}
[ -x "$CKC" ] || { echo "docs: no compiler at $CKC after build" >&2; exit 1; }

CKC="$CKC" exec "$REPO_ROOT/docs/verify.sh"

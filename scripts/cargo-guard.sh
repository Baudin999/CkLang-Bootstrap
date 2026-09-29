#!/usr/bin/env bash
# Run cargo on the E-cores only, one build at a time, niced.
#
#   scripts/cargo-guard.sh build --profile bootstrap -p ckc
#   scripts/cargo-guard.sh test -p ck_types
#
# Why. This machine's i9-14900KS has already lost a P-core pair (CPUs 8 and 9)
# to 13th/14th-gen voltage degradation, which sustained high-voltage load on
# the P-cores (0-15) causes. The E-cores (16-31) run on a lower rail and are
# not the part that fails. The user's cpu-guard hook blocks any unpinned cargo
# call and names this script as the way through (cpu_broken.md).
#
# The lock serializes against every other agent building on this host, in
# this repo or the sibling one; the hook's out-of-repo fallback takes the same
# lock, so the two never build at once.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"

# shellcheck source=lib/rotate-cpus.sh
. "$here/lib/rotate-cpus.sh"
refuse_if_bad_cpus_online "cargo-guard"

cd "$root/src/rust"
# Inside a gate leg the lock is already held by this process tree
# (`take_build_lock`); taking it again would wait on itself.
if [[ -n "${CK_BUILD_LOCK_HELD:-}" ]]; then
    exec nice -n 19 taskset -c 16-31 cargo "$@"
fi
exec flock "$BUILD_LOCK" nice -n 19 taskset -c 16-31 cargo "$@"

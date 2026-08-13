#!/usr/bin/env bash
# Run the full gate (`scripts/test.sh`) pinned to a rotating CPU subset, so
# the gate doubles as a hardware canary.
#
# Why this exists (see cpu_broken.md): this machine's i9-14900KS lost physical
# core 16 (logical CPUs 8/9) to Vmin Shift Instability — a degradation that is
# PROGRESSIVE and can visit other cores. A gate that always runs on the same
# cores hides a newly-degrading core inside "random" flakes. This wrapper:
#
#   1. refuses to run if the known-bad core is back online (post-reboot trap);
#   2. excludes ONE additional healthy physical core per run, round-robin, so
#      successive gates exercise rotating subsets at nearly full speed;
#   3. prints exactly which logical CPUs the run used, so a failure names its
#      suspects — if failures cluster on runs that INCLUDE a particular core
#      (i.e. vanish on the rotation that excludes it), that core is the next
#      cpu_broken.md candidate.
#
# Usage: scripts/test-rotate.sh [--dry-run] [test.sh args...]
# Rotation state: /tmp/ck-test-rotate.idx (flock-guarded; resets on reboot —
# harmless, rotation has no required order).

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"

# The refusal, the topology walk, and the rotating mask are shared with
# scripts/rotate-exec.sh (agent builds/probes) via the lib — one index, one
# rotation, zero drift.
# shellcheck source=lib/rotate-cpus.sh
source "$REPO_ROOT/scripts/lib/rotate-cpus.sh"

refuse_if_bad_cpus_online "test-rotate"
compute_rotating_mask
idx="$rotation_idx"

echo "test-rotate: rotation #${idx} — excluding physical core ${excluded_core}" \
     "(logical:${excluded_cpus}) — running on: ${cpu_list}"

if [[ "${1:-}" == "--dry-run" ]]; then
    echo "test-rotate: dry run — not invoking test.sh"
    exit 0
fi

if CK_VIA_TEST_ROTATE=1 taskset -c "$cpu_list" "$REPO_ROOT/scripts/test.sh" "$@"; then
    echo "test-rotate: GREEN on rotation #${idx} (excluded core ${excluded_core})"
else
    rc=$?
    echo "test-rotate: RED (exit $rc) on rotation #${idx}." >&2
    echo "  This run INCLUDED every physical core except ${excluded_core}." >&2
    echo "  If reruns go green only on rotations excluding some core C," >&2
    echo "  suspect C — see cpu_broken.md for the forensics recipe" >&2
    echo "  (coredumpctl list; journalctl -k | grep 'ip \\S*')." >&2
    exit "$rc"
fi

#!/usr/bin/env bash
# Run ANY command pinned to the rotating CPU subset the gate already uses —
# same shared index, same bad-core refusal, same canary property. This is how
# agent builds, probes, and every other sustained workload stop parking the
# machine's serial phases on the kernel's one favourite core (cpu_broken.md;
# the rationale lives in scripts/lib/rotate-cpus.sh).
#
# Usage: scripts/rotate-exec.sh [--serial] <command> [args...]
#
#   default  — WIDE mask: every online CPU except the rotating core. Right for
#              parallel work (cargo build/test): the pool spreads, the canary
#              rotates.
#   --serial — NARROW mask: pinned ONTO the rotating core only. Right for
#              single-threaded work (a probe loop, one ckc child, gdb): the
#              kernel's preferred-core ranking otherwise parks every such
#              phase on its one favourite core (the observed "C10 at 80%");
#              pinning to the rotation target makes the hot core actually
#              round-robin across ALL healthy cores, P and E alike — which is
#              the point: spread the wear, spare the P-cores.
#
# The wrapper is location-independent: it resolves its lib relative to itself,
# so worktrees created before it existed can call the main checkout's copy by
# absolute path.

set -euo pipefail

serial=0
if [[ "${1:-}" == "--serial" ]]; then
    serial=1
    shift
fi

if [[ $# -eq 0 ]]; then
    echo "rotate-exec: usage: rotate-exec.sh [--serial] <command> [args...]" >&2
    exit 64 # EX_USAGE
fi

# shellcheck source=lib/rotate-cpus.sh
source "$(dirname "$(readlink -f "$0")")/lib/rotate-cpus.sh"

refuse_if_bad_cpus_online "rotate-exec"
compute_rotating_mask

if [[ "$serial" == "1" ]]; then
    # Pin ONTO the rotation core (its logical siblings), not the complement.
    cpu_list="$(echo "${excluded_cpus}" | tr -s ' ' ',' | sed 's/^,//;s/,$//')"
    echo "rotate-exec: rotation #${rotation_idx} — SERIAL, pinned to physical core ${excluded_core}" \
         "(logical:${excluded_cpus})" >&2
else
    echo "rotate-exec: rotation #${rotation_idx} — excluding physical core ${excluded_core}" \
         "(logical:${excluded_cpus}) — running on: ${cpu_list}" >&2
fi

exec taskset -c "$cpu_list" "$@"

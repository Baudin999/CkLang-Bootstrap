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

# The known-degraded logical CPUs — the one sanctioned hardcode, documented in
# cpu_broken.md. Delete this block together with that file after the RMA.
BAD_CPUS=(8 9)
for c in "${BAD_CPUS[@]}"; do
    online_f="/sys/devices/system/cpu/cpu${c}/online"
    if [[ -f "$online_f" ]] && [[ "$(cat "$online_f")" != "0" ]]; then
        echo "test-rotate: REFUSING — known-degraded logical CPU ${c} is ONLINE." >&2
        echo "  A reboot restored it. Re-offline before trusting any gate:" >&2
        echo "  echo 0 | sudo tee /sys/devices/system/cpu/cpu8/online /sys/devices/system/cpu/cpu9/online" >&2
        echo "  (see cpu_broken.md)" >&2
        exit 78 # EX_CONFIG
    fi
done

# Group the ONLINE logical CPUs by physical core (topology from sysfs, never
# hardcoded — survives the RMA and any BIOS change).
declare -A core_cpus=()
for path in /sys/devices/system/cpu/cpu[0-9]*; do
    cpu="${path##*/cpu}"
    online_f="$path/online"
    [[ -f "$online_f" && "$(cat "$online_f")" == "0" ]] && continue
    core_id="$(cat "$path/topology/core_id" 2>/dev/null)" || continue
    core_cpus[$core_id]+=" $cpu"
done
mapfile -t cores < <(printf '%s\n' "${!core_cpus[@]}" | sort -n)

# Round-robin index over the online physical cores, flock-guarded so
# concurrent agents advance it without racing.
STATE=/tmp/ck-test-rotate.idx
idx="$(
    flock /tmp/ck-test-rotate.lock -c "
        i=\$(cat $STATE 2>/dev/null || echo 0)
        echo \$(( (i + 1) % ${#cores[@]} )) > $STATE
        echo \$i
    "
)"
excluded_core="${cores[$(( idx % ${#cores[@]} ))]}"

# Build the CPU list = all online CPUs minus the excluded core's siblings.
cpus=()
for core in "${cores[@]}"; do
    [[ "$core" == "$excluded_core" ]] && continue
    for cpu in ${core_cpus[$core]}; do cpus+=("$cpu"); done
done
IFS=, cpu_list="${cpus[*]}"; unset IFS

echo "test-rotate: rotation #${idx} — excluding physical core ${excluded_core}" \
     "(logical:${core_cpus[$excluded_core]}) — running on: ${cpu_list}"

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

# Rotating-CPU-mask logic, sourced by every gate leg (scripts/test-*.sh).
#
# It used to be sourced by two wrappers instead — test-rotate.sh, which pinned
# the gate, and rotate-exec.sh, which lent the same mask to any other command.
# Both are deleted: a wrapper you have to remember to invoke is a gate you can
# run without, so each leg now computes the mask itself.
#
# Why this exists (see cpu_broken.md): this machine's i9-14900KS lost physical
# core 16 (logical CPUs 8/9) to Vmin Shift Instability, a degradation that is
# PROGRESSIVE and load-correlated. Two consequences:
#
#   1. the known-bad CPUs must never run gated work (refusal, not avoidance);
#   2. sustained load must not always land on the same healthy core. The
#      kernel's preferred-core ranking (ITMT) parks every single-threaded
#      phase on its one favourite core, so an unpinned serial workload heats
#      that core ~always — observed 2026-08-13 as "C10 busy 80% of the time".
#      Excluding one physical core per invocation, round-robin over a SHARED
#      index, both spreads the wear (the favourite is periodically masked
#      out, forcing the next-ranked core to take the serial load) and keeps
#      the hardware-canary property: failures that cluster on rotations
#      INCLUDING a given core name that core as the next cpu_broken.md
#      candidate.
#
# The index lives in /tmp/ck-test-rotate.idx (flock-guarded, shared by every
# caller — the legs advance one rotation between them; resets on reboot,
# harmless). Sourcing this file defines functions only; callers run:
#
#     refuse_if_bad_cpus_online <label>
#     compute_rotating_mask            # sets: cpu_list, excluded_core,
#                                      #       excluded_cpus, rotation_idx

# The known-degraded logical CPUs — the one sanctioned hardcode, documented in
# cpu_broken.md. Delete this block together with that file after the RMA.
ROTATE_BAD_CPUS=(8 9)

ROTATE_STATE=/tmp/ck-test-rotate.idx
ROTATE_LOCK=/tmp/ck-test-rotate.lock

refuse_if_bad_cpus_online() {
    local label="$1" c online_f
    for c in "${ROTATE_BAD_CPUS[@]}"; do
        online_f="/sys/devices/system/cpu/cpu${c}/online"
        if [[ -f "$online_f" ]] && [[ "$(cat "$online_f")" != "0" ]]; then
            echo "${label}: REFUSING — known-degraded logical CPU ${c} is ONLINE." >&2
            echo "  A reboot restored it. Re-offline before trusting any run:" >&2
            echo "  echo 0 | sudo tee /sys/devices/system/cpu/cpu8/online /sys/devices/system/cpu/cpu9/online" >&2
            echo "  (see cpu_broken.md)" >&2
            return 78 # EX_CONFIG
        fi
    done
}

compute_rotating_mask() {
    # Group the ONLINE logical CPUs by physical core (topology from sysfs,
    # never hardcoded — survives the RMA and any BIOS change).
    local path cpu online_f core_id
    declare -gA _rotate_core_cpus=()
    for path in /sys/devices/system/cpu/cpu[0-9]*; do
        cpu="${path##*/cpu}"
        online_f="$path/online"
        [[ -f "$online_f" && "$(cat "$online_f")" == "0" ]] && continue
        core_id="$(cat "$path/topology/core_id" 2>/dev/null)" || continue
        _rotate_core_cpus[$core_id]+=" $cpu"
    done
    local cores
    mapfile -t cores < <(printf '%s\n' "${!_rotate_core_cpus[@]}" | sort -n)

    # Round-robin index over the online physical cores, flock-guarded so
    # concurrent callers advance it without racing.
    rotation_idx="$(
        flock "$ROTATE_LOCK" -c "
            i=\$(cat $ROTATE_STATE 2>/dev/null || echo 0)
            echo \$(( (i + 1) % ${#cores[@]} )) > $ROTATE_STATE
            echo \$i
        "
    )"
    excluded_core="${cores[$(( rotation_idx % ${#cores[@]} ))]}"
    excluded_cpus="${_rotate_core_cpus[$excluded_core]}"

    # The CPU list = all online CPUs minus the excluded core's siblings.
    local core cpus=()
    for core in "${cores[@]}"; do
        [[ "$core" == "$excluded_core" ]] && continue
        for cpu in ${_rotate_core_cpus[$core]}; do cpus+=("$cpu"); done
    done
    local IFS=,
    cpu_list="${cpus[*]}"
}

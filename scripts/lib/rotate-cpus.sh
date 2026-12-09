# Rotating-CPU-mask logic, sourced by the gate (scripts/test.sh) and by
# scripts/dotnet-guard.sh.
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
#   3. E-cores only (owner, 2026-09-29). The degradation is driven by
#      sustained high-voltage load on the P-cores; the E-cores run on a lower
#      rail and are not the part that fails. So the mask is drawn from the
#      kernel's E-core list (`/sys/devices/cpu_atom/cpus`), the process is
#      niced, and it takes the machine-wide build lock, so a
#      gate and any other agent's build never run at once. Rotation (2) now
#      spreads the wear across the E-cores.
#
# The index lives in /tmp/ck-test-rotate.idx (flock-guarded, shared by every
# caller — each caller advances it by one rotation; resets on reboot,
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
ROTATE_ECORES=/sys/devices/cpu_atom/cpus
# The one build lock for the whole machine. Every repo and agent on this host
# takes it under this name, so the name stays though cargo is gone from here.
BUILD_LOCK="/run/user/$(id -u)/cargo-guard.lock"
# The user's switch ~/TEMP/cpu-guard-off.sh creates this marker to lift the
# build lock until midnight.
BUILD_LOCK_OFF="/run/user/$(id -u)/build-lock.off"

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

# The E-cores, expanded from the kernel's range list ("16-31"), one per line.
ecore_cpus() {
    local part lo hi
    [[ -r "$ROTATE_ECORES" ]] || {
        echo "rotate-cpus: REFUSING — no E-core list at $ROTATE_ECORES; gated work runs on E-cores only" >&2
        return 78 # EX_CONFIG
    }
    local IFS=,
    for part in $(cat "$ROTATE_ECORES"); do
        lo="${part%-*}"; hi="${part#*-}"
        seq "$lo" "$hi"
    done
}

# Nice this process and take the build lock, once per process tree: a leg
# that runs a nested gate would otherwise wait on its own lock.
take_build_lock() {
    renice -n 19 -p $$ >/dev/null
    [[ -n "${CK_BUILD_LOCK_HELD:-}" ]] && return 0
    [[ -e "$BUILD_LOCK_OFF" ]] && return 0
    exec {_ck_build_lock_fd}>"$BUILD_LOCK"
    flock "$_ck_build_lock_fd"
    export CK_BUILD_LOCK_HELD=1
}

compute_rotating_mask() {
    # Group the ONLINE E-cores by physical core (topology from sysfs, never
    # hardcoded — survives the RMA and any BIOS change).
    local path cpu online_f core_id ecores
    ecores=" $(ecore_cpus | tr '\n' ' ')" || return $?
    declare -gA _rotate_core_cpus=()
    for path in /sys/devices/system/cpu/cpu[0-9]*; do
        cpu="${path##*/cpu}"
        [[ "$ecores" == *" $cpu "* ]] || continue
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
    take_build_lock
}

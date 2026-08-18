# cpu_broken.md — the degraded core, the evidence, and the RMA

> Machine record (owner + orchestrator, 2026-08-13). This file exists so the
> defect, its workaround state, and the RMA path survive context loss. Delete
> this file when the replaced CPU is installed and verified.

## The defect

**CPU:** Intel Core i9-14900KS (Raptor Lake Refresh) — the family covered by
Intel's documented **Vmin Shift Instability**.

**Failing part:** physical **P-core `core_id 16`** = logical CPUs **8 and 9**
(hyperthread siblings, confirmed via `thread_siblings_list`). It
intermittently mis-executes control transfers: `ret` pops a *stack address*
as the return target.

**Microcode:** `0x137` (≥ Intel's `0x12B` mitigation) — this halts *further*
degradation but does **not** repair an already-degraded part.

## The evidence (harvested 2026-08-13, 4 boots / 4 days of kernel logs)

- **79 of 79 impossible-IP faults** (ip = 0, 1, 2, 0x10, or a stack address —
  no valid mapping) landed on core 16: 63 on CPU 8, 16 on CPU 9.
- Control group: 82 legitimate faults (deliberate corpus trap fixtures)
  spread over 20 cores; core 16 received ~18% — its normal scheduling share.
- `P(79/79 on one core | 18% share) ≈ 1e-59`. A software bug cannot select a
  physical core.
- gdb on a fresh `ckc` core dump: `rip = 0x7fff9ab73af8`,
  `rsp = 0x7fff9ab73a10` — a `ret` jumped INTO the stack, real frames intact
  below. Four separate faults show `ip == sp + 0xE8` exactly. Kernel
  page-fault error codes carry the RSVD bit.
- `unsafe_code = "forbid"` is workspace-wide: safe Rust cannot corrupt a
  return address.

**What it looked like before diagnosis:** SIGSEGVs of test-harness processes
(capability ×2, corpus, a resident_equivalence child), gate exit 101 on the
first full run after a rebuild (most CPU work = most exposure), and
"container contention" exit −1s — which were actually signal-killed `ckc`
children rendered as numbers by `unwrap_or(-1)` (repo defect since fixed:
`ck_driver/tests/common/mod.rs::exit_code` panics naming the signal).
On Windows, expect the same core to cause random app crashes /
`WHEA_UNCORRECTABLE_ERROR`.

## Remediation state

| step | status |
|---|---|
| Linux runtime offline (`echo 0 > /sys/.../cpu{8,9}/online`) | **DONE** 2026-08-13 — verified `online = 0-7,10-31`, 30 CPUs |
| Boot persistence (systemd oneshot unit) | unit at `scripts/offline-core16.service` — install: `sudo cp scripts/offline-core16.service /etc/systemd/system/ && sudo systemctl daemon-reload && sudo systemctl enable --now offline-core16` |
| BIOS per-core disable (covers Windows dual-boot too) | **PENDING owner** — Linux `core_id 16` ≈ the 5th P-core in BIOS order (P-Core 4 zero-based / 5 one-based). Verify after: `lscpu -e` shows no `core_id 16` at all |
| **RMA** | **PENDING owner** — the real fix; 13th/14th-gen desktop parts carry Intel's extended 5-year warranty for this exact defect |
| BIOS on Intel Default Settings | worth checking while in the BIOS |

## The canary rotation

Every gate leg (`scripts/test-*.sh`) applies `scripts/lib/rotate-cpus.sh`
directly — each REFUSES to run if the degraded
core is back online (the post-reboot trap), excludes one additional healthy
physical core per run round-robin (topology read live from sysfs), and
prints exactly which CPUs a run used — so if the degradation visits another
core, failures cluster on the rotations that INCLUDE it and vanish on the
one that excludes it. Prefer it over calling test.sh directly until the RMA.

## Verification (run after every reboot until BIOS/RMA)

```sh
cat /sys/devices/system/cpu/online       # must read: 0-7,10-31
```

If it reads `0-31`, the bad core is live again: no gate result is
trustworthy until it is re-offlined (needs sudo, owner terminal):

```sh
echo 0 | sudo tee /sys/devices/system/cpu/cpu8/online /sys/devices/system/cpu/cpu9/online
```

## RMA notes

- Intel support → warranty claim, boxed-CPU: cite Vmin Shift Instability /
  instability symptoms on i9-14900KS; the extended 5-year warranty applies.
- Keep this file's evidence section for the claim (impossible-IP fault log
  statistics, microcode already at 0x137).
- After the replacement: remove the BIOS per-core disable, delete the
  systemd unit if installed, delete this file, and drop the handoff line
  pointing here.

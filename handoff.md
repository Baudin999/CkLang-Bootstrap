# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-14 · branch: wip_v2 · tip: b460d3aa · NOTHING in flight.
Full gate GREEN at tip (test-rotate rot#18, excluded core 43, exit 0).
Read first: CLAUDE.md · ACTIVE plans · questions.md (#1–42 ALL RULED, acks
inline) · cpu_broken.md.

## TESTING — 3b COMPLETE (the day's milestone)
Commit 2 landed (3522a603, merge 0c3d0884): a stateful actor provider
DISPATCHES. Forwarder pairs desugar-emitted per state-reaching handler —
ReleaseSeat + arg-0 hop, NOT the recorded RegionSeat (seating re-runs field
initializers = silent state wipe over a live region; deviation reviewed,
accepted, unit-pinned). receiver_ops side-table registers receiver-backed
ops (E0507's stateful branch DELETED with its wall); roster-position id is
a driver-settled CONST SEAT + c.sup receiver-binder mark at lowering
(#37b/#38; minted-id↔roster-position verified in code). Refusals per #42
(no-veto, riders folded): E0504 two-instance tie · E0505 zero + transient
(defining sentence widened at the builder, r1) · E0508 NEW,
caller-without-receiver. Boundary cell split by caller position; positive
cell discriminates via runs:132 (SIGFPE over the provider's own state).
All four refusal shapes are cells (r2). Refusal and insertion are ONE
condition (floor_ir Body::has_receiver) — an arity-short call cannot reach
codegen. Test path untouched per #32; params_text splitter is depth-aware
and refuses rather than guesses (no forwarder → honest E0507).

## NEXT: 3d (unblocked — LC8 landed as a 3b foundation)
Assert actor (check/true/equal; `true` = one line in name_slot.rs
is_contextual_name_kw; Test::run KILLS the instance after reporting per
#39, the sanctioned explicit-kill shape) · the four Test cell forms +
CONDEMNED_COMPOUNDS 4 → 0 · #29 re-check (likely MOOT — if head()/entries()
retire with no surviving Region load, the symmetric-load slice is a no-op
and the ruling binds the future).

## THEN (owner order): grammar Stage 2 (ALONE) · sizes S1b/1c + 2–5.
Determinism remainder: U2 arch rule only · a2 rides plan_call_stack (#40).

## Live §1 debts (tracked, loud)
Supervisor registry capacity runtime raise (docs/actors.md Open) · E0901
recursion per-page (cross-module cycles undetected) · a2 actor call-stack
(NOT COMPOSED until plan_call_stack) · 392 condemned alloc sites (die at
sizes S3) · 12 door carriers (shrink to 0, then hard).

## Candidate cell (found in 3b-commit-2, unowned)
`with mut` arithmetic and `Panic::raise` inside an actor `spawn` body fail
codegen (`unsupported Floor IR form` — the WithMutTarget/MixedArmValues
lower family, the same gaps that carry ml_othello's door entry). Probe →
cell when that family's owner picks it up. Also noted: driver::instances::
instance_gate is cell-pinned end-to-end, not in-crate (needs a
LoadedProject); a test-only constructor is on offer if wanted.

## Open owner decisions
plan_call_stack nine [PROPOSED] (gates a2 + E0901 fix) · effect-rows two
[PROPOSED] · machine: offline-core16 install · BIOS · RMA · kcryptd
workqueue mask (offered, un-run).

## Gates & invariants
- CELL_COUNT 362 · BROKEN 41 · UNMARKED 149 — tree truth at every merge.
- TESTING POLICY (owner, core-wear): agents TARGETED bins only; ONE full
  test-rotate gate per merge batch; container sweeps only when pins move.
- Machine: gate ONLY via test-rotate.sh · all else via rotate-exec.sh
  (--serial for single-threaded) · containerd/docker/claude on E-cores ·
  one build at a time (pgrep loop).
- Hard-won laws: verify base FIRST · manual worktrees only (auto
  isolation seeds ~596 stale) · never pipe a gate through tail · stdlib
  comment edits move the grammar M-table · a ruled rendering change hits
  in-crate LIB tests the targeted bins miss (bitten once) · counts to
  tree truth · agents STOP at honest boundaries — every wall today became
  a same-day ruling; that is the pace-setter · a record literal seated
  over a LIVE region re-runs its field initializers (state wipe) — seats
  are for fresh regions, release-marks for live ones.

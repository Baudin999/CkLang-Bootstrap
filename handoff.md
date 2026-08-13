# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: dd8be384 · TWO slices in flight.
Read first: CLAUDE.md · the ACTIVE plans (grammar, sizes, determinism,
call_stack; phaseout QUEUED) · questions.md (the owner's Q&A channel — answer
acks go inline there) · cpu_broken.md (this machine has a degraded CPU core).

## Position
- plan_grammar: Stages 1+1b+revision LANDED (de02da0e). Next stage: 2
  (generic engine + parallel differ) — UNGATED; entry acceptance is the
  corpus-derivation gate (§6). Largest slice; runs alone, never parallel.
- plan_sizes: S0 pin LANDED (4e8afa03). #10 RULED (bytes law stands as
  written; B-suffix reporting rides S1a; DataSize queued on units) and
  #11 RULED (tag DERIVED, sizeof<usize>) — S1a/1b/1c UNGATED. Marker
  flips (§1.2/A/F, tag) ride the first sizes slice that uses each ruling.
- plan_determinism: register 6 LIVE; DET-6 RULED slot-model; freeze ratchet
  live (392 condemned, shrink-only). B7 formally RETIRED (#20 → DET-6).
  U0 IN FLIGHT (see below). DET-2 door RULED: check-error → 0 → hard.
- plan_call_stack: MERGED for owner review — nine [PROPOSED]. Untouched.
- TESTING (owner priority): slices 1, 2, 3a, 3c-i, DI-at-check MERGED.
  CONDEMNED_COMPOUNDS still 4 (retire in 3d). Effect law RATIFIED
  (docs/effect-rows.md; two [PROPOSED] left: trap-no-discharge,
  generated-rows). 3c-ii IN FLIGHT (see below). 3d roster RULED:
  check/true/equal; `true` needs the contextual-name mechanism.
- Infra: test.sh refuses unless CK_VIA_TEST_ROTATE=1 (dd8be384) — the full
  gate runs ONLY through scripts/test-rotate.sh.

## In flight (two Opus agents, manually seeded worktrees at dd8be384)
- .worktrees/slice-3c-ii (branch slice-3c-ii): actor substrate on the test
  path; boundary cell an_actor_handler_that_reaches_state_is_not_an_operation.
- .worktrees/det-u0 (branch det-u0): the `+ unbounded` sweep/pin
  (ml_tictactoe carrier); no compiler-source changes (U1/U2 later).
Orchestrator reviews each diff vs CLAUDE.md §1/§2, merges SEQUENTIALLY,
runs test-rotate.sh per merge, rewrites this file.

## Next (dependency order, after in-flight merges)
1. test-fn 3d: the Assert actor (roster check/true/equal), ratchet 4 → 0.
2. sizes S1a (now ungated; carries the B-suffix reporting half + marker
   flips) then S1b/1c — NOT parallel with U0 (both touch sizes_pin).
3. .ckh-headers slice for the four root units (#19 — QUEUED; owns the
   LiteralDSL module-private BROKEN cell) · grammar Stage 2 (alone) ·
   E0413 slice (~268 rows) · effect AST (4) · effect Runtime (5).

## Open owner decisions
- plan_call_stack.md: nine [PROPOSED] · effect-rows.md: two [PROPOSED].
- Machine: install scripts/offline-core16.service (sudo) · BIOS per-core
  disable · RMA. (#24 items stay deferred until phase-out activates.)
- questions.md #1–23 all RULED and acked inline; nothing else pending.

## Gates & invariants
- Full gate green at 6a273bb3; dd8be384 is script-only on top. Gate ONLY via
  scripts/test-rotate.sh (refuses if CPUs 8/9 online; verify online mask
  0-7,10-31 — currently correct).
- CELL_COUNT 331 · BROKEN 39 · UNMARKED 149 — recount from tree at every
  merge; conflicts resolve to tree truth.
- Workflow: ORCHESTRATOR delegates (prompt.md); never implements slices.
- Hard-won laws: agents verify base vs wip_v2 FIRST · NEVER use the Agent
  tool's auto worktree isolation (seeds ~6 weeks stale — 596 behind, twice
  today); create worktrees manually from the verified tip and pass the path
  · one build at a time (pgrep -x cargo||pgrep -x rustc) · agents STOP at
  honest boundaries and report — accept those as results.

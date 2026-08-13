# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: 009fb4ed+ · TWO slices in flight.
Read first: CLAUDE.md · the ACTIVE plans (grammar, sizes, determinism,
call_stack; phaseout QUEUED) · questions.md (all #1–23 ruled, acks inline) ·
cpu_broken.md (degraded CPU core; gate ONLY via scripts/test-rotate.sh).

## Position
- plan_grammar: Stages 1+1b+revision LANDED (de02da0e). Next: Stage 2
  (generic engine + parallel differ) — UNGATED, largest slice, runs ALONE.
- plan_sizes: S0 pin LANDED (4e8afa03). #10 RULED (bytes law stands;
  B-suffix reporting rides S1a; DataSize queued on units) · #11 RULED (tag
  DERIVED). S1a IN FLIGHT (see below); S1b/1c next after it.
- plan_determinism: U0 LANDED + merged (009fb4ed, gate green rotation #6):
  32 apps / 396 unbounded components, 0 bounded (all four causes compiler-
  side), refusal-pinned in tests/sizes_pin/unbounded_inventory.txt behind
  shrink-only gate ck_driver/tests/unbounded_inventory.rs. Position
  corrected: 31 of 32 carriers were in corpus_test_run, outside every gate;
  BST_trapped carries none. U1 precondition NAMED: walk_nominal must read
  String<N> (mod.rs:659-665) — else E07xx fires on 32 apps with no legal
  fix. B7 RETIRED (#20). DET-2 door RULED: check-error → 0 → hard.
- plan_call_stack: nine [PROPOSED] await owner. Untouched.
- TESTING (owner priority): 1, 2, 3a, 3c-i, DI-at-check MERGED. 3c-ii IN
  FLIGHT (see below). 3d next (roster RULED check/true/equal; `true` needs
  the contextual-name mechanism); CONDEMNED_COMPOUNDS 4 → 0 in 3d.
- Infra: test.sh refuses unless CK_VIA_TEST_ROTATE=1 (dd8be384).

## In flight (Opus agents, MANUALLY seeded worktrees)
- .worktrees/slice-3c-ii (branch slice-3c-ii, base dd8be384): actor
  substrate on the test path; boundary cell
  an_actor_handler_that_reaches_state_is_not_an_operation.
- .worktrees/slice-sizes-s1a (branch slice-sizes-s1a, base = current tip):
  sizes S1a — T.size/T.bits surface (§1.3) + B-suffix reporting half +
  §1.2/A/F and tag-DERIVED marker flips. NOT 1b/1c.
Orchestrator reviews each diff vs CLAUDE.md §1/§2, merges SEQUENTIALLY,
runs test-rotate.sh per merge, rewrites this file.

## Next (dependency order, after in-flight merges)
1. test-fn 3d: the Assert actor, ratchet CONDEMNED_COMPOUNDS 4 → 0.
2. sizes S1b (T::M record half + kill silent-Unknown) · S1c (const-expr
   attribute blocks).
3. .ckh-headers slice (#19; owns LiteralDSL module-private BROKEN cell) ·
   grammar Stage 2 (ALONE) · E0413 slice · effect AST (4) · Runtime (5).

## Open owner decisions
- plan_call_stack.md: nine [PROPOSED] · effect-rows.md: two [PROPOSED].
- Machine: install scripts/offline-core16.service (sudo) · BIOS per-core
  disable · RMA. (#24 items deferred until phase-out activates.)

## Gates & invariants
- Full gate GREEN at 009fb4ed via test-rotate.sh (rotation #6, excluded
  core 28, exit 0). Verify online mask 0-7,10-31 before trusting any gate.
- CELL_COUNT 331 · BROKEN 39 · UNMARKED 149 (U0 moved none) — recount from
  tree at every merge; conflicts resolve to tree truth.
- Workflow: ORCHESTRATOR delegates (prompt.md); never implements slices.
- Hard-won laws: agents verify base vs wip_v2 FIRST · NEVER use the Agent
  tool's auto worktree isolation (seeds ~596 commits stale); create
  worktrees manually from the verified tip · one build at a time
  (pgrep -x cargo||pgrep -x rustc; agents wait in a poll loop) · agents
  STOP at honest boundaries and report — accept those as results.

# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: 36108046+ · ONE slice in flight.
Read first: CLAUDE.md · the ACTIVE plans (grammar, sizes, determinism,
call_stack; phaseout QUEUED) · questions.md (#1–23 ruled; #25/#26 NEW, open) ·
cpu_broken.md (degraded CPU core; gate ONLY via scripts/test-rotate.sh).

## Position
- plan_grammar: Stages 1+1b+revision LANDED (de02da0e). Next: Stage 2
  (generic engine + parallel differ) — UNGATED, largest slice, runs ALONE.
- plan_sizes: S0 pin LANDED. #10 RULED (bytes law stands; B-suffix rides
  S1a) · #11 RULED (tag DERIVED). S1a IN FLIGHT; S1b/1c after it.
- plan_determinism: U0 LANDED (009fb4ed): 32 apps / 396 unbounded
  components refusal-pinned, shrink-only gate unbounded_inventory.rs; 31
  of 32 carriers were ungated in corpus_test_run. U1 precondition:
  walk_nominal must read String<N>. DET-2 door RULED: check → 0 → hard.
- plan_call_stack: nine [PROPOSED] await owner.
- TESTING (owner priority): 1, 2, 3a, 3c-i, DI-at-check, 3c-ii MERGED
  (36108046, gate green rot#7). 3c-ii landed the ONE missing settle call —
  Actor::start/Spawn::spawn legal from a test fn via fn_main's own channel;
  .send proven NOT a test-path gap (E0728 everywhere, pinned OPEN); the
  boundary cell an_actor_handler_that_reaches_state... already existed
  (BROKEN, from DI-at-check — prior handoff line was stale). Tick drain
  NOT landed: BLOCKED on #25 (live §1 defect: FS-test cell writes one word
  past SIZE=16; .bss ordering hides it; gdb-confirmed corruption of
  ck_tick_table when armed). 3d (Assert actor) is GATED on #25.
  CONDEMNED_COMPOUNDS still 4 (retire in 3d).
- Infra: test.sh refuses unless CK_VIA_TEST_ROTATE=1 (dd8be384).

## In flight (Opus agent, MANUALLY seeded worktree)
- .worktrees/slice-sizes-s1a (branch slice-sizes-s1a, base f645269a):
  sizes S1a — T.size/T.bits surface (§1.3) + B-suffix reporting half +
  §1.2/A/F and tag-DERIVED marker flips. NOT 1b/1c. At its merge:
  capability counts WILL conflict with 334 — recount from tree.
Orchestrator reviews diff vs CLAUDE.md §1/§2, merges, gates, rewrites this.

## Next (dependency order)
1. sizes S1b (T::M record half + kill silent-Unknown) · S1c (const-expr
   attribute blocks) — after S1a merges.
2. test-fn 3d: GATED on #25 ruling (tick drain needs the test-cell law
   re-cut). Roster RULED check/true/equal; `true` needs contextual-name.
3. capability `entry:` selector slice if #26 rules (a) · .ckh-headers
   slice (#19) · grammar Stage 2 (ALONE) · E0413 · effect AST (4) ·
   Runtime (5).

## Open owner decisions
- NEW #25: FS-test cell store law (widen to computed 32 vs narrow the
  store) — gates tick drain + 3d. NEW #26: capability harness cannot pin
  "test entry, stops at codegen" (rec: optional entry: line, own slice).
- plan_call_stack.md: nine [PROPOSED] · effect-rows.md: two [PROPOSED].
- Machine: install scripts/offline-core16.service (sudo) · BIOS · RMA.

## Gates & invariants
- Full gate GREEN at 36108046 via test-rotate.sh (rot#7, excluded core 32,
  exit 0). Verify online mask 0-7,10-31 before trusting any gate.
- CELL_COUNT 334 · BROKEN 39 · UNMARKED 149 — recount from tree at every
  merge; conflicts resolve to tree truth.
- Workflow: ORCHESTRATOR delegates (prompt.md); never implements slices.
- Hard-won laws: agents verify base vs wip_v2 FIRST · NEVER use the Agent
  tool's auto worktree isolation (seeds ~596 commits stale); create
  worktrees manually from the verified tip · one build at a time
  (pgrep -x cargo||pgrep -x rustc; wait in a poll loop) · agents STOP at
  honest boundaries and report — accept those as results.

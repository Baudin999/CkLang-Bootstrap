# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: b3d53ead+ · THREE slices in flight.
Read first: CLAUDE.md · ACTIVE plans (grammar, sizes, determinism, call_stack;
phaseout QUEUED) · questions.md (#1–28 ruled; #29 NEW, open) · cpu_broken.md.

## Position
- plan_grammar: Stages 1+1b+revision LANDED (de02da0e). Next: Stage 2 —
  UNGATED, largest slice, runs ALONE after the current three merge.
- plan_sizes: S0 + S1a LANDED (494dcd0c, gate rot#21): T.size/T.bits via one
  attribute-record law (type_attrs.rs), Person.bits = plain E0718, B-suffix
  reporting, 9 pins rendering-only re-bless, data-head two-surface
  divergence fixed (shared bare_nominal_ty). #10/#11/#12 markers flipped.
  S1b/1c next. §1.4 scope-split marker still [PROPOSED] (STACK-gated, #8).
- plan_determinism: U0 LANDED (009fb4ed): 32 apps / 396 unbounded pinned,
  shrink-only inventory gate. U1-pre IN FLIGHT (see below). DET-2 door
  RULED: check-error (E0760+ proof family) → 0 → hard.
- plan_call_stack: nine [PROPOSED] await owner.
- TESTING (owner priority): 1, 2, 3a, 3c-i, DI-at-check, 3c-ii, tick-drain
  MERGED (b3d53ead, gate rot#22): test-cell geometry COMPUTED per #25
  (Σ law, DET-4 interim documented; arena_cell literal is the other half,
  unifies at sizes Stage 3), TickSites threaded, gdb-proven on adversarial
  layout, ticking actor drives from a test fn (termination-discriminated
  cell). 3d IN FLIGHT (see below). Values: fit-or-error RULED + Coerce
  refinement (docs/values.md); Coerce design pass queued.
- Infra: gate ONLY via scripts/test-rotate.sh · ALL other builds/probes via
  scripts/rotate-exec.sh (wide) / --serial (single-threaded) — shared
  rotation index, spreads wear off the kernel's favourite core.

## In flight (Opus agents, MANUALLY seeded worktrees, base = b3d53ead+)
- .worktrees/slice-3d: the Assert actor — roster check/true/equal (#4),
  contextual-name mechanism for `true` (Not/Receive precedent),
  CONDEMNED_COMPOUNDS 4 → 0, four Test cell forms retire.
- .worktrees/slice-u1pre: walk_nominal reads String<N>
  (arena_size/mod.rs:659-665) — retires ~375/396 inventory rows; pins +
  inventory re-blessed same commit; cells for moved capabilities.
- .worktrees/slice-entry-selector: capability harness `entry: test` line
  (#26a) — orthogonal to outcome form, `run` implicit default, fn-main
  workaround cells untouched.
At each merge: capability counts conflict → recount from tree (now 344).
Orchestrator reviews vs CLAUDE.md §1/§2, merges SEQUENTIALLY, gates each.

## Next (after in-flight merges)
1. U1 proper: E0760+ unbounded check-error over the residual rows → 0.
2. sizes S1b (T::M + kill silent-Unknown) · S1c (const-expr attributes).
3. #29 load-symmetry slice (after 3d) · .ckh-headers (#19) · Coerce design
   pass (owner review) · grammar Stage 2 (ALONE) · E0413 · effect AST/RT.

## Open owner decisions
- NEW #29: Region load-side symmetry (rec: symmetric, after 3d).
- plan_call_stack.md: nine [PROPOSED] · effect-rows.md: two [PROPOSED].
- Machine: install scripts/offline-core16.service (sudo) · BIOS · RMA.

## Gates & invariants
- Full gate GREEN at b3d53ead (rot#22, excluded core 47, exit 0). Online
  mask must read 0-7,10-31.
- CELL_COUNT 344 · BROKEN 39 · UNMARKED 149 — recount from tree at every
  merge; conflicts resolve to tree truth.
- Workflow: ORCHESTRATOR delegates (prompt.md); never implements slices.
- Hard-won laws: agents verify base FIRST · NEVER use Agent-tool auto
  worktree isolation (596-stale twice); manual worktrees from verified tip
  · one build at a time (pgrep wait-loop) · every cargo/probe through
  rotate-exec.sh · agents STOP at honest boundaries — accept as results.

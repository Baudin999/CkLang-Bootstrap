# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: 6a273bb3 · NOTHING in flight.
Read first: CLAUDE.md · the ACTIVE plans (grammar, sizes, determinism,
call_stack; phaseout QUEUED) · questions.md (the owner's Q&A channel — answer
acks go inline there) · cpu_broken.md (this machine has a degraded CPU core).

## Position
- plan_grammar: Stages 1+1b+revision LANDED (de02da0e): Grammar.ckx 78
  productions, reachability+composition gated, depths DERIVED, vocab
  reconciled with ck_lex both ways, captures RULED spans, D6 RULED yes.
  Next stage: 2 (generic engine + parallel differ) — UNGATED; its entry
  acceptance is the corpus-derivation gate (recorded in §6).
- plan_sizes: S0 pin LANDED (4e8afa03, 36 byte-checked pins + T::M cells).
  S1a/1b/1c next; structural Σ ungated (D6). BLOCKED-soft on questions.md
  #10 (bits-uniform rename would rewrite §1.2/A/F) and #11 (tag width).
- plan_determinism: register 6 LIVE (DET-1..5,9); DET-6 RULED slot-model;
  freeze ratchet live (392 condemned sites, shrink-only, alloc.rs M1/M2);
  memory-at-startup law + Program.ck manifest RULED (§5.6). U0 next
  (`+ unbounded` sweep; ml_tictactoe is the one corpus carrier). DET-2 door
  RULED: check-error → ratchet to 0 → hard. E0760+ = the proof family.
- plan_call_stack: MERGED for owner review — nine [PROPOSED] decisions.
  Nothing implements until ruled. Gates guard's shape, P5, Runtime::getfnsize.
- TESTING (owner priority): slices 1, 2, 3a, 3c-i, DI-at-check ALL MERGED —
  ckc test runs bodies, false predicates fail suites, effect Assert is
  CkLang source, rows denote (E0506), actors provide effects (stateless),
  provider DI runs at check == run (E0507 honest). CONDEMNED_COMPOUNDS
  still 4 (retire in 3d). Effect law RATIFIED in docs/effect-rows.md
  (two [PROPOSED] left: trap-no-discharge, generated-rows).

## Next (dependency order)
1. test-fn 3c-ii: actor substrate on the test path (Supervisor root,
   registry, tick drain; start/send legal from the entry) — the machine-
   checked boundary cell an_actor_handler_that_reaches_state_is_not_an_
   operation fails the moment it lands, which is the point. Then 3d: the
   Assert actor (roster RULED: check/true/equal; `true` is a hard keyword —
   needs the Not/Receive contextual-name mechanism), ratchet 4 → 0.
2. plan_determinism U0, then sizes S1a/1b/1c (await #10/#11 answers).
3. grammar Stage 2 · E0413 slice (law ratified; ~268 rows to author) ·
   effect AST (slice 4) · effect Runtime (slice 5) — owner-ordered chain.

## Open owner decisions
- questions.md #10 (bits-uniform: ruling or parked?) · #11 (tag width;
  DERIVED recommended) · #18-24 (verdict veto, .ckh carve-out, B7 retire,
  coherence-key, plan_units, parked .worktrees/ checkouts).
- plan_call_stack.md: nine [PROPOSED] · effect-rows.md: two [PROPOSED].
- Machine: install scripts/offline-core16.service (sudo, instructions in
  file) · BIOS per-core disable (protects Windows dual-boot) · RMA.

## Gates & invariants
- Full gate green at 6a273bb3 via scripts/test-rotate.sh (USE IT — it
  refuses if the degraded core is back online; plain test.sh only after
  verifying /sys/devices/system/cpu/online == 0-7,10-31).
- CELL_COUNT 331 · BROKEN 39 · UNMARKED 149 — recount from tree at every
  merge; count conflicts resolve to tree truth, never to either side.
- Workflow: you are the ORCHESTRATOR (prompt.md is the role) — delegate each
  slice to ONE Opus worktree agent, review its diff vs CLAUDE.md §1/§2,
  merge, gate, rewrite this file; you never implement slices yourself.
- Hard-won laws: agents verify their base vs wip_v2 FIRST (stale seeding
  recurred all day) · one build at a time (pgrep -x cargo||pgrep -x rustc)
  · agents STOP at honest boundaries and report — accept those as results.

# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: 1f0f3639 (full gate green)

## Position
- plan_grammar: Stage 1 IN FLIGHT (Grammar.ckx — owner: ignored .ckx ext, the
  surface cannot compile yet). Backtick resolved-keep (a0af9b34). P1/P2/D8
  confirmed-by-conduct; marker flip rides the Stage 1 commit.
- plan_sizes: Stage 0 DONE (4e8afa03): 36 byte-checked pins, two T::M cells.
  Next: S1a/1b/1c.
- plan_determinism: U0 not started. Register 6 LIVE (DET-1..5, DET-9 ASLR).
  DET-6 RULED (f893e742): slot model only; Alloc end-state = one region per
  actor/main; Arena defined in CLAUDE.md §4. alloc-bound work DISCARDED.
- Salvage merged (10d56b6c): 13 commits in / 11 rejected by contract.
- Docs rebuilt (a4b32492): 24 IST/SOLL subjects, root plan_*/slice_* deleted,
  41k→3.3k lines. Assert model RULED: actor architecture leads; ambient
  decision doc carries OVERTURNED banner.
- Test chain: dead at run_tests stub + Test.ck staged dispatch — pinned by
  two cells (1f0f3639). Fifth-condemned-form approach REJECTED (ratchet).

## In flight
- grammar agent: Grammar.ckx + GForm/LiteralDSL closed-set arch-tests +
  corpus-seeded bounds harness; rebasing onto 1f0f3639.
- test-fn agent: SLICE 1 — revive driver test path (run_tests + minimal test
  object, mechanism only); then call_indirect retiring the four condemned
  Test forms; then Assert actor WITH observable runner.
- ratchet agent: condemned-allocation inventory arch test — every
  Alloc::os_acquire/alloc/os_release + Arena::alloc/install site pinned,
  shrink-only, empty allow-list; runs the DET-1 dormancy probe.

## Next (dependency order)
1. Review/merge the three in-flight slices (gate each; recount cells from
   tree — three count collisions resolved that way today).
2. plan_determinism U0: sweep `+ unbounded` (only ml_tictactoe carries it).
3. plan_sizes S1a (T.size/T.bits) · S1b (T::M record half, own slice) · S1c.

## Open owner decisions (blocking marked ▲)
- grammar: P3/P4/P5 · ▲D6 TypeRef (gates S4 Σ-in-CkLang) · D7 token-vocab
- sizes: trait Sized (rec: keep, reconciled) · units §1.2 · derived tag ·
  ClifRepr stays Rust
- determinism: DET-2 door (rec: link first) · DET-3 tick bound · E-code
  family · DET-7 trap justifications
- docs findings: coherence-key contradiction · backend lock B7 superseded by
  slot ruling · two-file-law carve-out (Types/Floor/Operators/LiteralDSL) ·
  plan_units status

## Gates
- Full ./scripts/test.sh green (exit 0) at 1f0f3639. CELL_COUNT 313 ·
  BROKEN 34 · UNMARKED 149. Known flake: sizes_pin primes apps exit -1 under
  container contention from sibling agents; green in isolation.

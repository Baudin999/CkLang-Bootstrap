# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2

## Position
- plan_grammar: Stage 1 IN FLIGHT (below). Backtick spelling resolved-keep
  (a0af9b34). Owner: Grammar surface written as `Grammar.ckx` (ignored ext —
  it cannot compile yet); P1/P2/D8 confirmed-by-conduct, marker flip rides
  the Stage 1 commit.
- plan_sizes: Stage 0 DONE (merge 4e8afa03) — 36 pins, byte-checked gate,
  two T::M hazard cells. Next: S1a/1b/1c.
- plan_determinism: U0 not started. Register: 6 LIVE rows (DET-1..5, DET-9
  ASLR leak). DET-6 RULED — slot model only; Alloc end-state = one region
  per actor/main; Arena terminology law in CLAUDE.md §4.
- Salvage of dead worktrees merged (10d56b6c): 13 commits in, 11 rejected
  by contract, CELL_COUNT 308. alloc-bound dirty work DISCARDED by ruling.
- Assert model RULED: actor architecture leads; ambient/signature-invisible
  decision doc OVERTURNED (banner rides docs merge).

## In flight
- grammar agent: Stage 1 — Grammar.ckx, both closed-set arch-tests, corpus-
  seeded bounds, capability cells.
- test-fn agent: revive driver test path (run_tests + minimal test object),
  then call_indirect retiring the four condemned Test forms, then Assert
  actor landing WITH an observable runner. Two cells ready on its branch.
- docs branch ready to merge: docs/ 41k→3.3k lines, 24 IST/SOLL subjects,
  root plan_*/slice_* absorbed+deleted, rulings folded, 3 cells.

## Next (dependency order)
1. Merge docs branch (conflicts: capability counts, two docs/ files, CLAUDE.md
   plan_values_02 ref re-point); gate; then test-fn cells branch; gate.
2. Freeze ratchet slice: error-level arch rule pinning Alloc::os_acquire /
   Alloc::alloc / Arena::alloc call sites — shrink-only, empty allow-list.
3. plan_determinism U0 (sweep `+ unbounded`: only ml_tictactoe carries it).
4. plan_sizes S1a (T.size/T.bits), S1b (T::M record half, own slice), S1c.

## Open owner decisions (blocking marked ▲)
- grammar: P3/P4/P5 confirmations · ▲D6 TypeRef (gates S4 Σ-in-CkLang) ·
  D7 token-vocab timing
- sizes: trait Sized fate (rec: keep, reconciled) · units §1.2 · derived tag ·
  ClifRepr stays Rust
- determinism: DET-2 refusal door (rec: link first) · DET-3 tick bound ·
  E-code family · DET-7 trap justifications
- docs findings: coherence-key contradiction · backend lock B7 superseded by
  slot ruling · two-file law carve-out for 4 root units · plan_units status

## Gates
- Full ./scripts/test.sh green (exit 0) at merge 10d56b6c, 2026-08-13.
- CELL_COUNT 308 · BROKEN 32 · UNMARKED 149 (docs +3 and test-fn +2 cells
  pending merge → recount from tree at each merge).

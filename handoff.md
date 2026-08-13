# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: c3486614 (full gate green)

## Position
- plan_grammar: **Stage 1 LANDED** (29c151d5): Grammar.ckx (full §2 surface,
  .ckx = loader-ignored, probe is a permanent test), G1/G2 closed-set pins,
  bounds at 2× measured corpus maxima (two proposed numbers refuted and
  corrected), 5 cells incl. the D8 collision (const-carrying impl IS a
  literal claim to the settler — Stage 2's discriminator problem) and the
  type-level rec<N> gap (GForm unbounded → why .ckx). P1/P2/D8 CONFIRMED.
  Next: Stage 2 (the engine, parallel differ).
- plan_sizes: Stage 0 DONE (4e8afa03). Next: S1a/1b/1c.
- plan_determinism: DET-6 RULED (slot model only); freeze ratchet LANDED
  (f15c291c + scope fix c3486614): 392 condemned sites / 91 files pinned
  shrink-only, M2 pins the arena.rs seam; DET-1 dormancy probe: Alloc::alloc
  NOT a lowering target; Arena::alloc/install exist only as seam emission.
  Register 6 LIVE (DET-1..5, DET-9). U0 not started.
- Assert model RULED: actor architecture leads; ambient decision OVERTURNED.
- Docs: 24 IST/SOLL subjects (a4b32492), root cleared. Salvage: 10d56b6c.

## In flight
- test-fn agent: SLICE 1 — revive driver test path (run_tests + minimal test
  object, mechanism only); then call_indirect retiring the four condemned
  Test forms; then the Assert actor WITH an observable runner.

## Next (dependency order)
1. Review/merge test-fn slice 1 (gate; recount cells from tree).
2. plan_determinism U0: sweep `+ unbounded` (ml_tictactoe; note Grammar probe
   found a second class: recursive data with no declared depth).
3. plan_sizes S1a (T.size/T.bits) · S1b (T::M record half, own slice) · S1c.
4. plan_grammar Stage 2 (engine + differ) — needs the D8 discriminator design.

## Open owner decisions (blocking marked ▲)
- grammar: P3/P4/P5 · ▲D6 TypeRef (gates S4 Σ-in-CkLang) · D7 token-vocab
- sizes: trait Sized (rec: keep) · units §1.2 · derived tag · ClifRepr Rust
- determinism: DET-2 door (rec: link first) · DET-3 tick bound · E-code
  family · DET-7 justifications · NEW: sanctioned memory pattern for future
  capability cells (freeze blocks new os_acquire sites; 15 cells + root
  Prelude.ck + 2 mem fixtures are condemned classes the register now names)
- docs findings: coherence-key contradiction · B7 superseded · two-file-law
  carve-out (Types/Floor/Operators/LiteralDSL) · plan_units status
- parked checkouts in .worktrees/ (actor-networking 7 commits, proofs, etc.):
  keep-for-review or discard — M1 deliberately skips them.

## Gates
- Full ./scripts/test.sh green (exit 0) at c3486614. CELL_COUNT 318 ·
  BROKEN 38 · UNMARKED 149. Architecture 32 rules. Known flake: sizes_pin
  primes apps under container contention; green in isolation.

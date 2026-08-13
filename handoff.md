# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: test-fn slice 2 (full gate green)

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
- **`ckc test` TELLS THE TRUTH** (slice 2): `Floor::call_indirect` is a
  sanctioned floor opcode and `Test::run_one` dispatches each compiled body
  through it. A false predicate now FAILS; the slice-1 vacuity guard is
  deleted, not flipped.

## In flight
- test-fn agent: SLICE 2 **LANDED**. `intrinsic.call_indirect` (one Cranelift
  `call_indirect` under the leaf's own `() -> ()` declaration, arch-confined to
  Floor.ck); the only `FuncAddr` producer stays the driver-synthesized test
  entry. Cells 320→323, BROKEN 39→38.
  **The planned 4→0 ratchet did NOT happen, on evidence** — see below. Next:
  SLICE 3, the Assert actor, which is also the owning slice for those four.
  Effect mocks still unwired (queue before slice 3).

## The one plan that was refuted (slice 2)
`Test::arm/head/entries/disarm` were expected to retire with the dispatch.
They did the opposite: the dispatch made them **load-bearing for the first
time**. Before it, `Assert::soft_check` was never reached and the test cell was
dead weight; after it, the cell is the ONLY channel from an `Assert::check` at
arbitrary depth inside a running body back to that test's two regions — which
is exactly what makes the false predicate fail. Retiring them is not a
consequence of dispatch; it is giving `Assert` a non-ambient channel, i.e. the
actor-state slice their justifications already name (CLAUDE.md §4). Landing an
interim second ambient shape (a grown `ck_test_cell` + an assert-tier ABI
change) would only have to be deleted again, and it needs the owner's
still-open ruling on the sanctioned memory pattern. `CONDEMNED_COMPOUNDS` is
unchanged at 4 rows; the evidence is recorded beside it, in
`ck_resolve::intrinsics`, in `Test.ck`, in `docs/testing.md`, and in the
`test_cell_form_is_inert_off_the_test_path` cell (whose stale retirement claim
was corrected).

## Next (dependency order)
1. plan_determinism U0: sweep `+ unbounded` (ml_tictactoe; note Grammar probe
   found a second class: recursive data with no declared depth).
2. plan_sizes S1a (T.size/T.bits) · S1b (T::M record half, own slice) · S1c.
3. plan_grammar Stage 2 (engine + differ) — needs the D8 discriminator design.

## Open owner decisions (blocking marked ▲)
- grammar: P3/P4/P5 · ▲D6 TypeRef (gates S4 Σ-in-CkLang) · D7 token-vocab
- sizes: trait Sized (rec: keep) · units §1.2 · derived tag · ClifRepr Rust
- determinism: DET-2 door (rec: link first) · DET-3 tick bound · E-code
  family · DET-7 justifications · NEW: sanctioned memory pattern for future
  capability cells (freeze blocks new os_acquire sites; 15 cells + root
  Prelude.ck + 2 mem fixtures are condemned classes the register now names)
  — ▲ this one now also gates the test-cell retirement (see above).
- docs findings: coherence-key contradiction · B7 superseded · two-file-law
  carve-out (Types/Floor/Operators/LiteralDSL) · plan_units status
- parked checkouts in .worktrees/ (actor-networking 7 commits, proofs, etc.):
  keep-for-review or discard — M1 deliberately skips them.

## Gates
- Full ./scripts/test.sh green (exit 0), three consecutive runs. CELL_COUNT
  323 · BROKEN 38 · UNMARKED 149. Architecture 32 rules, 0 clippy warnings.
  Known flake: container-contention failures on a first run right after a
  rebuild (seen once on `capability`, green in isolation and on every rerun);
  `sizes_pin` primes apps under the same contention.

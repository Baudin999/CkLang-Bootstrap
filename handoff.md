# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: b8095003 (full gate green)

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

## In flight (grammar pipeline, owner-ordered 2026-08-13: after terminals
## land -> adversarial reviews -> revision; goal = grammar so complete that
## nothing remains in Rust but the engine — full lex/parse/check from CkLang)
- grammar-terminals agent: Stage 1b — keywords/identifier/glyph vocabularies
  DERIVED from productions (D7 RULED by conduct: in-plan, now), completeness
  gate both ways vs ck_lex tables. THEN: 3 adversarial reviewers (corpus /
  Rust-internals / formal lenses), THEN a reviser applies verified findings.
- test-fn agent: SLICE 2 — intrinsic.call_indirect + FuncAddr producer; real
  dispatch retires the four condemned Test forms (ratchet tightens by 4),
  flips harness::BODIES_ARE_DISPATCHED, moves the vacuity cell. Then SLICE 3:
  the Assert actor. Slice 1 MERGED (b8095003): ckc test runs end-to-end,
  VACUOUS-not-pass safeguard, fifth `tests:` capability verdict (ADR — owner
  may veto), effect mocks unwired (queue before slice 3).

## Next (dependency order)
0. OWNER-ORDERED (2026-08-13) test-fn slice 4, after tests fully run:
   `effect AST` — the effect through which a `test fn` parses source and
   inspects the resulting AST as CkLang values (the §2d capture records ARE
   the node types), making parsing testable from CkLang and retiring Rust
   parser tests. Chain: slice 2 (dispatch) -> slice 3 (Assert actor +
   effect mocks) -> slice 4 (effect AST).
1. plan_determinism U0: sweep `+ unbounded` (ml_tictactoe; note Grammar probe
   found a second class: recursive data with no declared depth).
2. plan_sizes S1a (T.size/T.bits) · S1b (T::M record half, own slice) · S1c.
3. plan_grammar Stage 2 (engine + differ) — needs the D8 discriminator design.

## The macro roadmap (owner, 2026-08-13 — plan_phaseout.md, QUEUED)
Rust phases out to mechanism-only. Phase 1: sizes in CkLang + arena/arms die
(rides plan_sizes + determinism). Phase 2: the bridge dies — Floor.ck ->
Lower.ck -> Cranelift over a narrow FFI-ish shim. Gated: register at zero
LIVE, capabilities complete+tested (test fn/Assert/effect AST live), grammar
pipeline complete. Rust-LOC ratchet lands when Phase 2 starts.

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
- Full ./scripts/test.sh green (exit 0) at b8095003. CELL_COUNT 320 ·
  BROKEN 39 · UNMARKED 149. Architecture 32 rules. Known flake: sizes_pin
  primes apps under container contention; green in isolation.

# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2

## Position
- plan_grammar: Stage 0 not started. Doc ACTIVE and final.
- plan_sizes: Stage 0 not started. Unblocked now: S0, S1a/1b/1c, S2 bits-rename.
- plan_determinism: U0 not started. Register: 5 LIVE rows, DET-1 = Arena.ck.
- CLAUDE.md contract (204 L) + the three plans + this file: not yet committed.

## In flight
- none

## Next (dependency order)
1. Commit the doc set (CLAUDE.md, plans, handoff.md) to wip_v2.
2. plan_sizes S0: pin `ckc sizes` / `--mem` / run exit codes for every corpus
   app; capability cell for the `T::M` silent-Unknown (lift.rs:224-231).
3. plan_determinism U0: sweep corpus expectations for `+ unbounded`; pin.
4. plan_sizes S1a (`T.size`/`T.bits`), S1b (`T::M` record half + diagnostic),
   S1c (const-expr attribute blocks).
5. plan_grammar S1: `Grammar.ck` DSL + both closed-set arch-tests.

## Open owner decisions (blocking marked ▲)
- grammar: P1–P5 confirmations · ▲D6 TypeRef (gates S4 Σ-in-CkLang) ·
  D7 token-vocab timing · D8 `Syntax<T>` shape
- sizes: `trait Sized` fate (rec: keep, reconciled) · units §1.2 · derived
  tag · ClifRepr stays Rust · S1b as own slice
- determinism: ▲DET-6 Alloc.ck doctrine · refusal door (rec: `check`) ·
  DET-3 tick bound · diagnostic code family · DET-7 trap justifications

## Gates
- Last full `cargo test`: not run this session. CELL_COUNT: 149.

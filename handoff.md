# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2

## Position
- Doc set (CLAUDE.md, three plans, this file): committed on wip_v2.
- plan_grammar: Stage 0 not started. Backtick spelling RESOLVED — keep: it is
  the existing `PatternLit` token, raw, no escape table; justification recorded
  in §2b (commit a0af9b34, probe-backed).
- plan_sizes: Stage 0 IN FLIGHT (see below).
- plan_determinism: U0 not started. Register: 5 LIVE rows, DET-1 = Arena.ck.

## In flight
- plan_sizes S0: one Opus implementor, isolated worktree — corpus-wide pin of
  `ckc sizes` / `--mem` / run exit codes behind a machine-checked drift test,
  plus the capability cell for the `T::M` silent-Unknown (lift.rs:224-231).
  Owns the build slot until it returns.

## Next (dependency order)
1. Review/merge plan_sizes S0; full gate; re-pin handoff.
2. plan_determinism U0: sweep the pinned outputs for `+ unbounded`; pin.
3. plan_sizes S1a (`T.size`/`T.bits`), S1b (`T::M` record half + diagnostic,
   own slice), S1c (const-expr attribute blocks).
4. plan_grammar S1: `Grammar.ck` DSL + both closed-set arch-tests — gated on
   P1/P2/D8 confirmations.

## Open owner decisions (blocking marked ▲)
- grammar: P1–P5 confirmations · ▲D6 TypeRef (gates S4 Σ-in-CkLang) ·
  D7 token-vocab timing · D8 `Syntax<T>` shape
- sizes: `trait Sized` fate (rec: keep, reconciled) · units §1.2 · derived
  tag · ClifRepr stays Rust · S1b as own slice (rec: yes; queued as such)
- determinism: ▲DET-6 Alloc.ck doctrine · refusal door (rec: link first,
  ratchet to check) · DET-3 tick bound · diagnostic code family · DET-7 trap
  justifications

## Gates
- Last full ./scripts/test.sh: green (exit 0) at 320f5f11, 2026-08-13, before
  the doc-only a0af9b34. CELL_COUNT: 270 · BROKEN_CELL_COUNT: 29.

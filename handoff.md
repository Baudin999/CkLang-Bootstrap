# Handoff — the audit rules, the plan pivots, P3 lands (2026-08-16)

Previous content (IR lands, Gen splits) is superseded: the three-agent
audit of `/src/cklang` is in, plan.md is rewritten as the pivot
(recognizer → compiler, P1–P10, owner reviewing), and P3 is merged.

## State

`wip_v2` at `7148ea22`.

- **The audit (2026-08-16, static, three Opus agents)** ruled: back half
  real (Lower's interval proofs, Σ-offset law, IR↔encoder seam, ELF64,
  byte-identity oracle), front half demo (no parser/AST, one grammar
  spelled three times, types a 13-int string-compare roster, 17 root
  caps corpus-sized, 0% of own source compilable). plan.md holds the
  full finding set with file:line; every named defect is absorbed into
  a plan part — no separate register.
- **plan.md P3 (Gen stops re-walking)** — MERGED (`a2e144fa..7148ea22`,
  fast-forward): jump/cond/cand displacements are Σs the arm's rows
  state, written into reserved rows completed via `Ir::put` (moves no
  header word); `is_emitted`'s eight check walks replaced by
  `GOut.reach`, the ONE check walk's output bit set; `text_of` dies —
  the image's text size is `Ir::totals(ir).text`. `gcount` has exactly
  one caller left: `ref_probe` (a decision that precedes row
  production — lawful). `Ir::flush` audited decision-free after the
  change.

**Full gate: GREEN** — rotation #20, 99 targets, 1,594 tests, 0 failed
(verified from the gate log by the lead, not the implementer's claim).
Selfhost cells: 230 (was 228; +2 = the reserved-row and reached-set
mechanism cells). Byte-identity oracle: 60/60 at every commit of the
slice — pure refactor proven.

## Unpaid bills (each named, none licensed)

1. **`while<196617>` in `Ir::flush`** respells `MAX_INSTRS` — blocked on
   the bootstrap const-fold reorder (`fold_closure_consts` after both
   bound-read sites, `ck_driver/src/compile/mod.rs:416`/`:314`).
   **Deepened by P3's residue:** `measure_fn`'s text half (`ts` — a
   number the stream states) needs a second bounded pass over the
   stream to complete forward call rel32s, and that pass would respell
   `MAX_INSTRS` a second time. The implementer correctly refused to add
   it. Bill 1's payment now retires the flush respelling AND unblocks
   the last count walk. Its frame halves (`ns`/`w`) are not IR-stated
   and stay lawful.
2. **`(K)::usize` does not fold in a `const` initializer** (E0760) —
   same fold-timing family as bill 1.
3. **`Emit::setcc_op`'s `else { 0 }`** fallback → plan.md P7's
   total-leaf comparison code.

## Next

plan.md is under owner review. Standing order of the pivot: P1 (lexer
scan guards — independent, immediate) and P2 (delete the pure path) need
nothing; P4 (bootstrap list-of-records door) is the Rust slice that
unblocks P5. Bill 1's bootstrap fold reorder is P9's named prerequisite
and now blocks two spellings — it has become the highest-leverage Rust
slice available. The Lists agent's lane (`.worktrees/list-vertical`) is
separate; coordinate before touching stdlib Lists.

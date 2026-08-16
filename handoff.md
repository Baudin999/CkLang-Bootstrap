# Handoff — the pivot is the plan; P3 is paid (2026-08-16)

`wip_v2` carries P3 (`7148ea22`) and the corpus-selfhost oracle merge
(`11e7b7cb` — the CLAUDE.md §7 dev loop). Full gate GREEN on the P3 tree
(rotation #20, 99 targets, 1,594 tests, 0 failed); selfhost cells 230;
byte-identity 60/60. The oracle merge landed after that run — the next
slice's gate run covers the combined tree.

## Read plan.md first

**plan.md is the campaign** — fully rewritten 2026-08-16 from a
three-agent audit of `/src/cklang` (verdict: back half real, front half
demo — no parser/AST, one grammar spelled three times, types a
string-compare roster, 17 corpus-sized root caps). It is ten short
parts, P1–P10, dependency-ordered, each with file:line evidence and its
proof obligation. Every audit defect is absorbed into a part — there is
no separate debt register. Owner is reviewing; the parts as written are
the work.

- **P3 is LANDED** (`7148ea22`): displacements and the text size are
  read off the IR stream; `is_emitted`/`text_of` and four count walks
  deleted; `gcount`'s one lawful caller is `ref_probe`.
- **Open now, no prerequisites:** P1 (lexer scan guards — a live Law-4
  overrun), P2 (delete the pure path + the `eval_*` walk it forces).
- **P4** (bootstrap door: index into `List<RecordT,N>`, Rust) unblocks
  P5; then P6 (parser/arena) is the load-bearing part.

## Unpaid bills (named, none licensed)

1. **Bootstrap const-fold reorder** (`fold_closure_consts` after the
   bound-read sites, `ck_driver/src/compile/mod.rs:416`/`:314`): pays
   the `while<196617>` respelling in `Ir::flush` AND unblocks P3's one
   residue — `measure_fn`'s text half needs a second bounded stream
   pass whose `while<N>` bound must read `MAX_INSTRS`, not respell it.
   Highest-leverage Rust slice available; P9 names it prerequisite.
2. `(K)::usize` does not fold in a `const` initializer — same family.
3. `Emit::setcc_op`'s `else { 0 }` fallback → retires in P7.

## Working rules for the next agent

- Worktree per slice, merge to `wip_v2`; lead verifies gate + byte
  identity before merge. Commits small, superseded spellings deleted in
  the same commit.
- Dev loop for `/src/cklang`-confined changes:
  `./scripts/corpus-selfhost.sh` (no cargo). The GATE is still
  `./scripts/test-rotate.sh` — corpus-selfhost never substitutes for it
  (CLAUDE.md §7).
- A Lists agent is active in `.worktrees/list-vertical` — do not touch
  stdlib Lists; coordinate through the lead.

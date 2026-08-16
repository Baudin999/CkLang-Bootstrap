# Handoff — D1 and the coherence table both landed (2026-08-16)

Previous content (D1 in flight in a worktree) is superseded: the merge
happened, the gate is green, the worktrees are gone.

## State

`wip_v2` at `209d19c6` carries both plan.md campaigns that were in
flight:

- **plan.md §1 (D1)** — merged from the agent worktree: the door
  refusal (`303f1fc6`), the writable bounded collection `xs[i] with mut
  v` (`46d95ca8`), the frame/list_store seam split with the ck_lower
  cap ratcheted down (`c1fe5a9a`), Grammar.ckx re-derived (`35fa39f6`),
  the door's far side pinned (`198405a7`), and the unbounded-inventory
  re-bless (`209d19c6`) — 208 ml_othello rows re-label MutLocalShape →
  WithMutTarget/ListLayout because lowering now passes the binder; row
  set verified identical (242 == 242).
- **plan.md §2 (coherence table)** — landed directly on `wip_v2` by the
  second agent: SPAN-keyed spelling comparison (`e44bdc88`) and the one
  registry, second spelling refuses (`88943a72`, `Table.ck/.ckh`).

**Full gate: GREEN** — `./scripts/test-rotate.sh` rotation #1, zero
failures, run on the merged tree before the merge landed.

## Next

plan.md §3 — Records (selfhost vertical): Recognize learns the decl /
literal / field-access spellings, Eval computes the Σ-offset law and
registers every record type as a coherence-table row, Gen lowers
against the table's offsets. D1 and the table were its two
prerequisites; both are paid.

## Residue

- Root-level `Alloc.ck(h)`, `Floor.ck`, `LiteralDSL.ck`,
  `Operators.ck`, `Prelude.ck(h)`, `Types.ck`, `meta.stream` are
  deleted but uncommitted in the owner's tree — deletions of unknown
  origin, not made this session. Owner decides: commit as cleanup or
  restore.

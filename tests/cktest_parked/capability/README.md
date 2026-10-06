# The capability matrix

**One `.cktest` per (law, position) cell, declaring what the compiler does with
it today.** It is a lookup, not a belief: check it before asserting a
capability, and if the cell you need is missing, probe and leave the probe here.

Reconciliation is strict both ways, so a cell that starts *working* fails as
loudly as one that breaks — the record cannot drift from the compiler.

Fixture format: [`../README.md`](../README.md). The gate and its ratchets:
`src/rust/crates/ck_driver/tests/capability.rs`. Not restated here.

## A cell has two axes

**WHERE it is observed** — the optional `entry:` line — and **WHAT was
observed** — the outcome line. They are orthogonal (owner ruling #26,
2026-08-13): the entry chooses which command is asked, never what an outcome
means, and the observer always reports the real stage the compiler stopped at.

```
# capability

entry: test
lower: WithMutTarget
```

`entry: test` is the only admitted value; `run` is the implicit default and is
not writable, and a `tests:` outcome already implies the test entry. Without
it, "the `ckc test` entry, stopping before it runs" had no expressible form —
`ckc run` leaves `test fn` bodies inert, so such a cell recorded a vacuous
`runs:` — and the fact lived in prose, which is what this directory exists to
kill.

## STATUS

Every cell's first comment line:

| marker | meaning |
|---|---|
| `WORKS` | the compiler does what the language intends. A *rejection* can be WORKS — if refusing is the law, refusing correctly is working. |
| `BROKEN` | valid, intended CkLang the compiler does not deliver. The fix queue. |
| `OPEN` | recorded, but whether it is correct is an owner call the docs do not settle. |

```sh
grep -l '^// STATUS: BROKEN' tests/capability/*.cktest   # the fix queue
```

**BROKEN is authored, never computed**, because it is not derivable from the
declared outcome: `named_tuple_is_sealed_from_traits` stops at `typecheck:` and
is correct — the seal is the law — while `effect_row_is_not_checked_yet` reaches
`runs:` and is broken. Same stages, opposite verdicts.

A BROKEN cell is self-retiring: fix the blocker and it fails, printing its new
declaration.

## Two things that catch people

- **A cell may record WRONG behaviour.** "Positive examples only" is the
  *corpus* rule ([`../corpus/README.md`](../corpus/README.md)). Here, accepting
  what should be rejected is exactly what needs pinning.
- **Make cells discriminate.** Return a value only the correct behaviour
  produces. Compiling clean proves little — `let` annotations are not currently
  checked against their initializers.

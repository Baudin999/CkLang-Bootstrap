# Handoff: the back end on more-ir, 2026-10-18

Range: `6e57fd14..ec903669`, 108 commits. Work continues on branch `more-ir`.

## State

- The back end is HIR -> MIR -> Proofs -> LIR -> x86, rebuilt delete-first from `964f716b`.
- 592 cktests; 75 of them sit in `tests/not-ported.txt`, which lists 77 tests in all and shrinks as a set (`9b5cc38c`).
  The rest are green in `scripts/test.sh`.
- cka is red and ignored, around 106 violations.

## What landed

- Lists: `7d2eb15c`, `dbc738e3` locals, literals, indexed reads and writes, `for`; `c2960e49` one temporary;
  `45f02ec5` `len()`; `31c956ff` string literals; `44d20e10` append and whole-list copy; `16dd9371` one counted loop.
- Records: `ce95df14` record locals, literals and field reads; `f101de8c` lists and records compose; `ba59f050` one
  scalar place and load.
- Data and match: `061cd9ec` data values and `is`; `a7b50601`, `7d9fa1d5` match on numbers, variants and records;
  `6e31a68c` one test chain, one bind; `55e2f189` a second word index refused.
- Calls and aggregates by pointer: `1a2c5369` parameters, `ef24a134` results through the caller's pointer,
  `bb235c54` strides x86 cannot scale; `6371fc76` one rule passes a value.
- Generics and instances, the checker owns them: `0dc205de`, `89c4e6c1`, `d4736c53`, `37d7d4ce`, `5fa778d5`,
  `7f7aa4e2`, `4bfa833c`; `8eb99c61`, `10fb35ac` FunctionState only reads the checker, Frame builds.
- Fixed-size lists with zeroed slots: `a40c0e69` any slot inside the capacity, unwritten reads zero; `dd701a26`,
  `0409d12e`, `6a087db2` writes keep their path, grow outermost first, append checks once.
- Order and temporaries: `0347560a` `ckc memory`, one slot per temporary; `13aca37d` left to right; `6e0c3ce2`,
  `671f8902`, `87eacbf6`, `97b210fc`, `e7e8c37e`, `0656af27`, `60fadd32` fewer temporaries and block copies.
- Mutation spelling `mut x with v`: `79313b7f`, E0152 for `x with mut v`; `d8676b67` parked tests and grammar.
- Regions: `9d1ff135` field-list writes; `7fdab547` `mut { }`; `6b6f3348` `mut p { }`; `41aa4800`, `dca49bea`,
  `fa708992`, `a43fc32d`, `1a4f3f29` `mut for` (E0772, E0785); `c811ff7a` one write statement; `e3b7826d`,
  `f430b353` region locals free, in-place fills; `b66fe922` the checker resolves each write's local.
- Unused mut: `16086449` a `let mut` no write changes is E0784.
- Lambdas and comprehensions: `40443ebe` a lambda runs as its own instance; `f421a967` comprehensions;
  `35410bef` the call graph answers each instance.
- Parameter limit: `4b81197a` E0790, a call of more words than the registers hold.
- Proofs and `ckc flow`: `3f264071` a MIR pass proves checks and removes them; `240d3146` intervals inside the word;
  `6dc356bb` run-time tests take parameters; `a4b1ec86` one place removes a check, reasons apart from ranges.

## The owner's rulings this session

- One slot per temporary: `one-slot-per-temporary`.
- Evaluation runs left to right: `left-to-right-order`.
- `ckc flow` is a prover, not a tracer: `flow-is-a-prover`.
- One flow line per proof claim: `flow-proof-lines`.
- `ckc flow` lists proofs only: `flow-lists-proofs-only`.
- A write is `mut target with value`: `mutation-spelling`.
- A list's shape is fixed while it is used: `list-shape-fixed-while-used`.
- Any slot inside the capacity may be written: `write-anywhere-in-bounds`.
- An unwritten slot reads the zeroed shape: `unwritten-slot-is-zeroed-shape`.
- `with` writes in place: `with-is-in-place`.
- A `mut for` may replace the list it walks: `mut-for-replaces-walked-list`.
- A region's own locals are free: `region-locals-are-free`.
- A `mut for` writes its element in place: `mut-for-element-in-place`.

Standing:

- Replace outright, never beside: `replace-not-beside`.
- Every refusal has an error code.
- Never loosen a gate or `src/architecture.toml`.
- cka is not a guide: `cka-only-if-better`.
- "quality is non optional".

## How we work

- A vertical slice pinned by cktests, then a fresh read-only reviewer; its findings are the next slice.
- One worker at a time, each in its own worktree, landing on `more-ir` by rebase and fast-forward.
- The brain runs brain-ready before every worker.
- Workers keep the CPU guard: builds only through `scripts/test.sh` or `scripts/dotnet-guard.sh`.

## Queue

In this order.

1. Inlining and folding as MIR passes with a report of their own, not `flow`. Rename the 68 not-ported tests' old
   inlining `flow` lines to that report's verb, then make them pass.
2. The memory lines that pin inlined frames.
3. Proof reasons settled in a second pass. Today a proof may cite too few reasons, never a wrong one.
4. Nested runtime indexing: `rows[i][j]` is refused with E0779.
5. A u64 leaf.
6. Port the 24 parked old-stdlib files that use `x with { … }` as an expression.
7. The 1-byte Bool against `ckc-word-slots`. Open, the owner's.

## Known gaps

- Leftover worktrees, not removed: `git worktree list` shows 16 under `.claude/worktrees/agent-*`, plus
  `.claude/worktrees/console-stdlib` and `.worktrees/merge-stage`.

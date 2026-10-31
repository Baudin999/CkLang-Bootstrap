# Handoff, 2026-10-31 evening

The open agent's state for the next session on CkLang-Bootstrap. The default branch is `master` (the old `more-ir`, renamed).

## Landed on master today, each validated, gate green (821 of 846; the 25 failing are the not-ported list)

| What | Commits |
|---|---|
| Unions `A or B`, landed as built: a block with no value answers Unit | bb6eacd0 |
| Char end to end: literals with one escape reader shared with strings, Char its own type, match over Char, coercion out of it | ae8c9cdb, 52654ed7, 9fa66d2c |
| Narrowing: `::<T>` holds where the proofs show it fits, refused E0840 where they cannot, never checked at run time | 470fc7e0, 055290e0, ab5de45c |
| `ckc check` runs the one pipeline to LIR and reports everything the build does; E0840 says never fits or may not fit | e1af2e11, df62b1f0 |
| Decimal slice 1: `Decimal<places: Size>` over i64 units, value parameters marked by their type, `+ - * Int` and comparisons, literals, a newtype's representation only inside its declaring package (E0824) | bdb8193b, e4f48257, cf563c40, 7f359b46 |
| The proofs know a Char lies from 0 to U+10FFFF by its type | 6219e4f4, 0c37ba92, 8c939066, ff70b6f2 |
| Decimal slice 2: `Decimal<a> * Decimal<b>` is `Decimal<a + b>`, sums of value parameters in types | e09f492c, 7267a587 |

Taken error codes: E0792 to E0812, E0820 to E0826, E0840, E0907, E0908. E0802 is deleted.

## Owner decisions today, in the graph

Foundations first, every slice end to end with memory checked and proofs shown (personal `vertical-slices`). `2.` is a decimal and a fraction takes its slot's type (`float-literal-dot-then-name`). Decimal's product is exact, no `/`, no cap on places (`exact-decimal-numbers`). Narrowing by proof (`lossy-is-named`). Value parameters marked (`value-parameter-marked`). Monomorphisation stays in the checker's call graph until the fundamentals are done.

## Waiting on the owner

- Three writes in brain's window: `newtype-representation-in-its-package`, `char-is-a-scalar-value`, and the personal `vertical-slices` edit. Their decisions are made and built.
- Decimal slice 3 needs a design: may a body read a value parameter as a value (recommended: yes, folded at each instance); how a method takes one, `d.truncate(1)` with a known Size argument recommended over `d.truncate::<1>()`, which collides with coercion; `round`'s tie rule, half to even recommended.
- A type's sum chains without parentheses, `a + b + c`, while expressions refuse chaining one operator: keep or refuse.
- The named step answering `Option<T>` for a narrowing the proofs cannot place needs a spelling.
- The contradictions in the graph: `effect-before-arrow` and `signature-reads-like-a-story` use `Panic` and `throw`; the trap's catch-all arm against no `_` over a closed type; the actor crash nodes against `defer`; no node yet for `defer` or the `Error` trait. `no-green-list` needs the owner's why.
- Literal claims, Money first, are a design session before any builder.

## Next tasks, in order

1. Decimal slice 3 once the owner answers.
2. Small gaps: `Pair<u8, Int> { ... }` with written type arguments does not parse; "declares the type parameter twice" has no code; a record literal with an unknown field reports twice; a Unit parameter is passed as an address; proof precision for a counter landing exactly on its type's top, a swap of two locals, a counter reset on some passes.
3. Then trap, raise and defer, and effects and output, with the owner.

## Lessons

- A validator's first fast-forward onto the primary is sometimes refused by the harness; resuming it to retry has worked every time.
- Read every idea node named by the user in an area before writing a brief: a brief once contradicted `value-parameter-marked`.
- Parallel builders get disjoint error-code ranges in their briefs.

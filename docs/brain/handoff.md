# Handoff, 2026-11-01

The open agent's state for the next session on CkLang-Bootstrap. The default branch is `master`.

## Landed today, each validated, gate green at 869 of 869, nothing skipped

| What | Commits |
|---|---|
| The suite runs N of N: `tests/not-ported.txt` and its ratchet gone; call-pass tests in `tests/cktest_parked`, the two examples in `tests/examples_parked` | 5155a887, 54129a63 |
| A match over a data type has no `_` arm, E0827 | f439d276..b4293211 |
| Written record type arguments, E0813, E0814 for an unknown field reported once, a Unit parameter passes nothing | 08ba0192 |
| Tests that a variant match inside a type arm is closed | a6bc86c4 |
| List slice 1: occupancy bits, `len()` the slots, `pos()`, append, `clear`, loops skip holes, `String` is `List<byte, N>` | f391c046, ff9bf65b, b8dcae89 |
| `List<U, n>` and `String<n>` take a value parameter; a guard names traits only, E0850, E0851 | 024c28fa, 9dca0b64, 1a72b219 |
| List slice 2: `xs[i]` answers `Option<T>`, an append works out its elements first, no clear of a walked list, `clear` in a region, x86-64-v3 | b114875b, 70013647, d96e6098 |

Taken error codes, added today: E0813, E0814, E0827, E0841 to E0846, E0850, E0851.

## Owner decisions today, in the graph

Traits are fundamentals; trap, raise, defer and effects are one layer above (`fundamentals-before-call-pass`). A
guard names traits only (`guards-name-traits-only`). The list model's loops, mutation spelling and append order
(`list-model`). The wildcard rule with clear examples (`no-wildcard-over-closed-type`). The owner said no to an
exception for scalar unions in the guards node; the floor's scalar-union guards stay as the code has them.

## Waiting on the owner, open since 2026-10-31

- The write `newtype-representation-in-its-package` never landed; its pending write was swept. The decision is made
  and built (E0824); stage it again. `char-is-a-scalar-value` and the personal `vertical-slices` edit landed.
- Decimal slice 3 needs a design: may a body read a value parameter as a value (recommended: yes, folded at each
  instance); how a method takes one, `d.truncate(1)` with a known Size argument recommended over `d.truncate::<1>()`,
  which collides with coercion; `round`'s tie rule, half to even recommended. Ask one at a time, with code.
- A type's sum chains without parentheses, `a + b + c`, while expressions refuse chaining one operator: keep or refuse.
- The named step answering `Option<T>` for a narrowing the proofs cannot place needs a spelling.
- Contradictions in the graph: `effect-before-arrow` and `signature-reads-like-a-story` use `Panic` and `throw`; the
  trap's catch-all arm against no `_` over a closed type; the actor crash nodes against `defer`; no node yet for
  `defer` or the `Error` trait. `no-green-list` needs the owner's why.
- Literal claims, Money first, are a design session before any builder.

## The fundamentals that remain

- List `==` and showing a string, which skips holes. The owner agreed they are a separate small task.
- Nested patterns, `Some(Circle { c })`, do not parse.
- Mutual recursion is refused (`checker/CallGraph.cs`).

## Lessons

- Read the owner's nodes before writing a brief and before asking: three of today's five questions were already
  answered by `left-to-right-order`, `list-shape-fixed-while-used` and `decide-dont-ask`.
- Ask one question at a time, in plain words with code; the owner cannot track a list.
- A builder never wraps the repo's guard in a lock of its own: the guard takes a build slot itself.

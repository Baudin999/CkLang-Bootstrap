# Traps — stdlib

Declared gap between the stdlib compiled **standalone** (as its own closure,
`app_root == stdlib_root`, no app) and today's front-end. One `### <File>`
heading per module file; each ```trap block uses the `.cktest` `# trap` grammar
(`E####: line, col`, 1-based). Reconciled strict-exhaustive both ways by the
corpus harness (`ck_driver/tests/corpus.rs`).

**The stdlib is RESOLUTION clean — no traps.** (Typecheck is a separate
surface this harness does not read; see the last section.)

The one former trap (Bootstrap's
`Main::Main::spawn()` naming the app-provided entry actor, E0301 when compiled
standalone) ratcheted away with the §2a actor desugar: the entry is now a pair
of turbofish-pinned qualified trait calls (owner topology 2026-07-24) —
`Actor::start::<Supervisor::Supervisor>()` starting the Supervisor actor (its
pin resolves in the stdlib itself) and `Spawn::spawn::<Main::Main>(sup)`, the
one spawn law, whose callee is a trait head (skipped by value resolution) and
whose `Main::Main` pin resolves only in an actor app's closure — compiled
standalone it stays honestly un-typed (fail-soft), and at app-compile time the
driver settles it through the coherence row the app's generated
`impl Spawn<Main>` registered. This is still the actor entry contract, not a
stdlib defect — an actor app must supply `mod Main` · `actor Main`.

## Typecheck (8 errors, re-measured 2026-08-18)

Not reconciled by any harness — the blocks above cover resolution only.
Reproduce with `ckc sizes tests/corpus/stdlib`.

```
E0751 x8   Types.ck:350, 391, 468, 529, 537, 548 (+2 sharing those spans)
           parameter 1 of impl method `from_literal` has type `(| … |)`,
           but the trait declares `Captures` (under this impl's type arguments)
```

Every one is the same row: `Literal<T>`'s `from_literal` declares its parameter
as `Captures`, and each concrete `impl` — `Color`, `Money`, `Geo`, `TimeSpan`,
`Date`, `Time`, `DateTime` — spells that parameter as the NAMED TUPLE its own
pattern captures (`(| whole: i64, cents: i64 |)`, `(| y: i64, mo: i64, d: i64 |)`,
…). Both spellings are intended: `Captures` is the trait-level name for
"whatever this literal's pattern captured", and the impl's named tuple is that
same thing at a concrete literal. What is missing is the substitution that makes
them one type at the impl's type arguments, so the arity/shape check compares a
concrete tuple against an unsubstituted trait parameter and refuses.

It costs nothing today because no app calls `from_literal` by hand — the literal
DSL routes through the matcher — which is exactly why it went unnoticed: the
stdlib's own `ckc sizes` was not being read.

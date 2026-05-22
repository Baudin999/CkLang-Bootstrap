# Assert

`assert(predicate)` is one of the four failure primitives in CkLang. It exists to guard against **invalid state** — situations where the code reaching a particular point means the program's logic is broken, not that something went wrong in the world.

The four details previously deferred from the v0 sketch — the recognized predicate set, the release-mode behavior (which subsumes what had been called "soft-vs-hard"), the two-form syntax, and placement — are locked as of 2026-05-22. The relevant sections below have the contracts.

## The load-bearing distinction: type systems verify code, asserts verify data

A type system verifies that the **code** is consistent — that operations are applied to compatible values, that function signatures match call sites, that invariants encoded in types are preserved. It verifies *code*.

A runtime assertion verifies that the **data** is consistent — that what the program is actually working with matches what the program *expected* to be working with. Databases get restored to old states. Networks drop bytes. Files get corrupted. Forms submit garbage. Concurrent updates race. The type system cannot catch any of that.

```
fn read_person() -> Person effect Db, Panic {
  p = Db::find_first()                    // type says last_name: String (non-empty)
  assert(p.last_name != EmptyString)      // assert: the actual data matches the type's promise
  p
}
```

The type system says `last_name: String`, so `EmptyString` shouldn't be there. But the database, network, restore process, or memory corruption might disagree. The assert is how runtime data is checked against the static contract.

This is why assert is a separate primitive — it catches a class of error the type system **cannot** find. *"We will not have a type for every value."* Refinement types like `NonZero<Int>` are off the table; runtime assertions fill that gap.

## Where it fits in the four-failure-modes taxonomy

CkLang separates four categories of failure (see [principles.md](principles.md#four-failure-modes-four-primitives)):

| Bucket | What it means | Primitive |
|---|---|---|
| Happy | normal flow | implicit return |
| Unhappy (error) | expected failure the caller handles | `or X` + `catch` |
| Invalid state | logic is broken; data doesn't match the contract | `assert` |
| Exception (panic) | catastrophic, unforeseen | `Panic::raise` with `Exception::*` payload |

Each bucket gets its own affordance because each is a different concern. The assert bucket is what runs the gap between "type system says" and "data actually is."

## What `assert` does mechanically

```
assert(l.length > 0)
```

desugars roughly to:

```
if not (l.length > 0) {
  Panic::raise(AssertFailed { predicate: "l.length > 0" },
               "assertion failed: l.length > 0 at <file>:<line>")
}
```

The compiler special-cases `AssertFailed` as a payload type that **never** participates in `or`-surface propagation. Asserts share the `Panic` transport with everything else (one mechanism), but the payload is invisible to the static signature tracking (see [errors.md](errors.md#three-visibility-tiers-for-payloads)).

After a successful assert, the compiler narrows types in the continuation. The recognized predicate set splits cleanly into two halves matching the language's type / value boolean-operator separation:

**Type-level predicates** — narrowing rules use the type-level boolean operators `is`, `is not`, `or`:

- `assert(x is T)` — narrows `x` to `T`.
- `assert(x is not T)` — narrows `x` to the residual after removing `T` from its union.
- `assert(x is T or x is U)` — narrows `x` to `T or U` (type-level `or`).
- Sum-variant discrimination falls out of the above: `assert(x is Some(_))` narrows `x` to `Some<_>`.

**Value-level predicates** — narrowing rules use the value-level boolean operators `==`, `!=`, `||`:

- `assert(s != EmptyString)` — narrows `s: String or EmptyString` to `String`.
- `assert(s == EmptyString)` — narrows `s` to `EmptyString`.
- `assert(l.length > 0)` and other length comparisons against literal bounds — make `[]` (and other too-short) match arms unreachable.
- `assert(p || q)` — **does not narrow.** The compiler does not know which side held.

**`not` is type-level only.** It only appears in the `is not` form. `assert(x is not T)` is valid; `assert(not (x is T))` is a compile error — `not` is not a value-level operator. Value-level negation goes through `!=`, or by rewriting the predicate. The strict split — `is, not, or` for types; `==, !=, ||` for values — eliminates a class of "which kind of operator did you mean?" errors and keeps the narrowing-recognizer finite.

**Combining narrowing predicates: sequential asserts.** Multiple invariants are checked by sequential `assert` statements, not by boolean-AND'ing them into one predicate. Each assert narrows independently; narrowings compose downstream:

```
assert(s != EmptyString)
assert(l.length > 0)
// s narrowed to String; l narrowed to non-empty.
```

This matches the imperative-code preference: one fact per line, each line's effect visible at the line. Predicates outside the recognized set still execute at runtime and fail the assert if false; they simply do not narrow.

## The "use assert instead of panic" smell

If you find yourself raising an error type that the caller realistically cannot handle — `ListErr::NonEmpty` from a function that was supposed to receive a non-empty list — you have written a panic where you should have written an assert.

```
fn first<T>(l: List<T>) -> T {
  assert(l.length > 0)
  match l {
    [x]       -> x
    [x, ..xs] -> first(xs)
  }
}
```

After the assert, the compiler knows `l` is non-empty; the `[]` pattern is unreachable; the function's return signature drops `or ListErr::NonEmpty`. The total function falls out of the assert at the boundary.

A v1 lint rule enforces this: raising a payload type that encodes an invariant violation rather than a real error is a code smell. The fix is to assert the invariant.

### Bounded-resource example

Game engines and embedded systems frequently have bounded resources — object pools, fixed-size buffers, capped sequence counters. The type system can't track sizes, but asserts can:

```
fn add_to_pool<T>(pool: Pool<T>, item: T) -> Unit {
  assert(pool.size < pool.max_capacity)
  pool.add(item)
}
```

If the assert fires, the pool overflow has been caught at the violating call. Without the assert, the bug would surface as silent corruption or a downstream crash whose cause is unclear.

## Three lifetimes

Asserts have effects at three points in a program's life:

- **Compile time** — the compiler uses every assert to narrow types in its continuation (see [Recognized predicates](#what-assert-does-mechanically) above). The narrowing is the *structural* benefit — it shapes function signatures and eliminates impossible match arms. It applies *regardless of build mode* and has no runtime cost; the work is done by the time codegen runs.
- **Dev, test, and debug modes** — the runtime check executes. Failing asserts raise `Panic` with an `AssertFailed` payload (see [errors.md](errors.md)), the actor's supervisor sees the crash, and the meta-substrate emits an `AssertEvaluated` event. The AI consuming the substrate gets the full envelope with hint, source location, and the `narrowed` list in real time. This is where the AI's verify-and-adapt loop reads asserts.
- **Release mode** — **the runtime check is stripped.** The compile-time narrowing stays — that work was baked into the emitted code at compile time — but the assert statement itself produces no instructions. Release builds pay nothing for an invariant the AI iteration loop already verified in dev/test.

The strip-in-release decision is intentional. The AI's verify-and-adapt loop runs in dev/test, where every assert event flows through the meta-substrate. Once the program ships, the type system has the contract baked in via the narrowing the assert proved at compile time; re-running the same check at every call site in production would be wasteful. This matches the `debug_assert` posture from Rust, C++, and Zig — extended with the narrowing benefit that no other language offers.

If you need a check that runs in release, you have stated something different from an invariant — it is a real possibility you want to handle, which means it is a typed error (`Panic::raise` with the payload appearing in the function's `or` surface). That is the four-failure-modes split working as designed.

## Asserts and the meta-substrate

In dev / test / debug, every assert evaluation emits to the meta-substrate (see [principles.md](principles.md#the-two-substrate-runtime)) — pass or fail. The `narrowed` field on the `AssertEvaluated` event tells the AI what types tightened after the assert, which the AI uses for spec inference. In release, no event is emitted because the assert is not in the binary; the canonical emission table for `AssertEvaluated` lives in [meta-substrate.md](meta-substrate.md#mode-based-emission).

There is no "soft assert" — a non-control-transferring variant for telemetry-only checking. The earlier design sketch had one, motivated by use cases like "gather telemetry on suspected invariants" and "gradually roll out new contracts." Release-strips makes that distinction unnecessary: in release, every assert is already "soft" (it doesn't run at all); in dev/test/debug, the AI loop wants the hard failure so it can fix the issue. The two-mode shape — hard in dev/test/debug, absent in release — covers what soft-and-hard were trying to express.

## Catching assert failures

`AssertFailed` payloads do not appear in any function's `or` surface, so they cannot be caught by typed catches like `catch(e: Err<DbErr>)`. They are caught only by:

```
catch(e: Err<AssertFailed>) { ... }     // catches asserts specifically
catch(e: Err<_>)            { ... }     // wildcard — catches anything
```

If uncaught within the actor, the failure escalates to the actor's supervisor, whose policy applies. See [actors.md](actors.md#supervision) for supervision rules.

## Asserts shape signatures

The point of an assert at a function's boundary is not just to crash on bad data — it is to **change the function's signature**. A successful assert narrows the types of the values it touches; downstream signatures shrink accordingly.

The cumulative effect across a codebase is significant: errors that *do* propagate through return signatures become real recoverable errors, not invariant violations dressed up as errors. The `or` set in every signature becomes meaningful — every payload there represents something the caller might actually need to handle.

This is the structural reason for the "use assert instead of panic" lint: every misplaced typed-error declaration is a missed opportunity for a tighter signature.

## The two forms

`assert` accepts two argument shapes — like the `Panic::raise` overload pair, the same carve-out applied to a keyword instead of an effect operation:

```
assert(predicate)
assert(predicate, "explanation")
```

The two-argument form provides an explicit `String`-typed hint (structurally non-empty, like `Panic::raise`'s hint — see [type_strings.md](stdlib/type_strings.md)). The single-argument form derives a hint automatically from the predicate's source text and source location.

The hint that lands in the `Err<AssertFailed>` envelope is:

| Form | Hint |
|---|---|
| `assert(predicate)` | `"assertion failed: <predicate text> at <file>:<line>:<col>"` |
| `assert(predicate, "explanation")` | `"<explanation>: assertion failed: <predicate text> at <file>:<line>:<col>"` |

The explicit hint **augments**, it does not replace — the auto-derived predicate text and source location are always present. The AI consuming the meta-substrate needs both *what* failed (predicate, location) and *why* it mattered (the human-written explanation). The compiler-team-grade error message is what closes the AI's iteration loop; both forms feed it.

`assert` remains a language keyword (not an effect operation) so the flow-sensitive narrowing logic stays compiler-internal — the compiler does not need to special-case effect dispatch to recognize the narrowing predicates. It just borrows the two-form pattern that effects already use for `Panic::raise`.

## Placement

`assert` can appear **anywhere a statement is legal**: at function entry, mid-function (e.g., immediately after a `Db::find_first()` call that brings data across the static→dynamic boundary), inside loop bodies, inside match arms, inside `defer` blocks.

The narrowing benefit naturally clusters at boundaries — that is where invalid data enters — but the language does not enforce the clustering syntactically. Restricting placement to "boundary positions only" would push users to factor trivial wrapper functions just to satisfy the rule, which is overhead with no payoff. Imperative-style line-by-line invariant checks are the intended idiom.

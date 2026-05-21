# Assert

`assert(predicate)` is one of the four failure primitives in CkLang. It exists to guard against **invalid state** — situations where the code reaching a particular point means the program's logic is broken, not that something went wrong in the world.

Some details (the full recognized predicate set for narrowing, the precise soft-vs-hard policy syntax, the explicit-hint form, exact placement rules) are deferred to a later compiler-architecture pass. The principles in this document are stable.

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

After a successful assert, the compiler narrows types in the continuation:

| Predicate | Effect on continuation |
|---|---|
| `assert(s is String)` | `s` narrows from `String or EmptyString` to `String` |
| `assert(l.length > 0)` | subsequent `[]` match arms become unreachable |
| `assert(x is Some(_))` | `x` narrows to `Some<_>` |

The full recognized predicate set is deferred; the v1 baseline covers `is` checks, length comparisons, `EmptyString` equality, and sum-variant discrimination.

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

Asserts run at three points in a program's life:

- **Compile time** — when the compiler can prove the predicate from statically known inputs or already-narrowed types, the assert evaluates without runtime cost.
- **Test time** — asserts in production code execute in tests; failing asserts fail the test with the full `Err<AssertFailed>` envelope.
- **Run time** — asserts that survive compilation execute on every code path in production. They cannot be disabled — there is no `--release` flag that strips them. A contract that may or may not hold depending on the build is not a contract.

## Asserts as meta-substrate events — soft vs hard

Every assert evaluation emits to the meta-substrate (see [principles.md](principles.md#the-two-substrate-runtime)) — pass or fail. This is what makes assertions a **first-class observability primitive** rather than just a runtime check.

By default, a **failing** assert is **hard**: it transfers control through `Panic`, the actor's catch handlers run (or the supervisor takes over). An **observe-only** policy makes the assert **soft**: the failure emits to the meta-substrate but does *not* transfer control. The actor continues running with the violated invariant logged.

Soft asserts are useful for:

- Gathering telemetry on invariants you suspect but haven't yet verified
- Gradually rolling out new contracts in code paths you can't yet hard-fail
- Auditing AI-suggested invariants without crashing on every false positive

The exact policy syntax (per-site annotation? per-actor declaration? mode-based default?) is deferred. The principle is fixed: **asserts are events first, control transfers second.**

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

## What's not in this document

Deferred to a later compiler-architecture pass:

- The full recognized predicate set for flow-sensitive narrowing.
- The exact soft-vs-hard policy syntax (per-site, per-actor, per-mode).
- The explicit-hint form (`assert(p)` auto-hint vs `assert(p, "explanation")`).
- Whether asserts may be placed anywhere a statement is legal, or only at boundary positions (function entry, loop entry, similar).

These will land once the broader compiler architecture is decided. The principles here — separate primitive, data-verifies-not-code, substrate-event-first, narrows-signatures — are stable.

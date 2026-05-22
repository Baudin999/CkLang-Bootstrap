# `effect Time` — clock and sleep

**Status: Sketched.** Operation contracts are pending the standard-library design pass (see [../effects.md](../effects.md#standard-effect-set) and [../../todo.md](../../todo.md)).

## Role

`Time` is the capability for reading the system clock and sleeping. A function that observes the current time or pauses execution must declare `effect Time`. This makes time-dependence visible in signatures — the AI reading a function with `effect Time` knows it is non-deterministic with respect to wall-clock time.

## Operation surface (sketched)

Per [../effects.md](../effects.md#standard-effect-set):

```
effect Time {
  fn now()        -> Instant
  fn sleep(d: Duration) -> Unit
}
```

The full sketch will likely include:

- **Monotonic** vs **wall-clock** distinction. `now()` returning wall-clock; a separate `mono()` for monotonic readings used for elapsed-time measurement.
- **Time-zone** handling — likely as a pure type-level concern operating on `Instant` rather than an operation on `Time`.
- **Calendar** operations (`year`, `month`, `day`, formatting) — also on `Instant`, not on `Time`.
- **Sleep until an `Instant`** (`sleep_until`) in addition to sleep-for-a-`Duration`.

Exact surface lands in the stdlib design pass.

## Value types

The value types `Duration` and `Instant` are documented separately:

- [type_duration.md](type_duration.md) — a length of time.
- [type_instant.md](type_instant.md) — a point in time on the system clock.

The literal syntax `30s`, `500ms`, etc. produces `Duration` values.

## `Time` vs `Async`

`Time::sleep` and `Async::delay` overlap in spirit. The current design separates them:

- **`Time::sleep`** is "pause this actor for at least D, blocking the actor's loop." Real wall-clock time passes.
- **`Async::delay`** is "yield, and resume me after D has elapsed." It is an awaitable point in the actor's execution. See [effect_async.md](effect_async.md).

Whether both survive in v1, or whether one absorbs the other, is part of the stdlib design pass. Tentatively both stay — they answer different needs (`Time` for "I genuinely want to block here"; `Async` for "I want to yield to the runtime and resume later").

## `Time::now()` returns `Instant`

This is locked at the type-existence level (see [../types.md](../types.md#standard-stdlib-types)). The exact `Instant` shape is pending — see [type_instant.md](type_instant.md).

## What is locked

- **Existence.** `Time` is in the standard effect set.
- **Role.** Clock reading and sleeping.
- **Operation *names*.** `now`, `sleep` at minimum.
- **`Instant` and `Duration` exist** as stdlib types (see [type_instant.md](type_instant.md) and [type_duration.md](type_duration.md)).
- **Duration literals.** `30s`, `500ms`, etc. produce `Duration` (see [../syntax.md](../syntax.md) once finalized, and [type_duration.md](type_duration.md)).

## What is pending design

- **Full operation set.** Monotonic clock, sleep-until, time-zone retrieval, calendar operations.
- **Determinism in tests.** The `test` block for `Time` must be deterministic — likely `seed fn advance(d: Duration)` and `seed fn set_now(i: Instant)` to control the mock clock. The full surface is pending.
- **`Async` boundary.** See above.

## Provider

`mod SystemTime provides Time` is the expected production provider. A `mod FixedTime provides Time` is the obvious test mock; the bundled `test` block in the effect declaration is the default.

## See also

- [type_instant.md](type_instant.md), [type_duration.md](type_duration.md) — the value types.
- [effect_async.md](effect_async.md) — `Async::delay` vs `Time::sleep`.
- [../effects.md](../effects.md) — effect mechanics.

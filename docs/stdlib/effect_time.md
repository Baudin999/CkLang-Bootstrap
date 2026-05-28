# `effect Time` — clock and sleep

**Status: Locked** (2026-05-26). The operation set, the two-clock model
(`Instant` wall-clock + `MonoInstant` monotonic), the fake-clock mock, and the
`Async` boundary are settled here. The **calendar/time-zone/formatting layer**
(a `DateTime` design built on `Instant`) is deliberately **Pending** — it is a
separate, larger design — see [What is pending design](#what-is-pending-design).

## Role

`Time` is the capability for reading clocks and sleeping. A function that
observes the current time or pauses must declare `effect Time`, making
time-dependence visible in the signature: the reader (human or AI) knows the
function is non-deterministic with respect to the clock.

`Time` is a **leaf effect** — its production provider (`mod SystemTime provides
Time`) bottoms out in OS clock syscalls, not other CkLang effects. So it
declares **no `permits` clause** (leaf-only budget), and a build normally has a
single provider, so it **resolves with no config** — the same sole-implementation
path as [`File`](effect_file.md#providers-and-resolution), unlike `Log`.

## Contract

```
effect Time {
  /// <summary>The current wall-clock time. Subject to NTP / leap adjustments.</summary>
  fn now()  -> Instant

  /// <summary>A reading of the monotonic clock, for measuring elapsed time. Never goes backward.</summary>
  fn mono() -> MonoInstant

  /// <summary>Block this actor for at least `d`. Real wall-clock time passes.</summary>
  fn sleep(d: Duration) -> Unit

  /// <summary>Block this actor until the wall clock reaches `at` (no-op if already past).</summary>
  fn sleep_until(at: Instant) -> Unit

  test { ... see "The fake-clock mock" below ... }
}
```

### The two clocks — and why they don't mix

`now()` and `mono()` read **different clocks**, and the type system keeps them
apart:

- **`now() -> Instant`** is the **wall clock**: calendar time, for timestamps,
  log lines, persistence, anything a human reads. It can jump — forward or
  backward — when the system clock is adjusted (NTP, leap second, manual set).
- **`mono() -> MonoInstant`** is the **monotonic clock**: a steadily-increasing
  reading with no calendar meaning, for measuring elapsed time *within* a
  process. It never goes backward.

Measuring an interval correctly uses `mono`:

```
fn time_it() -> Duration effect Time {
  let start = Time::mono();
  do_work();
  Time::mono() - start          // a Duration, never negative, immune to NTP steps
}
```

`MonoInstant - MonoInstant -> Duration`; `Instant - Instant -> Duration`; but
`Instant - MonoInstant` is a **compile error** — the two clocks are
unit-incompatible, the same way `Duration * Duration` is. This is the payoff of
two visible types over one type with hidden monotonic semantics: the wrong
combination cannot be written. See [type_instant.md](type_instant.md) and
[type_duration.md#relationship-to-instant-and-monoinstant](type_duration.md#relationship-to-instant-and-monoinstant).

### `sleep` blocks; `sleep_until` uses the wall clock

`sleep`/`sleep_until` **block the actor's loop** — real time passes and the
actor processes no messages meanwhile. `sleep_until(at)` targets a *wall-clock*
`Instant`, so a forward clock step can make it wake early and a backward step
late; for "resume after exactly D regardless of wall jumps," compose with
`mono` or use `sleep`.

## `Time` vs `Async`

`Time::sleep` and `Async::delay` overlap in spirit; the boundary is
deliberate and stays as the [original sketch](../effects.md#standard-effect-set)
drew it:

- **`Time::sleep(d)`** — *block* this actor for `d`. The receive loop stops; the
  actor handles no messages until it wakes. Use it only when you genuinely want
  the actor to halt (a `Singleton` poller with no mailbox traffic).
- **`Async::delay(d)`** — *yield* to the runtime and resume after `d`, leaving
  the actor responsive. This is the actor-friendly wait, and the one most code
  should reach for. It lives in [`Async`](effect_async.md), still **Pending**.

Both survive: they answer different needs. `Time` does not depend on `Async` —
its `sleep` is the honest blocking primitive, and `Async::delay` is layered
above the runtime scheduler when that design lands.

## The fake-clock mock

The whole point of routing time through an effect is that **tests control the
clock**. `Time`'s mock is a fake clock: `now`/`mono` read controllable state,
and `sleep` *advances* that state instantly — **no real waiting** — so
time-dependent code runs deterministically and fast.

```
test {
  state {
    wall:   Instant     = Instant::from_unix_seconds(0),  // the wall clock
    steady: MonoInstant = MonoInstant::origin(),          // the monotonic clock (arbitrary zero)
  }

  fn now()  -> Instant     { wall }
  fn mono() -> MonoInstant { steady }

  // sleeping advances BOTH clocks and returns immediately — simulated time,
  // not real time, so a test that "sleeps an hour" is instant.
  fn sleep(d: Duration) -> Unit {
    wall   = wall + d;
    steady = steady + d;
  }

  fn sleep_until(at: Instant) -> Unit {
    match at > wall {
      true  -> { steady = steady + (at - wall); wall = at }
      false -> ()                                  // already past: no-op
    }
  }

  seed fn set_now(i: Instant)  -> Unit { wall = i }                  // pin the wall clock
  seed fn advance(d: Duration) -> Unit { wall = wall + d; steady = steady + d }
}
```

A test names `(t: Time)` to get a fresh fake clock; any `seed fn`s declared on the `Time` mock run automatically before the test body to position the clock (the precedence-marker rule — see [../effects.md · the test block](../effects.md#the-test-block)). The test exercises code and inspects by reading `t.wall` / `t.steady` directly — no accessor ([../effects.md](../effects.md#mocks-as-parameters)). Code under test that calls `Time::sleep(1h)` advances the mock an hour with zero real delay, so a timeout or retry-backoff path is fully testable. The monotonic clock advances in lock step, so elapsed-time logic is deterministic too. **The test never calls `t.seed.X` to manipulate the clock** — setup runs automatically before the body; `seed` is a hard keyword reserved for the declaration modifier (locked 2026-05-28; the earlier `t.seed.set_now(...)` doc pattern was design drift).

## What is locked

- **Four operations**: `now`, `mono`, `sleep`, `sleep_until`.
- **Two-clock model**: `Instant` (wall) and `MonoInstant` (monotonic), which the
  type system refuses to mix.
- **`sleep`/`sleep_until` block** the actor; the `Async::delay` yield boundary is
  documented and both survive.
- **`Time` is a leaf effect** — synchronous, no `permits`, single provider
  (`SystemTime`) → config-free resolution.
- **The mock is a fake clock** where `sleep` advances simulated time instantly.

## What is pending design

- **Calendar / date-time API.** Year/month/day, week-of-year, time-zone
  conversion, parsing, and formatting — built on `Instant` plus a `TimeZone`
  value. Whether it is a `DateTime` type, methods on `Instant`, or a `Calendar`
  module is a separate design. See [type_instant.md](type_instant.md#calendar-operations).
- **Duration literal grammar.** The suffix set is locked; composites (`2h30m`)
  and fractional (`1.5s`) forms are finalized in [../syntax.md](../syntax.md) and
  [type_duration.md](type_duration.md).
- **`Async` itself** — `Async::delay`/`tick` and the scheduler that makes
  yielding waits work. Still Pending ([effect_async.md](effect_async.md)).
- **Monotonic origin semantics across restarts.** `MonoInstant::origin()` is
  process-local and arbitrary; whether replay/record pins it is a runtime concern.

## See also

- [type_instant.md](type_instant.md) — `Instant` (wall) and `MonoInstant` (monotonic).
- [type_duration.md](type_duration.md) — `Duration`, its literals, and the affine arithmetic.
- [effect_async.md](effect_async.md) — `Async::delay` vs `Time::sleep`.
- [effect_file.md](effect_file.md) — the other leaf, single-provider effect; `Metadata.modified` is an `Instant`.
- [../effects.md](../effects.md) — effect mechanics.

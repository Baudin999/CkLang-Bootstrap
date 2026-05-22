# `Duration` — a length of time

**Status: Role and literal syntax locked; operation surface pending.**

## Role

`Duration` is the type for a length of time — the *interval between two `Instant`s*, the *amount you pass to a sleep*, the *period of a tick*. Locked in [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types).

A `Duration` is *not* a `Number`. Multiplying a `Duration` by a scalar gives a `Duration`; multiplying two `Duration`s gives a compile error. This unit-safety is the point of having a distinct type.

## Literals

`Duration` has dedicated literal syntax:

| Literal | Meaning |
|---|---|
| `1ns` | one nanosecond |
| `1us` | one microsecond |
| `1ms` | one millisecond |
| `1s` | one second |
| `1m` | one minute |
| `1h` | one hour |
| `1d` | one day |
| `30s`, `500ms`, `2h30m` (sketch) | combined forms — exact rules pending |

The literal syntax is locked in spirit (`30s`, `500ms` appear across the docs); the precise grammar — what suffixes are accepted, whether composites like `2h30m` are allowed, fractional forms like `1.5s` — is pending the stdlib design pass.

## Operation surface (sketched, not locked)

Expected operations:

- Arithmetic: `d1 + d2`, `d1 - d2`, `d * k` where `k: Int`, `d / k`.
- Comparison: `<`, `<=`, `==`, `>=`, `>`.
- Conversion to a numeric unit: `d.as_seconds() -> f64`, `d.as_millis() -> i64`, etc. — exact methods pending.
- Negative durations: pending whether allowed (useful for "before") or banned (clamped at zero).

## Relationship to `Instant`

The arithmetic between `Duration` and `Instant` is:

| Expression | Result |
|---|---|
| `Instant + Duration` | `Instant` |
| `Instant - Duration` | `Instant` |
| `Instant - Instant` | `Duration` |
| `Duration + Duration` | `Duration` |
| `Duration - Duration` | `Duration` |
| `Duration * Int` | `Duration` |
| `Instant + Instant` | **compile error** |
| `Duration * Duration` | **compile error** |

This is the standard affine-time-type arithmetic; locked in spirit.

## What is locked

- **Existence and role** ([../types.md#standard-stdlib-types](../types.md#standard-stdlib-types)).
- **Literal syntax** in spirit — `30s`, `500ms` appear in [../effects.md](../effects.md) and across the docs.
- **Distinct from `Int` and from `Instant`.** Unit-safe arithmetic.
- **Consumed by `Time::sleep`, `Async::delay`, `Async::tick`.** See [effect_time.md](effect_time.md), [effect_async.md](effect_async.md).

## What is pending design

- **Exact literal grammar.** Composites, fractional, negatives.
- **Internal representation.** `i64` nanoseconds is the obvious default; the choice affects max-representable-duration and overflow semantics.
- **Overflow on arithmetic.** Trap (`Exception::DurationOverflow`?) or saturate?
- **Negative durations.** Allowed or banned.
- **Conversion methods.** Names and return types.

## See also

- [type_instant.md](type_instant.md) — the point-in-time companion.
- [effect_time.md](effect_time.md) — `Time::sleep(d: Duration)`.
- [effect_async.md](effect_async.md) — `Async::delay(d: Duration)`.
- [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types) — canonical role declaration.

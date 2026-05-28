# `Duration` — a length of time

**Status: Core locked** (2026-05-26) — role, signedness, overflow behavior, the
affine arithmetic, and the literal suffix set. The exact literal *grammar*
(composites, fractional) is finalized in [../syntax.md](../syntax.md); a few
conversion-method names remain pending.

## Role

`Duration` is the type for a length of time — the *interval between two
`Instant`s* (or two `MonoInstant`s), the *amount you pass to a sleep*, the
*period of a tick*. Locked in [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types).

A `Duration` is *not* a `Number`. Multiplying a `Duration` by a scalar gives a
`Duration`; multiplying two `Duration`s is a **compile error**. That unit-safety
is the point of a distinct type.

`Duration` is **signed** (like Go's `time.Duration`): a negative duration is a
real value, which is what makes `Instant - Instant` and `MonoInstant -
MonoInstant` *total* — subtracting a later point from an earlier one yields a
negative `Duration` rather than trapping. "Time until" and "time since" are the
same subtraction with opposite sign.

## Literals

`Duration` has dedicated literal syntax. The **suffix set is locked**:

| Suffix | Unit | | Suffix | Unit |
|---|---|---|---|---|
| `ns` | nanosecond | | `m` | minute |
| `us` | microsecond | | `h` | hour |
| `ms` | millisecond | | `d` | day |
| `s` | second | | | |

`30s`, `500ms`, `1h` are single-unit literals. Composite (`2h30m`) and
fractional (`1.5s`) forms — and whether a leading `-` produces a negative
literal — are finalized in the lexer grammar ([../syntax.md](../syntax.md)); the
*semantics* (a `Duration` value) are locked regardless of which surface forms the
grammar admits.

## Arithmetic and overflow

- `d1 + d2`, `d1 - d2` → `Duration`
- `d * k`, `k * d` where `k: Int` → `Duration`
- `d / k` where `k: Int` → `Duration`
- `d1 < d2`, `<=`, `==`, `>=`, `>` → totally ordered
- `d1 * d2` → **compile error** (duration × duration is not a duration)

**Overflow traps.** A `Duration` is `i64` nanoseconds; arithmetic that exceeds
that range raises a `DurationOverflow` — an ordinary
[`data DurationOverflow composes Error`](../types.md#standard-stdlib-types)
(the *panic* failure mode: the runtime surfaces it by raise rather than return,
crashes the actor, reaches the supervisor). It does
**not** silently saturate — a silently-wrong duration is exactly the kind of
hidden failure the language rejects. The representable range (~292 years) is far
beyond any realistic interval, so the trap fires only on a genuine bug.

## Relationship to `Instant` and `MonoInstant`

`Duration` is the *difference* type for both clocks (see
[type_instant.md](type_instant.md)):

| Expression | Result |
|---|---|
| `Instant + Duration` | `Instant` |
| `Instant - Duration` | `Instant` |
| `Instant - Instant` | `Duration` |
| `MonoInstant + Duration` | `MonoInstant` |
| `MonoInstant - Duration` | `MonoInstant` |
| `MonoInstant - MonoInstant` | `Duration` |
| `Instant + Instant`, `MonoInstant + MonoInstant`, `Instant ± MonoInstant` | **compile error** |

This is standard affine-time-type arithmetic, with the extra rule that the two
**clocks do not mix**: a `Duration` adds to either clock, but you cannot subtract
across clocks. Adding two absolute points is meaningless on either clock and is a
compile error.

## What is locked

- **Existence and role**; distinct from `Int` and from the instant types.
- **Signed.** Negative durations are valid; instant subtraction is total.
- **Affine arithmetic** (the tables above); `Duration × Duration` and
  cross-clock operations are compile errors.
- **Overflow traps** as `DurationOverflow` (ordinary `data DurationOverflow composes Error`), never saturates.
- **Literal suffix set** `ns`/`us`/`ms`/`s`/`m`/`h`/`d`.
- **Consumed by `Time::sleep`/`sleep_until`, `Async::delay`/`tick`.**

## What is pending design

- **Exact literal grammar.** Composites (`2h30m`), fractional (`1.5s`), and
  negative-literal surface — settled in [../syntax.md](../syntax.md).
- **Conversion-method names.** `as_seconds() -> f64`, `as_millis() -> i64`, etc.
  — the set and return types are pending.

## See also

- [type_instant.md](type_instant.md) — `Instant` / `MonoInstant`, the points these measure between.
- [effect_time.md](effect_time.md) — `Time::sleep(d: Duration)`.
- [effect_async.md](effect_async.md) — `Async::delay(d: Duration)`.
- [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types) — canonical role declaration.

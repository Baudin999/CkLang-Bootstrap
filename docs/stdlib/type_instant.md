# `Instant` and `MonoInstant` — points in time

**Status: Core locked** (2026-05-26) — the two-clock split, the arithmetic, and
total ordering. The **calendar / date-time layer** (year/month/day, time zones,
parsing, formatting) is **Pending** — a separate `DateTime` design.

CkLang has **two** point-in-time types, because the system exposes two clocks
with different guarantees, and conflating them is a known footgun:

| Type | Clock | For | Goes backward? |
|---|---|---|---|
| `Instant` | wall clock | timestamps, log lines, persistence, anything humans read | yes — NTP / leap / manual set |
| `MonoInstant` | monotonic | measuring elapsed time within a process | never |

Both are produced only by [`effect Time`](effect_time.md): `Time::now() ->
Instant`, `Time::mono() -> MonoInstant`. Neither is an `Int` or a `Duration`.

## Why two types instead of one

A single `Instant` with hidden wall/monotonic semantics (Go's approach) would
make `a - b` *sometimes* immune to clock jumps and sometimes not, depending on
how the values were obtained — invisible at the call site. CkLang prefers the
split: the clock you are on is in the type, and the compiler refuses to mix them.

```
let t0 = Time::mono();
do_work();
let dt: Duration = Time::mono() - t0;   // OK — monotonic difference, never negative

let stamp = Time::now();                // Instant (wall)
let bad = stamp - t0;                   // COMPILE ERROR: Instant - MonoInstant
                                        //   the two clocks are unit-incompatible
```

This is the same unit-safety that makes `Duration * Duration` a compile error —
see [type_duration.md](type_duration.md#relationship-to-instant-and-monoinstant).

## Arithmetic

| Expression | Result |
|---|---|
| `Instant + Duration` | `Instant` |
| `Instant - Duration` | `Instant` |
| `Instant - Instant` | `Duration` (signed) |
| `MonoInstant + Duration` | `MonoInstant` |
| `MonoInstant - Duration` | `MonoInstant` |
| `MonoInstant - MonoInstant` | `Duration` (signed; `≥ 0` when the minuend was read later) |
| `Instant ± MonoInstant`, `Instant + Instant`, `MonoInstant + MonoInstant` | **compile error** |

Both types are **totally ordered** *within their own clock* (`<`, `==`, `>`);
there is no ordering *between* an `Instant` and a `MonoInstant`.

## `Instant` — the wall clock

- **Construction:** `Time::now()` (the standard source) and
  `Instant::from_unix_seconds(s: i64) -> Instant`. Parsing from an ISO-8601
  string is part of the Pending calendar layer.
- **Conversion:** `to_unix_seconds() -> i64`. Calendar breakdowns and string
  formatting are Pending.
- **`Show`:** an `Instant` renders to a human-readable timestamp (exact format
  tracked with the calendar layer).
- Carried by the meta-substrate: every `MetaEvent` stamps an `Instant` (see
  [../meta-substrate.md](../meta-substrate.md)) and `File`'s
  [`Metadata.modified`](effect_file.md#value-types) is an `Instant`.

## `MonoInstant` — the monotonic clock

- **Construction:** `Time::mono()` only. There is no `from_unix_seconds` — a
  `MonoInstant` has **no calendar meaning**; its origin is process-local and
  arbitrary (`MonoInstant::origin()` exists for the test mock's zero, not as a
  meaningful absolute time).
- **Use:** only as a difference. `MonoInstant - MonoInstant -> Duration` is the
  whole point; it is never formatted as a date and never persisted as a
  timestamp.
- **`Show`:** renders as an opaque elapsed-since-origin reading, not a calendar
  time — useful for debugging, never for display to users.

## Calendar operations

Year/month/day, week-of-year, time-zone conversion, parsing, and formatting are
conceptually `Instant` + a `TimeZone` value. Whether that is a separate
`DateTime` type, methods on `Instant`, or a `Calendar` module is **Pending** —
it is a larger design than the clock itself and is intentionally deferred.
`MonoInstant` is never part of this layer.

## What is locked

- **Two types**, `Instant` (wall) and `MonoInstant` (monotonic), with the
  clock in the type and **no cross-clock arithmetic**.
- **The arithmetic table** above; both totally ordered within their clock.
- **`Instant` construction** via `Time::now()` and `from_unix_seconds`; to/from
  Unix seconds; `Show` to a timestamp.
- **`MonoInstant` has no calendar meaning** — difference-only, no wall conversion.

## What is pending design

- **Calendar / date-time API** (the `DateTime` layer): breakdown, time zones,
  parsing, formatting.
- **Internal representation** (Unix-epoch nanoseconds `i64` is the obvious
  default) and its overflow/range bounds.
- **`MonoInstant` origin across record/replay** — pinning it is a runtime concern.

## See also

- [effect_time.md](effect_time.md) — `Time::now()` / `Time::mono()` produce these.
- [type_duration.md](type_duration.md) — the interval type and the arithmetic.
- [type_traceid.md](type_traceid.md) — every meta event carries an `Instant` and a `TraceId`.
- [../meta-substrate.md](../meta-substrate.md) — where `Instant` stamps events.

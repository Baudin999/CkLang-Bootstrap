# `Instant` — a point in time on the system clock

**Status: Role locked; operation surface pending.**

## Role

`Instant` is the type for a point in time on the system clock. Returned by `Time::now()` (see [effect_time.md](effect_time.md)). Locked in [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types).

An `Instant` is *not* a `Duration` and *not* an integer. It is an absolute point in time. The arithmetic between `Instant` and `Duration` is unit-safe — see [type_duration.md#relationship-to-instant](type_duration.md#relationship-to-instant).

## Operation surface (sketched, not locked)

Expected operations:

- Construction: `Time::now()` (the only standard source), `Instant::from_unix_seconds(s)`, parse-from-string.
- Conversion: to Unix seconds, to ISO-8601 string, to a date-time breakdown.
- Comparison: `<`, `==`, `>` (totally ordered).
- Arithmetic with `Duration`: see [type_duration.md](type_duration.md).
- `Show` implementation for human-readable output.

## Wall-clock vs monotonic

The current sketch has `Time::now()` returning an `Instant` without specifying wall-clock vs monotonic. The expected design pass:

- **Wall-clock `Instant`** — for timestamps, log lines, persistence, anything humans read. Subject to clock adjustments.
- **Monotonic `MonoInstant`** (or similar, name pending) — for measuring elapsed time within a process. Never goes backwards.

The two-type split is preferable to a single `Instant` with hidden semantics because it makes the choice visible. The exact split (one type with a flag, two types, or one type with monotonic operations on it) is pending.

## Calendar operations

Calendar arithmetic (`year`, `month`, `day`, week-of-year, time-zone conversion, parsing) is conceptually built on `Instant` plus a `TimeZone` value. The exact API — whether it's a separate `DateTime` type, methods on `Instant`, or a `Calendar` module — is pending the stdlib design pass.

## What is locked

- **Existence and role** ([../types.md#standard-stdlib-types](../types.md#standard-stdlib-types)).
- **Returned by `Time::now()`.**
- **Distinct from `Duration` and from `Int`.** Unit-safe arithmetic with `Duration`.
- **Totally ordered** — every two `Instant`s have a comparison result.

## What is pending design

- **Wall-clock vs monotonic split.** One type, two types, or one type with monotonic methods.
- **Internal representation.** Unix-epoch nanoseconds (`i64`), or a richer representation including time-zone.
- **Calendar / date-time API.**
- **Parsing and formatting.**
- **Interaction with `TraceId`.** Whether an `Instant` is part of the meta-substrate event envelope (currently the answer is "yes, in `MetaEvent`" — see [../meta-substrate.md](../meta-substrate.md) — but the field name and shape are part of that doc).

## See also

- [type_duration.md](type_duration.md) — `Instant + Duration` arithmetic.
- [effect_time.md](effect_time.md) — `Time::now()` returns `Instant`.
- [type_traceid.md](type_traceid.md) — every meta-substrate event carries both an `Instant` and a `TraceId`.

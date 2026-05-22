# `TraceId` — correlation identifier

**Status: Role locked; encoding pending.**

## Role

`TraceId` is the correlation identifier used in `MetaEvent` envelopes (see [../meta-substrate.md](../meta-substrate.md)). Every event the meta substrate emits carries a `TraceId`. Subscribers reconstruct causality across the program by grouping events that share an ID.

Locked in [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types).

## Why a distinct type

The same reasons `Path` is a distinct type from `String`: making the correlation channel visible at the type level prevents accidental mixing with arbitrary identifier strings, and gives the runtime a place to attach correlation logic (propagation across `send`, fresh-`TraceId` on HTTP request entry, etc.).

`TraceId` is *not* a `String`. It is an opaque correlation token.

## Operation surface (sketched, not locked)

Expected operations:

- Construction: typically not by user code — the runtime mints `TraceId`s at trace-origin events (HTTP request received, top-level `Main` start, externally-injected trace propagation).
- `TraceId::fresh()` — explicit minting for a new trace boundary the program wants to define.
- Equality and display.
- Conversion to and from a string form for crossing process boundaries (OTLP, W3C Trace Context, etc.).

## How traces propagate

Tentatively:

- A `MetaEvent` emitted in actor *A* during the handling of a message from actor *B* inherits *B*'s `TraceId` for the originating message. This is what makes `MessageSent` / `MessageReceived` correlation useful (see [../meta-substrate.md](../meta-substrate.md)).
- An HTTP request entering through the `http` slot starts a fresh `TraceId` (or adopts a propagated one if the incoming request carries trace headers).
- `Main`'s entry starts a `TraceId` for the program's lifetime trace.

The exact propagation rules are part of the meta-substrate design and will be finalized in [../meta-substrate.md](../meta-substrate.md).

## What is locked

- **Existence and role** ([../types.md#standard-stdlib-types](../types.md#standard-stdlib-types)).
- **Present on every `MetaEvent`** envelope (see [../meta-substrate.md](../meta-substrate.md)).
- **Opaque to user code.** The token is not parsed or manipulated structurally; equality and display are the user-facing operations.

## What is pending design

- **Internal encoding.** 128-bit UUID, OpenTelemetry-compatible byte string, or a stdlib-specific shape.
- **Propagation rules.** Inheritance through `send`, fresh-trace boundaries, HTTP-header binding.
- **Construction API.** Whether `TraceId::fresh()` is user-callable, or only runtime-emitted.
- **Cross-process serialization.** Tied to [open question #13](../open-questions.md) on the meta-substrate wire format.

## See also

- [../meta-substrate.md](../meta-substrate.md) — primary consumer; trace correlation across the event stream.
- [effect_meta.md](effect_meta.md) — the substrate effect.
- [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types) — canonical role declaration.

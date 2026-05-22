# `Err<T>` envelope and its supporting cast

**Status: Locked.** Canonical references: [../types.md#the-errt-envelope](../types.md#the-errt-envelope) and [../errors.md](../errors.md).

This file groups the types that travel together with every `Panic::raise` in CkLang:

- `Err<T>` — the envelope wrapping every raised payload.
- `NoCause` — singleton sentinel for "no upstream cause."
- `Frame` — stack-frame element in `Err<T>.stacktrace`.
- `SourceLoc` — compile-time-injected file:line:col on errors and meta events.
- `AssertFailed` — payload type for assert-failure events.
- `Exception::*` — the built-in exception family.

## `Err<T>` — the envelope

Every raised payload travels wrapped in `Err<T>`. `T` is the typed payload — the variant the program raised — and the envelope carries the metadata that makes errors usable by humans, by tools, and by AI agents reading logs.

```
record NoCause { }                  // singleton sentinel: "no cause"

record Err<T> traits Show {
  payload:    T,
  hint:       String,               // non-empty
  cause:      Err<_> or NoCause,
  stacktrace: List<Frame>,
  site:       SourceLoc,
}
```

| Field | Set by | Purpose |
|---|---|---|
| `payload` | raise site | The typed value the program raised. |
| `hint` | raise site | A non-empty AI-readable explanation of *why* this happened. |
| `cause` | raise site (in catch scope) or `NoCause` | Chains a re-raised error back to the prior error. |
| `stacktrace` | runtime | Captured at the raise site; stops at the actor boundary. |
| `site` | compiler | The file:line:col of the raise call. |

The split between user-supplied and system-supplied fields is intentional. **The user supplies meaning; the system supplies navigation.** Neither is optional. An `Err<T>` with an empty hint does not type-check; a hint without a stacktrace does not exist.

### `Err` values are not constructed by hand

`Err` values are produced **only** by the language's failure mechanism — `Panic::raise` (see [effect_panic.md](effect_panic.md)). The system fills `stacktrace` and `site` automatically, the raise-site supplies `payload`, `hint`, and `cause`. Direct `Err { … }` literal construction is **not allowed**.

Code snippets across the docs that show `Err { … }`-shaped values are **illustrations of the envelope's runtime shape**, not call-site constructors.

### `Err<T>` traits `Show`

`Err<T>` implements the `Show` trait. The default rendering includes payload, hint, site, and a stacktrace summary — formatted for AI consumption with stable structure. Overriding the rendering is supported but rare; the canonical `Show` is what the AI reads when an error surfaces in a log line.

## `NoCause`

```
record NoCause { }
```

A zero-field record used as the "no upstream cause" sentinel in `Err<T>.cause`. The cause field's type is `Err<_> or NoCause`, so every `Err` has a cause — either another `Err` or the explicit `NoCause` value. No nullable shenanigans.

## `Frame` — stack frame

A single frame in `Err<T>.stacktrace`. Captures function name, source location, and (in `debug` mode) bound parameter values. The exact `Frame` record shape is in [../types.md](../types.md) and the [meta-substrate](../meta-substrate.md) docs once finalized; expected fields:

```
record Frame {
  fn_name: String,
  site:    SourceLoc,
  // debug-mode-only fields: bound parameter values, local variables — pending shape
}
```

Stacktraces stop at actor boundaries. A `send` from actor *A* to actor *B* is not a function call on the call stack — it is a message. An `Err` raised inside *B* does not carry frames from *A* in its stacktrace; instead, the meta-substrate's `MessageSent` / `MessageReceived` events with shared `TraceId` reconstruct the cross-actor causal chain. See [../meta-substrate.md](../meta-substrate.md).

## `SourceLoc`

```
record SourceLoc {
  file: String,
  line: u32,
  col:  u32,
}
```

The compile-time-injected file:line:col on every error envelope and every meta event. The compiler emits these literal values at every raise site, every assert site, and every `Meta::emit` site.

`SourceLoc` is a record with a stable shape — the AI uses these locations to navigate from a logged error directly back to the source line.

## `AssertFailed`

```
record AssertFailed {
  predicate: String,    // the textual predicate that failed
}
```

The payload type for assert-failure events. Special-cased: `AssertFailed` **never appears in any function's `or` surface**. When an assert fails, `Panic::raise(AssertFailed { … }, hint)` fires and the actor crashes — the supervisor handles it, not a `catch` arm. See [../assert.md](../assert.md).

## `Exception::*` — the exception family

```
data Exception {
  OutOfMemory,
  Unreachable,
  HardwareFault,
  // … more variants
}
```

The built-in exception family for **catastrophic conditions**. Variants known so far:

- `Exception::OutOfMemory` — allocation failure.
- `Exception::Unreachable` — `unreachable()` was called (see [../types.md#the-nothing-type](../types.md#the-nothing-type)).
- `Exception::HardwareFault` — division by zero, integer overflow (if trap is the policy), or other CPU-detected fault.

Like `AssertFailed`, `Exception::*` payloads **never appear in any function's `or` surface**. They are the third failure mode (catastrophic) — invisible to `or` propagation, handled by the supervisor or terminating the program. See [../principles.md#four-failure-modes-four-primitives](../principles.md#four-failure-modes-four-primitives).

The exact variant set is pending — more variants will land as the language commits to specific catastrophic conditions.

## Why these are grouped

The five types listed here are not independent — they form a coherent contract:

- `Panic::raise(payload, hint)` produces an `Err<T>` envelope.
- The envelope's `cause` is `Err<_> or NoCause`.
- The envelope's `stacktrace` is `List<Frame>`.
- The envelope's `site` is `SourceLoc`.
- Two payload kinds — `AssertFailed` and `Exception::*` — are special-cased to never appear in `or` surfaces.

A program that touches one of these touches the others. Grouping them in one stdlib reference matches how they actually compose.

## What is locked

- **`Err<T>` record shape, fields, mandatory non-empty hint.**
- **No-construct-by-hand rule.**
- **`NoCause` singleton.**
- **`AssertFailed` and `Exception::*` are invisible to `or` propagation.**
- **`SourceLoc` is compiler-injected, not user-supplied.**
- **`Err<T>` traits `Show`.**

## What is pending

- **Full `Frame` shape** in `debug` mode (which fields, when present).
- **Full `Exception::*` variant set** — more variants will be added as the runtime commits to specific catastrophic-condition detection.
- **Exact `Show` rendering** for `Err<T>` — the format is part of the formatter / output design.

## See also

- [../types.md#the-errt-envelope](../types.md#the-errt-envelope) — canonical record declaration.
- [../errors.md](../errors.md) — propagation, `catch`, defer, four-failure-mode integration.
- [../assert.md](../assert.md) — assert and `AssertFailed`.
- [../principles.md#four-failure-modes-four-primitives](../principles.md#four-failure-modes-four-primitives) — why `AssertFailed` and `Exception::*` are special-cased.
- [effect_panic.md](effect_panic.md) — the only producer of `Err` values.
- [effect_meta.md](effect_meta.md) — every raise also emits a `PanicRaised` meta event carrying the same envelope.

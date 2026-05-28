# Error values and their supporting types

**Status: Locked.** Canonical references: [../errors.md](../errors.md) and [../types.md#errors-are-data](../types.md#errors-are-data).

An error in CkLang is **just data** — an ordinary `data` value, returned in an `or` union or raised with `Panic::raise`. There is **no `Err<T>` wrapper type**. This file specifies what every error value carries and the small set of supporting types that travel with errors:

- The `Error` trait and the four fields it contributes to every error value (`hint`, `site`, `stacktrace`, `cause`).
- `NoCause` — singleton sentinel for "no upstream cause."
- `Frame` — a stack-frame element in an error value's `stacktrace`.
- `SourceLoc` — compile-time-injected `file:line:col`.
- `AssertViolation` — the bare `Error` that `Assert::guard` raises on failure.
- Catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) — ordinary `data X composes Error` types; previously grouped as `Exception::*`, family removed 2026-05-28.

## The `Error` trait

Errors are data, and what makes a `data` value usable *as* an error is the built-in `Error` trait. It is a trait whose body is **four fields** and no methods:

```
trait Error {
  hint:       String              // required — supplied at construction (the trailing arg)
  site:       SourceLoc           // provided — filled by the compiler
  stacktrace: List<Frame>         // provided — filled by the runtime (snapshot AT CREATION)
  cause:      Error or NoCause    // provided — the in-scope handled error, else NoCause
}
```

A type becomes an error by mixing the trait in with the ordinary `composes` clause:

```
data CacheErr composes Error { Miss, Expired }
```

`composes Error` **contributes** these four fields to every `CacheErr` value (mixin-style — see [traits.md · Trait fields](../traits.md#trait-fields)). This is **not** inheritance (`extends` does not exist) and **not** `with` (value-level copy-override). The `composes Error` clause is the whole mechanism; there is nothing else to write and no envelope to wrap.

`hint` is the one **required** field — its value is the mandatory trailing argument at every error construction (`CacheErr::Miss("no cache entry for key 'session:42'")`), or the `hint:` field on a named-field variant. The other three are **provided**: the system fills them, and no constructor ever writes them. Because `hint` is typed `String` (structurally non-empty — see [type_strings.md](type_strings.md)), an error with an empty hint does not type-check. Used as a *bound* (`fn f<E>(e: E) -> String where E is Error { e.hint }`), `e.hint` monomorphizes to a direct field load per concrete type — no vtable, no boxing.

**Existential `Error` — recover it by matching.** Used as a *concrete type position* rather than a bound — the `cause` field above, the wildcard `catch(e: _)` / `catch(e: Error)`, and `MetaEvent::PanicRaised { err: Error }` — `Error` means "some value implementing `Error`", because a cause chain is inherently heterogeneous (a `TaskErr` caused by a `SqlErr`, …). You recover the concrete error the same way you handle any sum: **match on its type exhaustively.** A matched arm binds the value at its concrete type, so it exposes that type's own fields — including a `payload` when that type carries one (e.g. a variant composing a payload-bearing trait), and nothing extra when it does not:

```
match e.cause {
  SqlErr        -> Log::warn("db: " + e.cause.hint)   // matched concrete type; SqlErr fields available
  NoCause       -> ()                                  // no upstream cause
  Error         -> ()                                  // some other error; only the four Error fields
}
```

The hint/site/stacktrace/cause header is always there because every arm is still an `Error`; a `payload` (or any other declared field) is reachable only in an arm that matched a type which actually has it. The only open point is the runtime *representation* of an erased `Error` (boxed trait object vs. a fixed header carrying a type tag) — both support the match, so it is an implementation choice, not a surface one.

## The ambient fields on every error value

`composes Error` contributes four fields beyond the payload you declare on the `data` type, readable by name (`e.hint`, `e.site`, …):

| Field | Type | Supplied by | Purpose |
|---|---|---|---|
| `hint` | `String` (non-empty) | author, at construction (trailing arg) | An AI-readable explanation of *why* this happened. |
| `site` | `SourceLoc` | compiler | The `file:line:col` where the error was created. |
| `stacktrace` | `List<Frame>` | runtime | A snapshot of the call stack captured **at creation** — no unwinding needed. |
| `cause` | `Error or NoCause` | runtime | The in-scope error being handled when this one was created, else `NoCause`. |

The author supplies *meaning* (`hint`); the system supplies *navigation* (`site`, `stacktrace`, `cause`). The `hint` is structurally non-empty (it is `String`, see [type_strings.md](type_strings.md)), so an error with an empty hint does not type-check. The other three are filled automatically and are never written by hand — there is no error-literal constructor for them, and code snippets elsewhere that show `{ hint: …, site: … }`-shaped values are illustrations of the runtime shape, not call-site constructors.

The richness is a property of the value, **not** of how it travels: a *returned* error carries a full stacktrace exactly as a *raised* one does, because the snapshot is taken when the value is created (see [../errors.md#an-error-is-just-data](../errors.md#an-error-is-just-data)).

## `NoCause`

```
record NoCause { }
```

A zero-field record used as the "no upstream cause" sentinel for an error value's `cause`. The cause is typed `Error or NoCause` (where `Error` is existential — see [The `Error` trait](#the-error-trait)), so every error has a cause — either another error or the explicit `NoCause` value. No nullable shenanigans.

When you construct an error inside a `catch` body or a `match` arm that bound an upstream error, the runtime sets the new error's `cause` to that upstream error automatically; otherwise `cause` is `NoCause`.

## `Frame` — stack frame

A single frame in an error value's `stacktrace`. Captures function name, source location, and (in `debug` mode) bound parameter values. Expected fields:

```
record Frame {
  fn_name: String,
  site:    SourceLoc,
  // debug-mode-only fields: bound parameter values, local variables — pending shape
}
```

Stacktraces stop at actor boundaries. A `send` from actor *A* to actor *B* is not a function call on the call stack — it is a message. An error created inside *B* does not carry frames from *A*; instead, the meta-substrate's `MessageSent` / `MessageReceived` events with a shared `TraceId` reconstruct the cross-actor causal chain. See [../meta-substrate.md](../meta-substrate.md).

## `SourceLoc`

```
record SourceLoc {
  file: String,
  line: u32,
  col:  u32,
}
```

The compile-time-injected `file:line:col` on every error value and every meta event. The compiler emits these literal values at every error-creation site, every assert site, and every `Meta::emit` site. The AI uses these locations to navigate from a logged error directly back to the source line.

## `AssertViolation`

```
record AssertViolation composes Error { }   // bare: the failed predicate → hint
```

The payload `Assert::guard` raises on failure (see [../assert.md](../assert.md) and [effect_assert.md](effect_assert.md)). It is an ordinary `Error` value — `composes Error` contributes `hint`/`site`/`stacktrace`/`cause` — and it is **bare**: the predicate and explanation live in the `hint`, not in a duplicated field. It is **never returned** and never appears in any function's `or` surface; it is caught by naming it in a `catch` (`catch(e: AssertViolation)`) — which is how the test runner traps it — or by the wildcard `catch(e: _)`, otherwise it escalates to the supervisor.

Only the fatal `Assert::guard` raises an `AssertViolation`. Soft asserts (`Assert::check`, `Assert::equal`, …) raise nothing — they emit a `MetaEvent` observation and continue. Neither shape contributes `effect Panic` (the signature-invisible carve-out, [../assert.md](../assert.md#ambient-and-signature-invisible)).

## Catastrophic-condition errors

There is **no `data Exception { … }` family** (locked 2026-05-28). "An exception is something you did not expect. `OutOfMemory` is not an exception — it's an error" (user). Conditions previously framed as `Exception::*` are ordinary errors, each its own top-level `data` type `composes Error`:

```
data OutOfMemory   composes Error { }
data Unreachable   composes Error { }
data HardwareFault composes Error { }
// further conditions land as additional top-level `data X composes Error` declarations
```

These are produced today by `Panic::raise(payload, …)` — the runtime treats allocation failure, reached `unreachable()`, and CPU faults as stack-breaking conditions. **That is a per-call-site choice of transport, not a property of the type.** A `try_alloc` function that wanted to return `T or OutOfMemory` would be free to do so; the static `or`-surface check imposes no carve-out forbidding it.

The "raised, not returned" convention for catastrophic conditions is therefore **descriptive**, not prescriptive: it describes how the runtime produces these errors today, not a language rule about a privileged family. A user catches them by naming the specific type (`catch(e: OutOfMemory)`) or with the wildcard `catch(e: _)`; otherwise they escalate to the supervisor.

## Why these are grouped

These types are not independent — they form a coherent contract around error values:

- Every error value carries `hint`, `site` (`SourceLoc`), `stacktrace` (`List<Frame>`), and `cause` (`Error or NoCause`) — the fields the `Error` trait contributes.
- `AssertViolation` (raised by `Assert::guard`) rides the meta/assert axis: it is raise-only by virtue of being an assert observation, not by membership in any error sub-family.

A program that touches one of these touches the others; grouping them matches how they actually compose.

## What is locked

- **Errors are data; there is no `Err<T>` wrapper type.**
- **`Error` is a trait with four fields** (`hint`/`site`/`stacktrace`/`cause`); a type becomes an error by `composes Error`, which contributes them mixin-style (not `extends`, not `with`).
- **Every error value carries `hint` (mandatory, non-empty), `site`, `stacktrace`, `cause`.**
- **No construct-the-ambient-fields-by-hand rule** (`hint` is the required trait field, supplied as the trailing constructor arg; the other three are system-filled).
- **`NoCause` singleton.**
- **`AssertViolation` (bare, `composes Error`, raised only by `Assert::guard`) is the meta-substrate observation: never in `or` surfaces by virtue of riding the meta/assert axis. Catastrophic conditions (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) are ordinary `data X composes Error` types; their "raised, not returned" status is the runtime's per-call-site choice, not a type-level rule (locked 2026-05-28 — no `Exception::*` family).**
- **`SourceLoc` is compiler-injected.**
- **Existential `Error` is read by exhaustive `match`** — a matched arm exposes the concrete type's own fields (e.g. `payload`) when present; the four `Error` header fields are available in every arm.

## What is pending

- **Full `Frame` shape** in `debug` mode (which fields, when present).
- **Full set of catastrophic-condition `data` types** (`OutOfMemory`, `Unreachable`, `HardwareFault`, and any further conditions the runtime needs to surface).
- **Existential `Error` runtime representation** — boxed trait object vs. a fixed erased header carrying a type tag. An *implementation* choice (both support the downcast-by-`match` that is locked above), not a surface question. See [The `Error` trait](#the-error-trait).

## See also

- [../types.md#errors-are-data](../types.md#errors-are-data) — the error value's fields.
- [../errors.md](../errors.md) — the two transports, `match`, `catch`, and how asserts sit off the `or` surface.
- [../assert.md](../assert.md) — `assert` as observation; `Assert::guard` and `AssertViolation`.
- [effect_assert.md](effect_assert.md) — the `Assert` effect surface (soft ops + `guard`).
- [../principles.md#failure-modes-and-the-observation-axis](../principles.md#failure-modes-and-the-observation-axis) — the program-outcome / observation taxonomy.
- [effect_panic.md](effect_panic.md) — the `Panic::raise` transport.
- [effect_meta.md](effect_meta.md) — every raise emits a `PanicRaised` meta event carrying the error value.

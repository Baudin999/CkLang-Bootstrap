# Error values and their supporting types

**Status: Locked, amended by #46(3).** Canonical references: [../errors.md](../errors.md) and [../values.md](../values.md); the locked ledger is [../decisions/decisions-error-and-type-model.md](../decisions/decisions-error-and-type-model.md).

An error in CkLang is **just data** — an ordinary `data` value, returned in an `or` union or raised with `Panic::raise`. There is **no `Err<T>` wrapper type**. This file specifies what every error value carries and the small set of supporting types that travel with errors:

- The `Error` trait and the **three fields** it contributes to every error value (`hint`, `site`, `cause`).
- `NoCause` — singleton sentinel for "no upstream cause."
- `Frame` — a span pair in the raise-cell trail (never a field of an error value).
- `SourceLoc` — a compiler-injected **span**: indices into source, never strings.
- `AssertViolation` — the bare `Error` that `Assert::guard` raises on failure.
- Catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) — ordinary `data X composes Error` types; previously grouped as `Exception::*`, family removed 2026-05-28.

## The `Error` trait

Errors are data, and what makes a `data` value usable *as* an error is the built-in `Error` trait. It is a trait whose body is **three fields** and no methods:

```
trait Error {
   hint:  String            // required — author-supplied at construction, non-empty
   site:  SourceLoc         // provided — the compiler fills it; a SPAN, never a string
   cause: Error or NoCause  // provided — the in-scope handled error, else NoCause
}
```
— `decisions-error-and-type-model.md:102-156`, amended by #46(3).

**The `stacktrace` field DIED BY DELETION** (#46(3)). An error value does not
carry a trail. The trail is **span-only** — `SourceLoc { file, start, end }` and
`Frame { fn_site, call_site }`, indices into source, so **no strings enter the
binary** — and it does not live in the error value at all: it lives in the
**raise cell**, a declared CkLang record placed by the one Σ-offset record law
in **its unit's** plex, its fields read by ordinary field law (#50). Per-unit
today, per-seat at parallel dispatch (#46(1)); never one global program field,
which would rebuild the ambient global that shape kills. The trail's capacity is
the **derived stack depth** — one fold over the call graph, never a magic
number (#46(2)).

A type becomes an error by mixing the trait in with the ordinary `composes` clause:

```
data CacheErr composes Error { Miss, Expired }
```

`composes Error` **contributes** the three fields to every `CacheErr` value (mixin-style — see [traits.md · Trait fields](../traits.md)). This is **not** inheritance (`extends` does not exist) and **not** `with` (value-level copy-override). The `composes Error` clause is the whole mechanism; there is nothing else to write and no envelope to wrap.

`hint` is the one **required** field — its value is the mandatory trailing argument at every error construction (`CacheErr::Miss("no cache entry for key 'session:42'")`), or the `hint:` field on a named-field variant. The other two are **provided**: they are compile-time facts stored into compiler-placed slots by ordinary field law — `site` is a span the compiler knows, `cause` is a store at the raise/creation site. No constructor ever writes them, and nothing here is a runtime allocation. Because `hint` is typed `String` (structurally non-empty — see [type_strings.md](type_strings.md)), an error with an empty hint does not type-check. Used as a *bound* (`fn f<E>(e: E) -> String where E is Error { e.hint }`), `e.hint` monomorphizes to a direct field load per concrete type — no vtable, no boxing.

**Existential `Error` — recover it by matching.** Used as a *concrete type position* rather than a bound — the `cause` field above, the wildcard `trap(e: _)` / `trap(e: Error)`, and `MetaEvent::PanicRaised { err: Error }` — `Error` means "some value implementing `Error`", because a cause chain is inherently heterogeneous (a `TaskErr` caused by a `SqlErr`, …). You recover the concrete error the same way you handle any sum: **match on its type exhaustively.** A matched arm binds the value at its concrete type, so it exposes that type's own fields — including a `payload` when that type carries one, and nothing extra when it does not:

```
match e.cause {
  SqlErr        -> Log::warn("db: " + e.cause.hint)   // matched concrete type; SqlErr fields available
  NoCause       -> ()                                  // no upstream cause
  Error         -> ()                                  // some other error; only the three Error fields
}
```

The hint/site/cause header is always there because every arm is still an `Error`; a `payload` (or any other declared field) is reachable only in an arm that matched a type which actually has it.

## The ambient fields on every error value

`composes Error` contributes three fields beyond the payload you declare on the `data` type, readable by name (`e.hint`, `e.site`, `e.cause`):

| Field | Type | Supplied by | Purpose |
|---|---|---|---|
| `hint` | `String` (non-empty) | author, at construction (trailing arg) | An AI-readable explanation of *why* this happened. |
| `site` | `SourceLoc` | compiler | The span where the error was created — indices into source, resolved to `file:line:col` by the tooling, never a string in the binary. |
| `cause` | `Error or NoCause` | the raise/creation site | The in-scope error being handled when this one was created, else `NoCause`. |

The author supplies *meaning* (`hint`); the compiler supplies *navigation* (`site`, `cause` — and the raise-cell trail, read off the meta stream, per #50). The provided fields are filled automatically and are never written by hand — there is no error-literal constructor for them, and code snippets elsewhere that show `{ hint: …, site: … }`-shaped values are illustrations of the shape, not call-site constructors.

The richness is a property of the value plus its unit's raise cell, **not** of how the value travels: a *returned* error carries the same three fields as a *raised* one, and the trail — when a raise takes the already-taken branch — accumulates in the raise cell, not in the value (see [../errors.md](../errors.md)).

## `NoCause`

```
record NoCause { }
```

A zero-field record used as the "no upstream cause" sentinel for an error value's `cause`. The cause is typed `Error or NoCause` (where `Error` is existential — see [The `Error` trait](#the-error-trait)), so every error has a cause — either another error or the explicit `NoCause` value. No nullable shenanigans.

When you construct an error inside a `trap` body or a `match` arm that bound an upstream error, the new error's `cause` is set to that upstream error automatically; otherwise `cause` is `NoCause`.

## `Frame` — a span pair in the raise-cell trail

A single entry in the raise-cell trail. Span-only (#46(3)):

```
record Frame {
  fn_site:   SourceLoc,   // the function raised through
  call_site: SourceLoc,   // where it was entered from
}
```

No function-name string, no debug-mode value capture — **no strings enter the binary**. A `Frame` never lives inside an error value: appends are cell stores in the already-taken branch of the raise path, zero happy-path instructions, capacity = the derived stack depth (#46(2), #50).

Trails stop at actor boundaries. A `send` from actor *A* to actor *B* is not a function call on the call stack — it is a message. A raise inside *B* does not accumulate frames from *A*; instead, the meta-substrate's `MessageSent` / `MessageReceived` events with a shared `TraceId` reconstruct the cross-actor causal chain. See [../meta-stream.md](../meta-stream.md).

## `SourceLoc`

```
record SourceLoc {
  file:  u32,   // index into the source table
  start: u32,   // span start
  end:   u32,   // span end
}
```

A **span** — indices into source, never `file:line:col` strings (#46(3)). The compiler emits these constants at every error-creation site, every assert site, and every `Meta::emit` site; the tooling resolves a span against the source to render `file:line:col` for the reader. The AI uses these locations to navigate from a reported error directly back to the source line, and the binary carries no path or filename text for it.

## `AssertViolation`

```
record AssertViolation composes Error { }   // bare: the failed predicate → hint
```

The payload `Assert::guard` raises on failure (see [../meta-stream.md](../meta-stream.md) and [effect_assert.md](effect_assert.md)). It is an ordinary `Error` value — `composes Error` contributes `hint`/`site`/`cause` — and it is **bare**: the predicate and explanation live in the `hint`, not in a duplicated field. It is **never returned** and never appears in any function's `or` surface; it is trapped by naming it (`trap(e: AssertViolation)`) — which is how the test runner traps it — or by the wildcard `trap(e: _)`, otherwise it escalates to the supervisor.

Only the fatal `Assert::guard` raises an `AssertViolation`. Soft asserts (`Assert::check`, `Assert::equal`, …) raise nothing — they emit a `MetaEvent` observation and continue.

## Catastrophic-condition errors

There is **no `data Exception { … }` family** (locked 2026-05-28). "An exception is something you did not expect. `OutOfMemory` is not an exception — it's an error" (user). Conditions previously framed as `Exception::*` are ordinary errors, each its own top-level `data` type `composes Error`:

```
data OutOfMemory   composes Error { }
data Unreachable   composes Error { }
data HardwareFault composes Error { }
```

These ride the raise transport (`Panic::raise`) by per-call-site convention, not by any type-level rule — a function that wanted to return one in an `or` union would be free to do so.

**`OutOfMemory` is not a memory model.** Under the MANDATORY RULE all memory is reserved at startup and the runtime never allocates, so a raise of `OutOfMemory` may exist ONLY as a proven-dead backstop against a bug in the compiler's own bound arithmetic, carrying its one-line proven-dead justification (#16, DET-7). The moment it can fire for a correct program it has become the memory model, and the defect is the missing compile-time bound — a compile ERROR, never the raise. See [../errors.md](../errors.md).

## Why these are grouped

These types are not independent — they form a coherent contract around error values:

- Every error value carries `hint`, `site` (`SourceLoc`), and `cause` (`Error or NoCause`) — the fields the `Error` trait contributes. The trail lives in the raise cell, not in the value (#50).
- `AssertViolation` (raised by `Assert::guard`) rides the meta/assert axis: it is raise-only by virtue of being an assert observation, not by membership in any error sub-family.

A program that touches one of these touches the others; grouping them matches how they actually compose.

## What is locked

- **Errors are data; there is no `Err<T>` wrapper type.**
- **`Error` is a trait with three fields** (`hint`/`site`/`cause` — #46(3)); a type becomes an error by `composes Error`, which contributes them mixin-style (not `extends`, not `with`).
- **Every error value carries `hint` (mandatory, non-empty), `site`, `cause`.** The trail is span-only and lives in the raise cell (#50), capacity = the derived stack depth (#46(2)).
- **No construct-the-ambient-fields-by-hand rule** (`hint` is the required trait field, supplied as the trailing constructor arg; the other two are compiler-filled).
- **`NoCause` singleton.**
- **`AssertViolation` (bare, `composes Error`, raised only by `Assert::guard`): never in `or` surfaces by virtue of riding the meta/assert axis. Catastrophic conditions (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) are ordinary `data X composes Error` types; their "raised, not returned" status is per-call-site convention, not a type-level rule (locked 2026-05-28 — no `Exception::*` family); `OutOfMemory` is a proven-dead backstop only (#16, DET-7).**
- **`SourceLoc` is compiler-injected and span-only** — no strings in the binary (#46(3)).
- **Existential `Error` is read by exhaustive `match`** — a matched arm exposes the concrete type's own fields when present; the three `Error` header fields are available in every arm.

## What is pending

- **Full set of catastrophic-condition `data` types** (`OutOfMemory`, `Unreachable`, `HardwareFault`, and any further conditions the compiler must be able to name).
- **Existential `Error` runtime representation** — the fixed erased header carrying a type tag; its exact layout lands with the placement family. An *implementation* choice (the downcast-by-`match` locked above does not move), not a surface question.

---

## SUPERSEDED (#46(3), 2026-08-15) — the four-field `Error`, kept for history

This page previously locked a **four-field** `Error` trait:

```
trait Error {
  hint:       String              // required — supplied at construction
  site:       SourceLoc           // provided — filled by the compiler
  stacktrace: List<Frame>         // provided — filled by the runtime (snapshot AT CREATION)
  cause:      Error or NoCause    // provided — filled by the runtime
}
```

with `SourceLoc { file: String, line: u32, col: u32 }` and a `Frame` carrying
`fn_name: String` plus debug-mode bound-parameter capture, the snapshot taken
by the runtime at value creation so a returned error carried a full stacktrace
exactly as a raised one did.

All of that is superseded by #46(3) and #50: a `List<Frame>` snapshot inside
every error value is a data-dependent size in a value the compiler must place,
"filled by the runtime" describes the runtime doing work the compiler owns, and
string-bearing `SourceLoc`/`Frame` put paths and function names into the
binary. The live model above — three fields, span-only, trail in the raise
cell — is the spec. The four-field form is retained here only so older
citations resolve; do not build on it. (An owner veto window on #46(3) is open;
a veto restores the field **with a derived capacity**, never `List<Frame>`
unbounded.)

## See also

- [../values.md](../values.md) — the error value's fields.
- [../errors.md](../errors.md) — the two transports, `match`, `trap`, and how asserts sit off the `or` surface.
- [../meta-stream.md](../meta-stream.md) — `assert` as observation; `Assert::guard` and `AssertViolation`.
- [effect_assert.md](effect_assert.md) — the `Assert` effect surface (soft ops + `guard`).
- [../principles.md#failure-modes-and-the-observation-axis](../principles.md) — the program-outcome / observation taxonomy.
- [effect_panic.md](effect_panic.md) — the `Panic::raise` transport.
- [effect_meta.md](effect_meta.md) — every raise emits a `PanicRaised` meta event carrying the error value.

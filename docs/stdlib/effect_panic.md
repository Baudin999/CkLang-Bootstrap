# `effect Panic` — the unified failure transport

**Status: Locked.**

`Panic::raise` is the *only* way to produce a non-success outcome in a CkLang program. It carries:

- **typed errors** — user payloads that appear in `or` surfaces and are matched by `catch` arms;
- **assert failures** — special-cased `AssertFailed` payloads invisible to `or` propagation;
- **exceptions** — built-in `Exception::*` payloads, also invisible to `or` propagation.

The single transport is load-bearing for the [four failure modes](../principles.md#four-failure-modes-four-primitives): the *mechanism* is one (`Panic::raise`), the *meanings* are four, and each is distinguishable by the payload type the compiler reads from your `or` surface.

## Contract

```
effect Panic {
  /// <summary>Raise a typed payload with an AI-readable hint; never returns.</summary>
  /// <param name="payload">The error payload — what gets matched in catch arms.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  fn raise<T>(payload: T, hint: String) -> Nothing

  /// <summary>Raise with an explicit cause for chain construction outside a catch.</summary>
  /// <param name="payload">The error payload.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  /// <param name="cause">The previous Err in a re-raise chain.</param>
  fn raise<T>(payload: T, hint: String, cause: Err<_>) -> Nothing

  test {
    state { last: Err<_> or NoCause = NoCause }
    fn raise<T>(payload: T, hint: String) -> Nothing { … }
    fn raise<T>(payload: T, hint: String, cause: Err<_>) -> Nothing { … }
    seed fn last_err() -> Err<_> or NoCause { last }
  }
}
```

### Key properties

- **Returns `Nothing`.** The bottom type — see [../types.md](../types.md#the-nothing-type). `Nothing` coerces to any type, so a `match` arm ending in `Panic::raise` type-checks uniformly with arms producing real values.
- **`hint` is `String`, not `String or EmptyString`.** `String` is structurally non-empty (see [type_strings.md](type_strings.md)). `Panic::raise(payload, "")` is a compile error. Every raise must explain itself — this is what *errors as a first-class concern* looks like at the operation level.
- **Two overloaded shapes.** With and without `cause`. This is the **only** place in the language where overloads are allowed; the carve-out is named in [../syntax.md](../syntax.md#overloads-in-effect-declarations) and reaffirmed in [../effects.md](../effects.md#overloads--the-only-place-they-are-allowed). No other standard effect overloads.
- **Envelopes are runtime-constructed.** `Panic::raise` produces the `Err<T>` envelope; user code does not construct `Err` literals. See [type_err.md](type_err.md).

## How `Panic` interacts with `or` surfaces

When a function calls an operation that raises payload type `P`, `P` must appear in the function's `or` surface — or be caught locally with `catch`. The compiler enforces this. Example:

```
data DivErr { ByZero, Overflow }

fn divide(a: Int, b: Int) -> Int or DivErr effect Panic {
  if b == 0 { Panic::raise(DivErr::ByZero, "divisor was zero") }
  a / b
}
```

Callers that handle `DivErr` with a `catch` block need not propagate it; callers that ignore it must list `or DivErr` in their own return type.

## How `Panic` interacts with the four failure modes

| Mode | Payload kind | Visible in `or`? | Caught by |
|---|---|---|---|
| Unhappy (typed error) | User `data` variants | **Yes** | `catch(e: T)` |
| Invalid state (assert fail) | `AssertFailed` | No | The supervisor (actor crashes) |
| Exception (catastrophic) | `Exception::*` | No | The supervisor (actor crashes) |

The "happy" path needs no `Panic` involvement — it just returns the success value.

## Meta-substrate side effect

Every `Panic::raise` desugars into a `Meta::emit(PanicRaised { … })` call alongside the control transfer. The `Meta` effect is implicitly bound in every actor (see [effect_meta.md](effect_meta.md)), so this requires no opt-in from the caller. Subscribers to the substrate observe every raise in the program with full envelope and trace correlation. See [../meta-substrate.md](../meta-substrate.md) for the event schema.

## See also

- [../effects.md#panic--the-unified-failure-transport](../effects.md#panic--the-unified-failure-transport) — canonical reference.
- [../errors.md](../errors.md) — propagation, `catch`, defer, four-failure-mode integration.
- [../assert.md](../assert.md) — assert and its `Panic::raise(AssertFailed { … }, …)` desugaring.
- [type_err.md](type_err.md) — the envelope every raise produces.
- [type_strings.md](type_strings.md) — why `hint` cannot be empty.

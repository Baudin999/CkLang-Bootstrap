# `effect Panic` — the raise transport

**Status: Locked.**

`Panic::raise` is the **raise transport**: it produces a failure that *breaks the stack*, unwinding (running `defer`s) to the nearest matching `catch` or the actor supervisor. It returns `Nothing`.

It is **not** how you produce an ordinary error. Accountable failures — the ones a caller should handle — are **returned** in an `or` union and **matched** (see [../errors.md](../errors.md)); they never touch `Panic`. `Panic::raise` is for the genuinely unaccounted-for:

- a reached `unreachable()` or other "this cannot happen" state;
- a catastrophic-condition error (`OutOfMemory`, `HardwareFault`, …) — each an ordinary `data X composes Error`; no `Exception::*` family (locked 2026-05-28);
- a path you have not *yet* converted into a returned error.

(A failed `Assert::guard` also rides the raise *transport* — raising an [`AssertViolation`](type_err.md#assertviolation) — but it is **not** a `Panic::raise` call and contributes no `effect Panic`; it is a meta-substrate observation, see [../assert.md](../assert.md).)

In well-designed code, raising is rare, and `effect Panic` in an application-layer signature is a smell — an untrapped raise that should have been a returned error (see [../errors.md#effect-panic-is-a-smell-in-application-code](../errors.md#effect-panic-is-a-smell-in-application-code)). The discipline is to **trap raises at boundaries and convert them into returned errors**, driving application code toward raising nothing.

## Contract

```
effect Panic {
  /// <summary>Raise a payload with an AI-readable hint; never returns.</summary>
  /// <param name="payload">The payload to raise — matched in a `catch` arm by type.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  fn raise<T>(payload: T, hint: String) -> Nothing

  /// <summary>Raise with an explicit cause, for chaining outside a catch/match.</summary>
  /// <param name="payload">The payload to raise.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  /// <param name="cause">The prior error value this one chains from.</param>
  fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing

  test {
    state { last: Error or NoCause = NoCause }      // Error used as a type — see "What is pending"
    fn raise<T>(payload: T, hint: String) -> Nothing { … }
    fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing { … }
  }
}
```

### Key properties

- **Returns `Nothing`.** The bottom type (see [../types.md](../types.md#the-nothing-type)). `Nothing` coerces into any type, so a `match` arm ending in `Panic::raise` type-checks uniformly with arms that produce real values.
- **`hint` is `String`, not `String or EmptyString`.** `String` is structurally non-empty (see [type_strings.md](type_strings.md)), so `Panic::raise(payload, "")` is a compile error. A raise explains itself, exactly as a returned error does — the `hint` becomes the raised error value's `hint` field (see [type_err.md](type_err.md)).
- **The raised value is just data.** What you raise is an ordinary value, augmented with the same ambient `site` / `stacktrace` / `cause` every error value carries (see [type_err.md](type_err.md)). There is no `Err<T>` envelope; a `catch` binds the payload type directly — `catch(e: SqlErr)`, not `catch(e: Err<SqlErr>)`.
- **Two overloaded shapes.** With and without an explicit `cause`. This is the **only** place in the language where overloads are allowed; the carve-out is named in [../syntax.md](../syntax.md#overloads-in-effect-declarations). When you raise inside a `catch` or an error-bound `match` arm, the `cause` is set automatically; the explicit-cause overload is for chaining outside such a scope.
- **`effect Panic` is the raise signal.** A function that can raise carries `effect Panic`. The raised payload types are **not** enumerated in the signature — unlike returned errors, raises are not part of the typed `or` surface. `Assert::guard` is the exception: it raises `AssertViolation` but does **not** contribute `effect Panic` (see [../assert.md](../assert.md)).

## Raise vs. return

| | Returned error | Raised payload |
|---|---|---|
| Produced by | `return E_value` | `Panic::raise(E_value, hint)` |
| In the signature | `or E` (return type) | `effect Panic` (effect row) |
| Reaches the caller via | the return value | stack unwinding |
| Handled by | exhaustive `match` | `catch(e: E)` or the supervisor |
| When to use | a failure you accounted for | a failure you did not |

See [../errors.md](../errors.md) for the full treatment.

## Catching a raise

`catch(e: T) { ... }` intercepts raised payloads of type `T` in its lexical scope; `catch(e: _)` is the wildcard. A catch body can resolve the raise, **convert** it to a returned error (`catch(e: SqlErr) { return TaskErr::Backend(e.hint, "store down") }`), or **re-raise** it (`Panic::raise(e)`). Catches are non-exhaustive; anything uncaught escalates to the supervisor. Full rules — layered specificity, lexical scoping, no resumption — are in [../errors.md](../errors.md#raised-panics-catch-and-why-they-should-be-rare).

## Meta-substrate side effect

Every `Panic::raise` desugars into a `Meta::emit(PanicRaised { … })` call alongside the control transfer. The `Meta` effect is implicitly bound in every actor (see [effect_meta.md](effect_meta.md)), so this requires no opt-in. Because raises are meant to be rare and significant, a `PanicRaised` event is high-signal: it marks a path that escaped the return lane. Subscribers observe every raise with the full error value and trace correlation. See [../meta-substrate.md](../meta-substrate.md).

## What is pending

- **Existential `Error` runtime representation.** "Any error value" — the type of a `cause`, of the wildcard `catch(e: _)` binding, and of the `Panic` mock's `last` field — is the built-in [`Error` trait](type_err.md#the-error-trait) used as a *type*. The spelling (`Error`) and how you read it (recover the concrete type by exhaustive `match`, which exposes its fields) are both settled; what remains open is only the *runtime representation* (boxed trait object vs. a fixed erased header with a type tag) — an implementation choice. See [type_err.md](type_err.md#the-error-trait).
- **Test-mode semantics.** In test mode a raise records the value and unwinds to the runner; the exact recorder shape follows the error-grouping decision above.

## See also

- [../errors.md](../errors.md) — the two transports, `match` vs `catch`, propagation, great-design discipline.
- [type_err.md](type_err.md) — what every error value carries; `AssertViolation`; the catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …).
- [../assert.md](../assert.md) — `assert` as observation; `Assert::guard`'s `AssertViolation` raise (which does not add `effect Panic`).
- [effect_assert.md](effect_assert.md) — the `Assert` effect surface (soft ops + `guard`).
- [type_strings.md](type_strings.md) — why `hint` cannot be empty.
- [effect_meta.md](effect_meta.md) — the `PanicRaised` meta event.

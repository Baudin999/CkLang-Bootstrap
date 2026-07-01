// Panic — the raise transport. Canonical spec: docs/stdlib/effect_panic.md.
//
// `Panic::raise` produces a failure that BREAKS THE STACK, unwinding (running
// `defer`s) to the nearest matching `catch` or the actor supervisor. It
// returns `Nothing` (the bottom type — coerces into any type, so a `match`
// arm ending in `Panic::raise` type-checks uniformly with arms that produce
// real values).
//
// It is NOT how you produce an ordinary error. Accountable failures — the
// ones a caller should handle — are RETURNED in an `or` union and matched
// (docs/errors.md); they never touch `Panic`. `Panic::raise` is for the
// genuinely unaccounted-for: a reached `unreachable()`, a catastrophic-
// condition error (`OutOfMemory`, `HardwareFault`, …), or a path you have
// not yet converted into a returned error.
//
// In well-designed code raising is rare, and `effect Panic` in an
// application-layer signature is a smell — an untrapped raise that should
// have been a returned error (docs/errors.md#effect-panic-is-a-smell-in-
// application-code). The discipline is to TRAP raises at boundaries and
// CONVERT them into returned errors, driving application code toward
// raising nothing.
//
// A failed `Assert::guard` also rides the raise transport — raising an
// `AssertViolation` — but it is NOT a `Panic::raise` call and contributes
// NO `effect Panic`; it is a meta-substrate observation (docs/assert.md).

mod Panic

// --- The Panic effect -----------------------------------------------------
//
// Two overloaded shapes: with and without an explicit `cause`. This is the
// ONLY place in the language where overloads are allowed; the carve-out is
// named in docs/syntax.md#overloads-in-effect-declarations. When you raise
// inside a `catch` or an error-bound `match` arm, the `cause` is set
// automatically; the explicit-cause overload is for chaining outside such
// a scope.
//
// `hint` is `String` (structurally non-empty per docs/stdlib/
// type_strings.md), so `Panic::raise(payload, "")` is a compile error. The
// `hint` becomes the raised error value's `hint` field (docs/stdlib/
// type_err.md).
//
// The bundled `test {}` mock is DEFERRED: docs/stdlib/effect_panic.md#what-
// is-pending notes the recorder shape is unsettled ("In test mode a raise
// records the value and unwinds to the runner; the exact recorder shape
// follows the error-grouping decision above"). The locked shape includes
// `state { last: Error or NoCause = NoCause }` plus mock impls; it lands
// here when the test-mode semantics settle.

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
}

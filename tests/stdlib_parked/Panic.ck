// Panic — the raise transport (LC10). `Panic::raise` explicitly breaks the
// running stack: it is intercepted only by an explicit `trap` in the calling
// stack; with no trap the actor crashes — a VALID outcome, provided the
// supervisor observes it and the meta stream records why
// (decisions-error-and-type-model.md §0, 2026-07-02).
//
// There is no provider: `raise` is compiler-lowered (the LC10 error-return
// transform over the raise cell — lowering.md §4), not dispatched. The
// payload must compose `Error`; the hint is mandatory and non-empty.

mod Panic

effect Panic {
  /// <summary>Raise a payload with an AI-readable hint; never returns.</summary>
  /// <param name="payload">The payload to raise — matched in a `trap` arm by type. Must compose `Error`.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  fn raise<T>(payload: T, hint: String) -> Nothing

  /// <summary>Raise with an explicit cause, for chaining outside a trap/match.</summary>
  /// <param name="payload">The payload to raise. Must compose `Error`.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  /// <param name="cause">The prior error value this one chains from.</param>
  fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing

  // Mirrors the arity-2 `raise` only. The three-argument overload cannot be
  // written beside it: an effect body is the one place CkLang allows an
  // operation-name overload, but a `test { }` block's members share one FLAT
  // scope, so a second `raise` is E0305 (duplicate binding). The mock owes both
  // and can carry one — cell `an_effect_mock_cannot_mirror_an_overload`.
  test {
    fn raise<T>(payload: T, hint: String) -> Nothing {}
  }
}

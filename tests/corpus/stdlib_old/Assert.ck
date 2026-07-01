// Assert — the observation surface. Canonical spec: docs/stdlib/effect_assert.md.
//
// `Assert::*` records observations about the running program onto the meta
// substrate (docs/meta-substrate.md). An assert is NOT a returned error and
// NOT a raised panic — it is the third category, on a different axis
// (docs/assert.md). It does not change what the program computes.
//
// Two shapes:
//
// - SOFT asserts (`check`, `equal`, `contains`, `ok`, `any`, …) — non-fatal:
//   on pass AND fail they emit a MetaEvent and EXECUTION CONTINUES. A failed
//   one poisons the transaction but does not stop the handler.
//
// - `guard` — the single FATAL op. On success it narrows types in the
//   continuation; on failure it raises an `AssertViolation` through the
//   Panic transport and poisons the transaction.
//
// Both emit; both block commit on failure. The difference is continue vs.
// abandon-now.
//
// Properties:
//
// - AMBIENT — no binding, no effect row. `Assert::*` is always callable; you
//   never write `effect Assert` on a function's effect row.
// - SIGNATURE-INVISIBLE — even `guard`'s raise. Calling any `Assert::*` adds
//   nothing to a function's effect row. `guard` reuses the Panic transport
//   but contributes NO `effect Panic`. This is load-bearing: it is what lets
//   the "drive raises to zero" gate (docs/errors.md) actually reach zero,
//   so `effect Panic` keeps meaning EXACTLY "an explicit, non-assert
//   `Panic::raise` lives here."
// - `guard` is fixed; the soft op set grows as the compiler-test framework
//   drives it.

mod Assert

// --- The Assert effect ----------------------------------------------------
//
// DEFERRED ops:
//
// - `fn any<T>(collection: List<T>, pred: T -> Bool, hint: String) -> Unit`
//   The parser does not yet accept function/lambda TYPES in type position
//   (no `T -> Bool` production in `parse_type_expr`). Lands here when the
//   type parser learns the function-type shape.
//
// The collection ops (`contains`, `any`) take `List<T>` — bare, without a
// size bound — to match the doc as written. Per the 2026-05-28 bounded-
// collection lock, every collection type carries a max size at declaration
// (`List<T>(N)`); the parser does not yet enforce the bound, and the docs
// have not yet been updated, so the file mirrors the doc until both land.

effect Assert {
  /// <summary>Fatal narrowing guard. On a false predicate it raises (abandons
  /// the handler) and poisons the transaction. On a recognized type predicate
  /// (`x is T`) it narrows `x` in the continuation. Compiler-special-cased.</summary>
  /// <param name="pred">The invariant. Recognized type-predicate forms narrow.</param>
  fn guard(pred: Bool) -> Unit
  /// <param name="hint">AI-readable explanation. If omitted, derived from the predicate.</param>
  fn guard(pred: Bool, hint: String) -> Unit

  /// <summary>Soft boolean observation. Emits pass/fail to meta; continues.</summary>
  fn check(pred: Bool, hint: String) -> Unit

  /// <summary>Soft equality. On fail the observation carries both operands so the
  /// meta layer (and the test report) can render a field-level diff.</summary>
  fn equal<T>(actual: T, expected: T, hint: String) -> Unit

  /// <summary>Soft membership.</summary>
  fn contains<T>(collection: List<T>, item: T, hint: String) -> Unit

  /// <summary>Soft "is the success arm" check over a returned union `T or E`.</summary>
  fn ok<T, E>(result: T or E, hint: String) -> Unit
}

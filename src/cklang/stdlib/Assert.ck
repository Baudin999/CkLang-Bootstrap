// Assert — the assertion SURFACE of this stdlib: the effect the compiler's
// own tests speak. Declaration only (owner, 2026-08-15): the corpus test
// floor's bodies (`soft_check` → the Verdict aggregator, per-test regions
// acquired at run time) are condemned allocation and do not enter this
// tree. Until the lawful test floor is designed — verdict state as a
// compiler-placed plex field, reserved at start — test binaries are built
// against the condemned tool's own runtime (`tests/corpus/stdlib`), and
// this unit exists so the compiler's sources CHECK against this stdlib.

mod Assert

effect Assert {
   /// <summary>The soft assert: observe `cond`, record a failure, and
   /// CONTINUE. Never raises.</summary>
   /// <param name="cond">The predicate. Its source text is materialized by
   /// the compiler and shipped with the observation.</param>
   /// <param name="hint">A non-empty AI-readable explanation of what the
   /// predicate was meant to establish.</param>
   fn check(cond: Bool, hint: String) -> Unit

   /// <summary>The boolean assert — `check` under the name that says the
   /// operand IS the truth being claimed.</summary>
   /// <param name="cond">The boolean being claimed.</param>
   /// <param name="hint">A non-empty AI-readable explanation.</param>
   fn is_true(cond: Bool, hint: String) -> Unit

   /// <summary>Soft equality — sugar for `check(a == b, hint)`.</summary>
   /// <param name="a">The left operand.</param>
   /// <param name="b">The right operand.</param>
   /// <param name="hint">A non-empty AI-readable explanation.</param>
   fn equal<T>(a: T, b: T, hint: String) -> Unit
}

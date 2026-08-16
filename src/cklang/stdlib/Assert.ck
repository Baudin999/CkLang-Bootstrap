// Assert — the assertion SURFACE of this stdlib, and the soft-assert
// observation sink (FS-test).
//
// THE SINK IS HERE NOW (2026-08-16). This page used to be declaration-only,
// because the corpus test floor's bodies reached the verdict through two
// per-test regions acquired at run time — condemned allocation, refused entry
// by plan_stdlib.md §2.1. The lawful floor is built: the verdict aggregator's
// staging buffers are DECLARED STATE of a declared instance, sized and located
// by the compiler (AssertActor.ck), so `soft_check` is one call to an ordinary
// provider operation and this root's test binaries run against this root.
//
// The ops carry NO PROVIDER — the `Panic` precedent, not the `Log` one.
// `Assert::check` / `Assert::is_true` / `Assert::equal` are compiler-lowered
// by codegen's assert tier, which evaluates the predicate and materializes the
// predicate's own SOURCE TEXT (something no CkLang surface can spell) before
// calling the sink below. So there is no `test { }` block and no
// `mod X provides Assert`: the operation surface is a declaration the compiler
// recognizes by its `OpId`, located at the DRIVER seam
// (`ck_driver::compile::assert_ops`) — never by a name probe inside `ck_lower`
// or `ck_codegen`.
//
// A module `fn check` here would win over the operation by the ordinary path
// narrowing (the head anchors to the MODULE, `check` is not a module item, and
// the resolver falls through to the same-named effect's operations) and would
// silently unhook the assert tier. So this module declares no fn named
// `check`/`is_true`/`equal`.
//
// Effect-operation signatures are not lifted by the type checker yet
// (`ck_types::panic_raise`), so the parameter types are a manifest declaration
// of intent, not a checked contract. They are written as the ops are actually
// called: `soft_check` takes the evaluated boolean as an `Int` word (0/1) and
// the site span as three `Int` words — the compiled caller's ABI, stated
// manifestly.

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

// The retargeted soft-assert sink: hand the observation to the run's verdict
// aggregator. Soft semantics — this RETURNS; the test body continues past a
// failed assert (decisions-assert-model.md · [[assert-as-meta-observation]]).
//
// One line, and that is the point: everything a sink would otherwise do by
// hand — reach the running test's state, poison its flag, lay the wire entry
// down — is an operation on a declared instance whose state IS the run's
// verdict, reached with nothing threaded because that instance's location is a
// compile-time fact (owner ruling #43).
fn soft_check(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {
   Verdict::observe(passed, text, hint, site_file, site_start, site_end);
}

// Assert — the `effect Assert` DECLARATION plus the soft-assert observation
// sink in CkLang (FS-test).
//
// THE DECLARATION IS HERE, IN SOURCE (slice 3a, 2026-08-13). It used to be a
// Rust built-in: `ck_resolve`'s `register_builtin_assert` allocated the
// `EffectId` and the `check`/`equal`/`guard` `OpId`s before the user closure
// loaded, so `Assert` existed in every compile whether or not any stdlib was
// on the path. That is deleted. `mod Assert` + `effect Assert` is now the
// ORDINARY stdlib shape — the same two-in-one page `Log.ck` and `Panic.ck`
// carry — and `Assert::check` resolves through the ordinary path narrowing:
// the head anchors to the MODULE, `check` is not a module item, and the
// resolver falls through to the same-named effect's operations
// (`ck_resolve::paths::narrow_in_module`). That fallthrough is also the
// shadowing hazard this page has always had to respect, now for a real reason:
// a module `fn check` here would win over the operation and silently unhook
// the assert tier, so this module STILL declares no fn named
// `check`/`is_true`/`equal`/`guard`.
//
// The ops carry NO PROVIDER — the `Panic` precedent, not the `Log` one.
// `Panic::raise` is compiler-lowered (the LC10 error-return transform);
// `Assert::check` / `Assert::is_true` / `Assert::equal` are compiler-lowered by
// codegen's assert tier, which evaluates the predicate and materializes the
// predicate's own SOURCE TEXT (something no CkLang surface can spell) before
// calling the sink below. So there is no `test { }` block and no
// `mod X provides Assert`: the operation surface is a declaration the compiler
// recognizes by its `OpId`, located at the DRIVER seam
// (`ck_driver::compile::assert_ops`) — never by a name probe inside `ck_lower`
// or `ck_codegen`.
//
// Effect-operation signatures are not lifted by the type checker yet
// (`ck_types::panic_raise`), so the parameter types below are a manifest
// declaration of intent, not a checked contract. They are written as the ops
// are actually called.
//
// `guard` is DECLARED and NOT IMPLEMENTED — codegen's assert tier lowers
// `check`, `is_true` and `equal` only. Declaring it keeps the roster in one
// place; an `Assert::guard` call reaches no sink and fails honestly at codegen.
// The pending body stays pending: `guard` is a synchronous compiler-lowered
// narrow whose failure raises with a COMPLETE TRAIL, and the trail does not
// exist yet (owner rulings #5/#46(8) — it is ruled finally when the call-stack
// model lands). Inventing a body now would ship a raise with no stack.
//
// THE ROW IS THE CHANNEL, AND THE CHANNEL IS A CONSTANT (slice 3d,
// 2026-08-14). `test fn f() -> Unit effect Assert` names a declared effect
// (3a: a row entry that denotes nothing is E0506), and the sink below now
// reaches the run's verdict aggregator instead of an ambient cell:
// `Verdict::observe` is an ordinary provider operation on the ONE declared
// `AssertActor` instance (the stdlib's `instances`), and a declared instance's location
// is a compile-time fact (owner ruling #43) — the placed root Supervisor's
// cell, the instance's placed field, its roster position, all three settled by
// the compiler. So an `Assert::check` at ARBITRARY DEPTH inside a running body
// reaches the aggregator with no handle threaded and no cell read.
//
// That retires `Test.ck`'s two-`Region` `ck_test_cell` and its four
// `= intrinsic` special forms (`arm`/`head`/`entries`/`disarm`) — which were
// the entire condemned-compound allow-list — along with this page's own
// `outcome` / `note_failure` wire writes, which moved verbatim onto the
// aggregator's state (`AssertActor.ck`). What used to be "the per-test state
// cannot be threaded, so read it out of a cell" is now "the per-test state
// belongs to an actor, and an actor has an address."
//
// HOW A CALL GETS HERE. `Assert::check` / `Assert::is_true` / `Assert::equal`
// in a test body resolve to the OPERATIONS declared below — codegen's assert
// tier recognizes them by `OpId`, evaluates the predicate (`icmp` / the String
// byte compare) and materializes the predicate's source text, the hint, and the
// site span; on the freestanding test path it then calls THIS module's
// `soft_check` instead of the `ck_rt_assert_check` leaf (the `Alloc` →
// `Call(Arena::alloc)` retarget precedent — the injected call bypasses source
// resolution). `soft_check` therefore takes the evaluated boolean as an `Int`
// word (0/1) and the site span as three `Int` words: the compiled caller's ABI,
// stated manifestly.

mod Assert

effect Assert {
  /// <summary>The soft assert: observe `cond`, record a failure, and CONTINUE. Never raises.</summary>
  /// <param name="cond">The predicate. Its source text is materialized by the compiler and shipped with the observation.</param>
  /// <param name="hint">A non-empty AI-readable explanation of what the predicate was meant to establish.</param>
  fn check(cond: Bool, hint: String) -> Unit

  /// <summary>The boolean assert — `check` under the name that says the operand IS the truth being claimed. Renamed from `true` by the owner (#44): the literal owns that name, and a name is never overloaded across meanings.</summary>
  /// <param name="cond">The boolean being claimed. Its source text is materialized by the compiler.</param>
  /// <param name="hint">A non-empty AI-readable explanation.</param>
  fn is_true(cond: Bool, hint: String) -> Unit

  /// <summary>Soft equality — sugar for `check(a == b, hint)`, with the predicate text synthesized as `"&lt;a&gt; == &lt;b&gt;"`.</summary>
  /// <param name="a">The left operand.</param>
  /// <param name="b">The right operand. Compared by the operands' value form: one word for a scalar, a byte compare for a `String`.</param>
  /// <param name="hint">A non-empty AI-readable explanation.</param>
  fn equal<T>(a: T, b: T, hint: String) -> Unit

  /// <summary>The fatal sibling: raise `AssertViolation` when `cond` does not hold. DECLARED, NOT IMPLEMENTED — no sink lowers it today, and its raise needs the call trail that does not exist yet (#5/#46(8)).</summary>
  /// <param name="cond">The predicate.</param>
  /// <param name="hint">A non-empty AI-readable explanation.</param>
  fn guard(cond: Bool, hint: String) -> Unit

  test {
    fn check(cond: Bool, hint: String) -> Unit {}
    fn is_true(cond: Bool, hint: String) -> Unit {}
    fn equal<T>(a: T, b: T, hint: String) -> Unit {}
    fn guard(cond: Bool, hint: String) -> Unit {}
  }
}

// The retargeted soft-assert sink: hand the observation to the run's verdict
// aggregator. Soft semantics — this RETURNS; the test body continues past a
// failed assert (decisions-assert-model.md · [[assert-as-meta-observation]]).
//
// One line, and that is the whole point of the slice: everything this fn used
// to do by hand — read the ambient cell, poison the running test's flag, lay
// the wire entry down at the cell's cursor — is now an operation on a declared
// instance whose state IS the run's verdict.
fn soft_check(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit effect Verdict {
  Verdict::observe(passed, text, hint, site_file, site_start, site_end);
}

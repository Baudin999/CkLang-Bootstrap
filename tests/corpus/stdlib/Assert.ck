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
// `check`/`equal`/`guard`.
//
// The ops carry NO PROVIDER — the `Panic` precedent, not the `Log` one.
// `Panic::raise` is compiler-lowered (the LC10 error-return transform);
// `Assert::check` / `Assert::equal` are compiler-lowered by codegen's assert
// tier, which evaluates the predicate and materializes the predicate's own
// SOURCE TEXT (something no CkLang surface can spell) before calling the sink
// below. So there is no `test { }` block and no `mod X provides Assert`: the
// operation surface is a declaration the compiler recognizes by its `OpId`,
// located at the DRIVER seam (`ck_driver::compile::assert_ops`) — never by a
// name probe inside `ck_lower` or `ck_codegen`.
//
// Effect-operation signatures are not lifted by the type checker yet
// (`ck_types::panic_raise`), so the parameter types below are a manifest
// declaration of intent, not a checked contract. They are written as the ops
// are actually called.
//
// `guard` is DECLARED and NOT IMPLEMENTED — codegen's assert tier lowers
// `check` and `equal` only. Declaring it keeps the roster in one place; a
// `Assert::guard` call reaches no sink and fails honestly at codegen.
//
// impl: the soft-assert observation sink in CkLang (FS-test), what
// `ck_rt_assert_check` does in Rust today: emit one `AssertEvaluated` with
// the REAL evaluated boolean, predicate text, hint, and call site — and, on
// failure, poison the running test (set its failed flag) and record one
// wire-encoded `FailedAssert` entry for its `TestFailed` record. Execution
// ALWAYS continues — an assert is a NON-FATAL meta observation
// (decisions-assert-model.md · [[assert-as-meta-observation]]): soft-assert
// RETURNS, never raises, never aborts the body.
//
// HOW A CALL GETS HERE. `Assert::check` / `Assert::equal` in a test body
// resolve to the OPERATIONS declared above — codegen's assert tier recognizes
// them by `OpId`, evaluates the predicate (`icmp` / the String byte compare)
// and materializes the predicate's source text, the hint, and the site span;
// on the freestanding test path it then calls THIS module's `soft_check`
// instead of the `ck_rt_assert_check` leaf (the `Alloc` → `Call(Arena::alloc)`
// retarget precedent — the injected call bypasses source resolution).
// `soft_check` therefore takes the evaluated boolean as an `Int` word (0/1)
// and the site span as three `Int` words: the compiled caller's ABI, stated
// manifestly. This module deliberately does NOT declare fns named
// `check`/`equal`/`guard` — a module item would shadow the same-named
// operation (module items win path narrowing before the effect fallthrough),
// and the tier would silently stop seeing its own call sites.
//
// THE ROW IS NOT YET THE CHANNEL. `test fn f() -> Unit effect Assert` now
// NAMES something — a row entry that denotes no declared effect is E0506
// (slice 3a) — but naming is all it does: the row carries no provider handle,
// so an `Assert::check` at arbitrary depth still reaches the running test's
// state through `Test.ck`'s ambient cell. Retiring that cell needs the row to
// thread a provider INSTANCE (slice 3b) and the Assert actor to exist on the
// test path (slice 3c); the four condemned `Test` forms stay load-bearing
// until then. See docs/testing.md.
//
// The per-test state (failed flag, entry cursor/count, the two regions) is
// reached through `Test.ck`'s test cell (`Test::head()` / `Test::entries()`
// — see Test.ck's region layout law). A failed entry is laid down in the
// entries region in ck_rt::wire's exact `FailedAssert` encoding:
//
//   [c] kind u8 (0 Soft — the zero-filled/spill byte, never stored)
//   [c+1..c+5) pred_len u32 · [c+5..c+5+p) predicate bytes
//   [c+5+p] hint present u8 (1) · [c+6+p..c+10+p) hint_len u32
//   [c+10+p..c+10+p+h) hint bytes · then site file/start/end u32×3
//   entry size 22+p+h
//
// The word-store framing law (Meta.ck's header) holds at runtime offsets
// too: offsets strictly increase, each store's zero high-bytes are
// overwritten by the next field, and the final store's 4-byte spill lands in
// the next entry's kind byte (0) — overwritten again by that entry's first
// store if one follows, shipped as the correct zero if not.

mod Assert

effect Assert {
  /// <summary>The soft assert: observe `cond`, record a failure, and CONTINUE. Never raises.</summary>
  /// <param name="cond">The predicate. Its source text is materialized by the compiler and shipped with the observation.</param>
  /// <param name="hint">A non-empty AI-readable explanation of what the predicate was meant to establish.</param>
  fn check(cond: Bool, hint: String) -> Unit

  /// <summary>Soft equality — sugar for `check(a == b, hint)`, with the predicate text synthesized as `"&lt;a&gt; == &lt;b&gt;"`.</summary>
  /// <param name="a">The left operand.</param>
  /// <param name="b">The right operand. Compared by the operands' value form: one word for a scalar, a byte compare for a `String`.</param>
  /// <param name="hint">A non-empty AI-readable explanation.</param>
  fn equal<T>(a: T, b: T, hint: String) -> Unit

  /// <summary>The fatal sibling: raise `AssertViolation` when `cond` does not hold. DECLARED, NOT IMPLEMENTED — no sink lowers it today.</summary>
  /// <param name="cond">The predicate.</param>
  /// <param name="hint">A non-empty AI-readable explanation.</param>
  fn guard(cond: Bool, hint: String) -> Unit
}

// The retargeted soft-assert sink (see the header): observe, and on failure
// poison the running test + record the entry.
fn soft_check(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {
  let head = Test::head();
  let actor_id = Floor::load::<Int>(Floor::address_at(head, 4056::usize));
  Meta::assert_evaluated(actor_id, passed, text, hint, site_file, site_start, site_end);
  outcome(head, passed, text, hint, site_file, site_start, site_end);
}

// Route the outcome: a held predicate is done (the observation was emitted);
// a failed one records. Returns a dummy `0` (the bootstrap's value-position
// `match` shape — the caller discards it).
fn outcome(head: Region, passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
  match passed == 0 {
    true  -> note_failure(head, text, hint, site_file, site_start, site_end)
    false -> 0
  }
}

// The failure path: set the test's failed flag, append one wire-encoded
// `FailedAssert` entry at the entries cursor, and advance cursor + count.
// Soft semantics — this RETURNS; the test body continues.
fn note_failure(head: Region, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(head, 4064::usize), 1);
  let entry_region = Test::entries();
  let cursor = Floor::load::<Int>(Floor::address_at(head, 4072::usize));
  let p = Meta::str_len(text);
  let h = Meta::str_len(hint);
  Floor::store::<Int>(Floor::address_at(entry_region, cursor::usize + 1::usize), p);
  Meta::append_str(entry_region, cursor + 5, text);
  Floor::store::<Int>(Floor::address_at(entry_region, (cursor::usize + 5::usize) + p::usize), 1);
  Floor::store::<Int>(Floor::address_at(entry_region, (cursor::usize + 6::usize) + p::usize), h);
  Meta::append_str(entry_region, (cursor + 10) + p, hint);
  Floor::store::<Int>(Floor::address_at(entry_region, ((cursor::usize + 10::usize) + p::usize) + h::usize), site_file);
  Floor::store::<Int>(Floor::address_at(entry_region, ((cursor::usize + 14::usize) + p::usize) + h::usize), site_start);
  Floor::store::<Int>(Floor::address_at(entry_region, ((cursor::usize + 18::usize) + p::usize) + h::usize), site_end);
  Floor::store::<Int>(Floor::address_at(head, 4072::usize), ((cursor + 22) + p) + h);
  let count = Floor::load::<Int>(Floor::address_at(head, 4088::usize));
  Floor::store::<Int>(Floor::address_at(head, 4088::usize), count + 1);
  0
}

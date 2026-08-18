// string_eq — the P2.5 gating fixture: `String == String` equality, executed
// end-to-end under `ckc test`, BOTH directions.
//
// A `String` value is a `(ptr, len)` pair (S2). `Assert::equal(a, b, hint)`
// desugars to `check(a == b, hint)`, a NON-FATAL meta observation (P2.1); the
// `==` is dispatched by the operands' value form (manifest typing): a `String`
// operand is the two-word pair, so it lowers to a byte comparison — first a
// length check, then libc `memcmp` over the bytes (value `==` is a real byte
// compare, [[project_type_vs_value_operators]]). Empty strings compare equal
// without touching the pointers (`memcmp(_, _, 0)`).
//
//   - `strings_equal` — a PASSING direction: equal literals, and a `+`
//     concatenation compared to a literal (`"Hi, " + "world" == "Hi, world"`).
//   - `strings_differ` — a FAILING direction: `"a" == "b"` does NOT hold, so the
//     observation is emitted with `passed: false` and the test still RUNS TO
//     COMPLETION (non-fatal), reported `TestFailed`.
//
// `actor Main` is the corpus convention (every app has a Main); `ckc test` runs
// the `test fn`s, not the actor.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

// The passing direction: literal == literal (equal), and a concat result
// compared byte-for-byte against a literal.
test fn strings_equal() effect Assert {
  Assert::equal("hi", "hi", "equal literals compare equal");
  Assert::equal("Hi, " ++ "world", "Hi, world", "a concat equals the literal it spells");
}

// The failing direction: two different strings. The soft assert observes
// `passed: false` and the test runs to completion — non-fatal, not a crash.
test fn strings_differ() effect Assert {
  Assert::equal("a", "b", "a should not equal b");
}

// Assertions — assert-observation gating fixtures.
//
// Three top-level `test fn`s exercise the assert observation surface
// (`docs/assert.md`): a passing soft assert, a failing soft assert (the
// collect-all path: continues, fails the suite), and a failing
// `Assert::guard` (the fatal path: abandons the body, raises
// `AssertViolation`). These are forward-looking fixtures: running a `test fn`
// body — emitting the `AssertEvaluated` + `TestStarted` / `TestPassed` /
// `TestFailed` triad onto the `MetaStream` — is the job of the codegen path
// (lowering → Cranelift → run), which has not landed. Today they front-end
// clean and the integration test (`crates/ck_driver/tests/corpus.rs`) asserts
// only the order-1 lifecycle of `actor Main`.
//
// `actor Main` is empty: the corpus convention is that every app has a Main
// (so `ck` always has something to spawn), but the assertions live in the
// `test fn`s, not in the actor body.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

// The canonical R1 gating fixture: `Assert::check(1 + 1 == 2, "...")`. A
// passing soft assert emits one `AssertEvaluated { passed: true }` and the
// test wraps with `TestPassed`.
test fn arithmetic_holds() effect Assert {
  Assert::check(1 + 1 == 2, "addition produces the expected sum")
}

// A failing soft assert: emits `AssertEvaluated { passed: false }` and
// `TestFailed` with the failed observation in its `failed_asserts` list, but
// does **not** abort — soft asserts are collect-all.
test fn comparison_fails() effect Assert {
  Assert::check(2 * 3 == 7, "this product should be 6, not 7")
}

// A failing `Assert::guard`: emits the failing observation, abandons the
// body via the Panic transport, and `TestFailed` carries the violation. The
// subsequent assert is unreached (the guard's job).
test fn guard_violation_aborts() effect Assert {
  Assert::guard(1 == 2);
  Assert::check(true, "this line never runs");
}

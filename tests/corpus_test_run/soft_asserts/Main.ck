// soft_asserts — the P2.1 gating fixture: `test fn` execution + the soft
// `Assert` observation, both directions.
//
// An `assert` is a NON-FATAL observation on the meta substrate — not an error,
// not a raised panic (decisions-assert-model.md · [[assert-as-meta-observation]]).
// On both pass AND fail it emits an `AssertEvaluated` and EXECUTION CONTINUES; a
// failed soft assert poisons the test (the suite fails) but never abandons the
// body. These two `test fn`s prove exactly that under `ckc test`:
//
//   - `one_equals_one`  — a passing soft assert: `AssertEvaluated { passed: true }`
//                         then `TestPassed`.
//   - `one_equals_two`  — a failing soft assert: `AssertEvaluated { passed: false }`
//                         then `TestFailed` — the test still RAN TO COMPLETION
//                         (its `TestFailed` proves the body reached its end).
//
// `Assert::equal(a, b, hint)` is stdlib sugar for `Assert::check(a == b, hint)`;
// the floor primitive is `check`. `Int` `==` lowers to `icmp eq`. Everything
// here is `Int` / `String` literals — the minimal literal-assert vertical.
//
// `actor Main` is the corpus convention (every app has a Main); `ckc test` runs
// the `test fn`s, not the actor.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

// A passing soft assert — `1 == 1` holds, so this test passes.
test fn one_equals_one() effect Assert {
  Assert::equal(1, 1, "one equals one")
}

// A failing soft assert — `1 == 2` does not hold. The observation is emitted
// with `passed: false`, the test is reported FAILED, and (crucially) it still
// ran to completion: non-fatal, not a crash.
test fn one_equals_two() effect Assert {
  Assert::equal(1, 2, "one should not equal two")
}

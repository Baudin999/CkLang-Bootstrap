// Main — the calculator app: the entry actor that evaluates a few expressions
// and logs each outcome, and the tests that pin the two failure lanes.
//
// Like greeter/ and route/, this app *consumes* the stdlib `Log` effect and
// names no provider — the sibling `config.dev.ck` binds `Log <- StdoutLog` for
// the run path. The work it logs comes from its own regular module `Calc`;
// cross-module references are fully qualified, there are no imports
// (docs/modules.md · "Imports — none"). The runtime starts the project at
// `actor Main` in `Main.ck` (docs/modules.md · "Entry point").
//
// FAILURE MODEL (docs/errors.md): `Calc::evaluate` RETURNS `i64 or
// Calc::CalcErr` — it traps the only raise (the runtime's `IntegerOverflow`) at
// its own boundary, so `Main` sees a single return surface, carries no `effect
// Panic`, and installs no `catch`. The outcome is handled by matching. Every
// construct is traceable to the design docs; this file invents nothing.

mod Main

// --- Rendering an outcome -------------------------------------------------
//
// A pure helper that turns the `i64 or Calc::CalcErr` return into a line: the
// number on success, or the error's `hint` on failure. Reading `err.hint` is
// the `Error` header field every variant carries (docs/stdlib/type_err.md);
// `Show::show` renders the `i64`, the renderer todo/ uses for ids. No effects —
// the compiler attaches the `Alloc<Ctx>` marker, never spelled
// (docs/stdlib/effect_alloc.md).
fn render(outcome: i64 or Calc::CalcErr) -> String {
  match outcome {
    n: i64            -> Show::show(n)
    err: Calc::CalcErr -> "error: " ++ err.hint
  }
}

// --- Entry actor ----------------------------------------------------------
//
// Evaluate two expressions and log each outcome. The first, `(2 + 3) * 4`,
// succeeds and logs `20`. The second, `1 / 0`, exercises the RETURNED-error
// lane: `evaluate` returns `CalcErr::DivByZero`, which `render` turns into its
// hint. `spawn` declares only `effect Log` — `Calc::evaluate` is pure.
actor Main {
  fn spawn() -> Unit effect Log {
    let ok = Calc::Expr::Mul {
      left:  Calc::Expr::Add { left: Calc::Expr::Lit { value: 2 }, right: Calc::Expr::Lit { value: 3 } },
      right: Calc::Expr::Lit { value: 4 },
    };
    Log::info("(2 + 3) * 4 = " ++ render(Calc::evaluate(ok)));

    let by_zero = Calc::Expr::Div {
      left:  Calc::Expr::Lit { value: 1 },
      right: Calc::Expr::Lit { value: 0 },
    };
    Log::info("1 / 0 = " ++ render(Calc::evaluate(by_zero)));
  }

  // Every actor carries a `test {}` block (docs/actors.md · "test"). `Main` has
  // no state and nothing consumes its mock, so it is empty; what `Main` verifies
  // lives in the `test fn`s below.
  test {}
}

// --- Tests: pure, no effects, no mocks ------------------------------------
//
// `Calc::evaluate` is pure, so its tests construct expression ASTs directly and
// match the returned `i64 or Calc::CalcErr` — no effect resolves and no mock is
// named (contrast todo/, which names `(store: TaskStore)`). Tests assert; they
// never raise (docs/compiler-level-testing.md).

// The happy path: a nested expression folds to a single value. `4 + 2*3`
// associates as `Add(Lit 4, Mul(Lit 2, Lit 3))` and evaluates to 10.
test fn evaluates_a_nested_expression() effect Assert {
  let e = Calc::Expr::Add {
    left:  Calc::Expr::Lit { value: 4 },
    right: Calc::Expr::Mul { left: Calc::Expr::Lit { value: 2 }, right: Calc::Expr::Lit { value: 3 } },
  };
  match Calc::evaluate(e) {
    n: i64             -> Assert::equal(n, 10, "4 + 2*3 = 10")
    err: Calc::CalcErr -> Assert::check(false, "a well-formed expression must not error: " ++ err.hint)
  }
}

// The RETURNED-error lane: dividing by zero yields `CalcErr::DivByZero` as an
// ordinary returned value, matched by variant — not raised (docs/errors.md).
test fn division_by_zero_is_a_returned_error() effect Assert {
  let e = Calc::Expr::Div {
    left:  Calc::Expr::Lit { value: 1 },
    right: Calc::Expr::Lit { value: 0 },
  };
  match Calc::evaluate(e) {
    Calc::CalcErr::DivByZero -> { }
    n: i64                   -> Assert::check(false, "1 / 0 must not produce a number")
    Calc::CalcErr::Overflow  -> Assert::check(false, "expected DivByZero, not Overflow")
  }
}

// The RAISE lane, converted: multiplying past the `i64` range makes the runtime
// raise `IntegerOverflow` (docs/stdlib/type_primitives.md · "Integer overflow
// traps"); `evaluate`'s boundary `catch` converts it to a RETURNED
// `CalcErr::Overflow`, so the test sees it as an ordinary returned error rather
// than a raise it would have to trap itself (docs/errors.md · "catch"). The
// literal is `i64::MAX`, so doubling it overflows.
test fn overflow_is_trapped_and_returned() effect Assert {
  let e = Calc::Expr::Mul {
    left:  Calc::Expr::Lit { value: 9223372036854775807 },
    right: Calc::Expr::Lit { value: 2 },
  };
  match Calc::evaluate(e) {
    Calc::CalcErr::Overflow  -> { }
    n: i64                   -> Assert::check(false, "i64::MAX * 2 must overflow, not produce a number")
    Calc::CalcErr::DivByZero -> Assert::check(false, "expected Overflow, not DivByZero")
  }
}

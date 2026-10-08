// Main — the Fibonacci app: an entry actor that logs a couple of Fibonacci
// numbers, and the tests that pin the sequence and check the two definitions
// against each other.
//
// Like greeter/, route/, and calc/, this app *consumes* the stdlib `Log` effect
// and names no provider — the sibling `config.dev.ck` binds `Log <- StdoutLog`
// for the run path. The work it logs comes from its own regular module `Fib`;
// cross-module references are fully qualified, there are no imports
// (docs/modules.md · "Imports — none"). The runtime starts the project at
// `actor Main` in `Main.ck` (docs/modules.md · "Entry point").
//
// `Fib::fib` and `Fib::fib_linear` are total and pure — no effect row, no `or`
// error surface — so `Main` installs no `catch` and the tests match no error
// variant (contrast calc/, whose tests exist to pin the failure lanes). Every
// construct is traceable to the design docs; this file invents nothing.

mod Main

// --- Entry actor ----------------------------------------------------------
//
// Log two Fibonacci numbers, one from each definition, to show both are callable
// and agree. `Fib::fib(10)` is `55` and `Fib::fib_linear(20)` is `6765`
// (docs/stdlib/type_primitives.md · unsigned integers — both well within `u64`).
// `spawn` declares only `effect Log`; the `Fib` functions are pure, so they add
// nothing to the effect row. `Show::show` renders each `u64` for the message,
// the same renderer counter/ uses for its total.
actor Main {
  fn spawn() effect Log -> Unit {
    Log::info("fib(10) = " ++ Show::show(Fib::fib(10)));
    Log::info("fib_linear(20) = " ++ Show::show(Fib::fib_linear(20)));
  }

  // Every actor carries a `test {}` block (docs/actors.md · "test"). `Main` has
  // no state and nothing consumes its mock, so it is empty; what `Main` verifies
  // lives in the `test fn`s below.
  test {}
}

// --- Tests: pure, no effects, no mocks ------------------------------------
//
// `Fib::fib` and `Fib::fib_linear` are pure, so their tests call them directly
// and assert the result — no effect resolves and no mock is named (contrast
// todo/, which names `(store: TaskStore)`). Tests assert; they never raise
// (docs/compiler-level-testing.md).

// The two base cases, read straight off the definition: `fib(0) = 0` and
// `fib(1) = 1` (docs/syntax.md — numeric literals take the `u64` of the
// surrounding call and comparison).
test fn base_cases_are_zero_and_one() effect Assert {
  Assert::equal(Fib::fib(0), 0, "fib(0) = 0");
  Assert::equal(Fib::fib(1), 1, "fib(1) = 1")
}

// A known interior value: `fib(10) = 55`, exercising the recursive arm rather
// than a base case.
test fn computes_a_known_value() effect Assert {
  Assert::equal(Fib::fib(10), 55, "fib(10) = 55")
}

// The two definitions must agree on every input. The list literal pins its
// element type and size bound with the turbofish — `[…]::List<u64, 6>` — because a
// literal produces its own complete type under synthesis-only inference, and the
// bound is part of it (docs/syntax.md · "Collection literals"; [[project_bounded_
// collections]]). Iterating it with `for-in` and asserting per element is the
// side-effect-per-element case `for` exists for (docs/syntax.md · "One loop
// primitive"); `Assert::equal` is the ambient assert effect, never spelled in the
// row (docs/stdlib/effect_assert.md).
test fn the_two_definitions_agree() effect Assert {
  for n in [0, 1, 2, 5, 10, 20]::List<u64, 6> {
    Assert::equal(
      Fib::fib(n),
      Fib::fib_linear(n),
      "the naive and linear definitions agree at n = " ++ Show::show(n)
    );
  }
}

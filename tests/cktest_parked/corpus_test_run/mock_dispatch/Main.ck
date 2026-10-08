// mock_dispatch — the E2 gating fixture: a `test fn` that takes an effect as a
// parameter, and the effect operation it (transitively) calls dispatching to
// the effect's bundled `test { }` mock rather than to a production provider.
//
// This is compile-time dependency injection for tests (`docs/effects.md` ·
// "Mocks as parameters"; `docs/impl/runtime/R6-mocked-effects.md`). `Beacon`
// declares an operation `ping` and a bundled mock whose `fn ping` body is a
// single soft `Assert::check` — observable with today's constructs (the P2.1
// soft-assert leaf). Crucially, `Beacon` has **no** production provider: no
// `mod … provides Beacon`. So an interface call `Beacon::ping()` would be
// `E0503` (no provider) in a normal run. Under `ckc test`, the effect parameter
// `b: Beacon` routes `Beacon::ping` to the mock — and the mock's assert firing
// is the proof the dispatch reached it.
//
// `actor Main` is the corpus convention (every app has a Main); `ckc test` runs
// the `test fn`, not the actor.

mod Main

// An effect with a bundled `test { }` mock, and no production provider. The
// mock's `fn ping` is observable with today's constructs — one soft assert. The
// predicate is `1 == 1` (the proven `icmp eq` path a soft assert lowers through
// today; a bare `true` literal is a later codegen slice) — trivially true, so
// the assert holds and its firing is the dispatch proof.
effect Beacon {
  fn ping() -> Unit
  test {
    fn ping() -> Unit { Assert::check(1 == 1, "beacon mock dispatched") }
  }
}

// A fn under test that calls the interface op. Its effect row names `Beacon`.
fn do_ping() effect Beacon -> Unit {
  Beacon::ping()
}

// The test binds the mock as a parameter. Calling `do_ping()` reaches
// `Beacon::ping`, which — under E2 — dispatches to `Beacon`'s bundled mock, so
// the mock's `Assert::check(true, …)` fires and the test PASSES.
test fn ping_dispatches(b: Beacon) {
  do_ping()
}

actor Main {
  fn spawn() {}
  test {}
}

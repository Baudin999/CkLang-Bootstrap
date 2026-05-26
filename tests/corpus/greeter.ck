// Greeter — the smallest app that shows the effect / test loop and
// callee-driven effect resolution (an effect needs no per-actor binding).
//
// Every construct here is traceable to the design docs (cited inline); this
// file invents nothing. It is reference material, not a parser fixture.

mod Greeter

// --- The effect: an interface plus its in-memory mock --------------------
//
// `Log` is a real stdlib effect (docs/stdlib/effect_log.md: info / warn /
// error). An effect declaration bundles the operation signatures with a
// `test { }` mock — the mock is part of the contract, every effect ships
// one. The mock here captures emitted lines so a test can assert on them
// (docs/stdlib/effect_log.md: "captures emitted lines in a List<String>").
effect Log {
  fn info(line: String) -> Unit

  test {
    state { entries: List<String> = [] }
    fn info(line: String) -> Unit { entries.append(line) }

    // A `seed fn` is test *setup*: it seeds/resets the mock's state before a
    // test exercises it — it is not a getter. (docs/effects.md: the File
    // mock's `seed fn clear() -> Unit { files.clear() }`.)
    seed fn clear() -> Unit { entries.clear() }
  }
}

// --- A function that depends on the effect -------------------------------
//
// `greet` declares its dependency in its effect row (`effect Log`) but does
// NOT name a provider — it depends on the interface, and `Log` resolves to a
// provider by the rules below. Body is verbatim from docs/effects.md
// ("Log::info(\"Hi, \" + name)").
fn greet(name: String) -> Unit effect Log {
  Log::info("Hi, " + name)
}

// --- Resolution: the interface, not a provider ---------------------------
//
// `greet` names the `Log` *interface*, and so does this actor's computed effect
// set (its `spawn` needs Log because `greet` does). It binds no provider —
// there is no per-actor binding slot. HOW `Log` resolves is decided by the
// rules in docs/effects.md · "Resolving an effect to a provider": `Log` has
// several sinks (a stdout `Log`, a file `Log`), so a production build selects
// one for its environment in a `config.{env}.ck` (`Log <- StdoutLog`) — the
// same step the todo corpus shows. That choice is per environment, never per
// actor, so a name can't mean two implementations in two places.
//
// This file deliberately stops short of that config: greeter exists to show the
// effect + *test* loop, which needs no binding at all — testing routes through
// the interface's mock implicitly (see the test below). Production wiring is
// the todo corpus's job.
actor Main {
  spawn() -> Unit effect Log {
    greet("world")
  }

  // Every actor carries a `test {}` block — no exceptions, leaf entry actor or
  // not (docs/actors.md · "test"). Main has no state and nothing consumes its
  // mock, so the block is empty: the compiler infers an empty `spawn`, and
  // `test {}` is the whole ceremony — never the hollow `spawn() {}`.
  test {}
}

// --- Test: the effect's own mock, auto-selected --------------------------
//
// In a test the effect resolves to its built-in `test` mock instead of the
// production provider — automatically, by being in a test. Naming `(l: Log)`
// gives the test a handle to that mock so it can assert on captured state
// (docs/effects.md: "Mocks as parameters"). `greet` routes to the mock; the
// body is verbatim from docs/effects.md's `say_hello` test.
//
// To customize the mock you do NOT overload the effect or bind a provider —
// you derive a test-only effect: `effect ExtraTestLog with Log { test { ... } }`
// reuses Log's interface and supplies only a different mock, then a test names
// it (`test fn f(l: ExtraTestLog)`). Same `with` as records: change one facet,
// keep the rest.
test fn greet_uses_the_name(l: Log) {
  greet("Vincent")
  expect::equal(l.entries[0], "Hi, Vincent")
}

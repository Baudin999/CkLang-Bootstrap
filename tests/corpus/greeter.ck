// Greeter — the smallest complete app that shows the effect / test loop and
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
// NOT choose a provider — the call site's context injects one. Body is
// verbatim from docs/effects.md ("Log::info(\"Hi, \" + name)").
fn greet(name: String) -> Unit effect Log {
  Log::info("Hi, " + name)
}

// --- Production: no binding, because there is no choice ------------------
//
// The entry actor just uses the effect. It does NOT name a provider — there
// is no `uses` block and no `<-`. An actor's effects are read off its slots'
// effect rows (`spawn` here needs Log because `greet` does), and each effect
// resolves project-globally to its one production provider. WHICH concrete
// provider (a stdout `Log` vs. a file `Log`) is selected once per environment
// by infra-as-code config (dev / prod), never per actor — so a name can't
// mean two implementations in two places. Binding is not a source-level choice.
actor Main {
  spawn() -> Unit effect Log {
    greet("world")
  }

  // OPEN QUESTION (let's discuss): docs/actors.md says every actor must
  // include a `test { }` mock. For a leaf entry actor like Main — which
  // nothing else spawns or sends to — what should that mock contain? The
  // doc's own minimal example writes `test { spawn() {} }`, an empty
  // do-nothing body, which is the hollow construct you flagged. I've left
  // it out here rather than write a meaningless one.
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

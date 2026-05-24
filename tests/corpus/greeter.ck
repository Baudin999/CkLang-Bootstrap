// Greeter — the smallest complete app that shows the effect / provider /
// test loop and what `uses` actually does.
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

// --- Production injection: this is what `uses` / `<-` is for -------------
//
// The entry actor binds the abstract `Log` effect to a concrete provider.
// `Log <- StdoutLog` reads "Log is supplied by StdoutLog". `StdoutLog` is a
// provider the runtime ships (docs/effects.md: "Production providers will
// likely include `mod StdoutLog provides Log`") — the app references it, it
// does not implement it. At link time every `Log::*` call inside this actor
// routes to StdoutLog; if `Log` were unbound the compiler refuses to link.
actor Main {
  uses { Log <- StdoutLog }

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

// --- Test injection: the same call, a different provider -----------------
//
// No actor, no `uses`. The mock is injected as a parameter — naming the
// effect type `Log` asks for its bundled `test` mock (docs/effects.md:
// "Mocks as parameters"). `greet` routes to the mock instead of stdout, and
// we assert on what it captured. Body is verbatim from docs/effects.md's
// `say_hello` test.
test fn greet_uses_the_name(l: Log) {
  greet("Vincent")
  expect::equal(l.entries[0], "Hi, Vincent")
}

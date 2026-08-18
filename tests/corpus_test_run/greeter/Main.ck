// Main — the Greeter app: the smallest program that shows the effect / test
// loop and callee-driven effect resolution.
//
// Greeter does ONE thing: greet a name through the `Log` capability. It is the
// minimal counterpart to the todo corpus — where todo *authors* a domain effect
// (`TaskStore`) and wires providers, greeter just *consumes* a stdlib effect
// (`Log`; docs/stdlib/effect_log.md) and tests against its bundled mock.
//
// `Log` is a stdlib effect, so this app does NOT declare it: a second
// `effect Log` would be a project-global name-uniqueness compile error
// (docs/effects.md · "Name uniqueness"; the E0501 collision is noted in
// docs/stdlib/effect_log.md · "Customizing the mock without a provider"). The
// app names the interface; resolution is callee-driven.
//
// The runtime starts a project at `actor Main` in `Main.ck` (docs/modules.md ·
// "Entry point"), so the entry actor lives here in `mod Main`.
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.
//
// IMPL NOTE: this is full intended CkLang, not what the bootstrap slice runs
// today. The multi-statement `test fn` body is `;`-terminated per docs/syntax.md
// ("`;` terminates every statement; newlines are trivia"), so it parses cleanly.
// What still fails is stdlib resolution: the single-file loader can't yet resolve
// the stdlib `Log` effect or `LogLevel` type (the stdlib-unit slice is unbuilt),
// so both surface as E0301. Those two gaps are *trapped* in `greeter/trap.md`,
// full both ways — green while the names are unresolvable, RED the moment stdlib
// resolution lands, forcing the trap to ratchet up to the clean lifecycle.

mod Main

// --- A function that depends on the effect --------------------------------
//
// `greet` declares its dependency in its effect row (`effect Log`) but names no
// provider — it depends on the `Log` interface, which resolves callee-driven
// (docs/effects.md · "Resolving an effect to a provider"). `Log::info` is an
// effect operation, called in `::` form. Body is verbatim from docs/effects.md.
fn greet(name: String) -> Unit effect Log {
  Log::info("Hi, " ++ name)
}

// --- Entry actor ----------------------------------------------------------
//
// `Main` runs the greeting. Its `spawn` needs `Log` because `greet` does, and it
// binds no provider — there is no per-actor binding slot (docs/actors.md ·
// "Effects are resolved callee-driven"). It names the `Log` interface, so a
// provider is resolved callee-driven (docs/effects.md · "Resolving an effect to
// a provider"). Because `Log` ships several sinks — StdoutLog / StderrLog /
// FileLog (docs/stdlib/effect_log.md · "Standard providers") — the interface has
// 2+ implementations, and there is no silent default (only `Meta` has one). So
// the PRODUCTION path resolves `Log` only because the sibling `config.dev.ck`
// picks one with `Log <- StdoutLog`; without it, `ck run` would be a resolution
// error. That one binding is what makes Greeter a complete, runnable app.
//
// *Tuning* the sink (the minimum level) is a different layer again: the
// `LOG_LEVEL` runtime value in a `.env.{env}` file (docs/configuration.md), never
// `config.{env}.ck`. Greeter ships no `.env` because `LOG_LEVEL` defaults to
// `info`, which is what it wants.
//
// The TEST path needs neither file: a test resolves `Log` to its bundled mock
// implicitly (below), and the mock ignores `LOG_LEVEL`.
actor Main {
  fn spawn() -> Unit {
    greet("world"::String)
  }

  // Every actor carries a `test {}` block — no exceptions, leaf entry actor or
  // not (docs/actors.md · "test"). `Main` has no state and nothing consumes its
  // mock, so the block is empty: the compiler infers an empty `spawn`, and
  // `test {}` is the whole ceremony — never the hollow `spawn() {}`. What `Main`
  // verifies is app-specific and lives in the `test fn` below.
  test {}
}

// --- Test: the effect's own mock, resolved implicitly ----------------------
//
// In a test the effect resolves to its built-in `test` mock instead of a
// production provider — automatically, by being in a test (docs/effects.md ·
// "Writing tests"). Naming `(l: Log)` hands the test the mock's state so it can
// assert on the captured lines: the stdlib `Log` mock records each emitted line as
// a `LogLine { level, message }` in `entries: List<LogLine>` (docs/stdlib/effect_log.md
// · "The test mock"). Inspection reads that state field directly — there is no getter
// (docs/effects.md · "Mocks as parameters"). Recording the level, not just the text,
// is what lets the test below assert the greeting logged at `Info`. Body matches
// docs/effects.md's `say_hello` test.
//
// To customize the mock you do NOT redefine `Log` or bind a provider — you
// derive a test-only effect with `with`: `effect ExtraTestLog with Log { test { … } }`
// reuses Log's interface and supplies only a different mock, then a test names
// it (`test fn f(l: ExtraTestLog)`). Same `with` as records: replace the named
// members, keep the rest. (`ExtraTestLog` is a new, unique effect name, so it
// does not collide with `Log` the way a second `effect Log` would.)
test fn greet_uses_the_name(l: Log) effect Assert {
  greet("Vincent"::String);
  Assert::equal(l.entries[0].message, "Hi, Vincent", "greets the given name");
  Assert::equal(l.entries[0].level, Log::LogLevel::Info, "greeting is logged at Info level");
}

//test fn greet_uses_the_name2(l: Log) {
//  greet("Peter Pan");
//  Assert::equal(l.entries[0].message, "Peter Pan", "greets the given name");
//  Assert::equal(l.entries[0].level, Log::LogLevel::Info, "greeting is logged at Info level");
//}

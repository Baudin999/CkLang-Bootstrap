// Main — the canonical "hello, world", written as a real CkLang app.
//
// Printing is not a free statement: the only way to emit text is the `Log`
// capability, so even the smallest program declares an effect. `spawn` prints
// the greeting through `Log::info`, naming the `Log` *interface* and binding no
// provider — resolution is callee-driven (docs/effects.md · "Resolving an
// effect to a provider"). This is greeter/ stripped to its core: greeter adds a
// parameter and a test; hello-world just prints one fixed line.
//
// `Log` is a stdlib effect, so this app does NOT declare it — a second
// `effect Log` would be a project-global name-uniqueness compile error
// (docs/stdlib/effect_log.md · "Customizing the mock without a provider").
//
// `Log` ships three sinks — StdoutLog / StderrLog / FileLog — so the interface
// has 2+ implementations and there is no silent default. The PRODUCTION path
// resolves `Log` only because the sibling `config.dev.ck` picks one with
// `Log <- StdoutLog`; that one binding is what makes this a complete, runnable
// program. (docs/effects.md · "Resolving an effect to a provider".)
//
// Every actor carries a `test {}` block (docs/actors.md · "test"); empty here
// because `Main` owns no state and has nothing to mock — the compiler infers an
// empty `spawn` for the test, and `test {}` is the whole ceremony.
//
// IMPL NOTE: this is full intended CkLang, not what the bootstrap slice runs
// today. The single-file loader cannot yet resolve the stdlib `Log` effect (the
// stdlib-unit slice is unbuilt), so loading this app currently fails with E0301
// on `Log`. That exact failure is *trapped* in `ck_driver/tests/corpus.rs`
// (`hello_world_traps_unresolved_stdlib_log_until_resolution_lands`): the trap
// is full both ways — it stays green while `Log` is unresolvable and goes RED
// the moment stdlib resolution lands, forcing the test to ratchet up to assert
// the clean lifecycle and the logged "hello, world" line.

mod Main

actor Main {
  fn spawn() -> Unit effect Log {
    Log::info("hello, world")
  }
  test {}
}

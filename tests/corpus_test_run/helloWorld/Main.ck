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
// because `Main` owns no state and has nothing to mock — an empty `test {}` is
// pure ceremony and drops with the §2a sugar.
//
// IMPL NOTE: under the §2a desugar (`plan_actor_state.md`) this block IS
// `record Main` (just the `id: ActorId` header — no bindings) plus a user
// `impl ActorSpawn<Main>` and the compiler-generated `impl Actor<Main>`;
// Bootstrap has the Supervisor spawn it (`Spawn::spawn::<Main::Main>(sup)` —
// the one spawn law, Supervisor.ck) through the ordinary
// coherence row. `ckc run` proves the whole path (`fs8_default_run`): prints
// `hello, world`, exits 0, freestanding.

mod Main

actor Main {
  fn spawn() -> Unit effect Log {
    Log::info("hello, world")
  }
  test {}
}

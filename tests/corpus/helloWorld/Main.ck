// Main — the canonical "hello, world" shaped as a real CkLang app.
//
// `Main` boots through the universal root supervisor (docs/impl/runtime/
// substrate-and-supervisor.md). The `spawn` body binds the greeting as a
// local; printing it requires the `Log` effect, whose stdlib resolution is
// not yet wired through the bootstrap loader — until that lands, the body
// stays effect-free so the file resolves cleanly on every order of the
// runtime cascade (the body is unevaluated at order 1, evaluated at order
// 2, and gains its `Log::info(greeting)` line when stdlib resolution makes
// `Log` reachable).
//
// Every actor carries a `test {}` block (docs/actors.md · "test"); empty
// here because `Main` owns no state and has nothing to mock.
//
// The corpus test in `crates/ck_driver/tests/corpus.rs` asserts the actor's
// lifecycle today and ratchets toward asserting the printed greeting as the
// runtime grows.

mod Main

actor Main {
  spawn() {
    let greeting = "hello, world";
  }
  test {}
}

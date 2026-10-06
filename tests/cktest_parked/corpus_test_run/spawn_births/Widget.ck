// Widget — the born actor, in its own module page (one actor per module file:
// the §2a desugar emits `ck_start` / `ck_drain` at module scope, and the start
// site in `mod Main` calls them module-qualified).
//
// It declares NO `receive`, which is the shape this app exists for. Under §3a a
// receive-less actor started below a supervisor is TRANSIENT: nothing can ever
// address it, so it is never registered and its one region ends with its
// `spawn`. Its whole lifetime IS this body.

mod Widget

actor Widget {

  // The only evidence the birth happened. An empty `spawn` would leave this app
  // asserting exit 0, which a program that never started the child would also
  // satisfy — the line is what makes the gate mean something.
  fn spawn() -> Unit effect Log {
    Log::info("widget alive\n");
  }
}

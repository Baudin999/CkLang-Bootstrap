// Sink — the receiving actor of the exchange, in its own module page (one
// actor per module file: the §2a desugar emits `ck_start` / `ck_send_Ping` /
// `ck_drain` at module scope, and the send site in `mod Main` calls them
// module-qualified).

mod Sink

// The message type, defined OUTSIDE the actor so both sides agree on the type
// and its size (CLAUDE.md · the actor model). It lives on the RECEIVER's page
// because the send site rewrites to `Sink::ck_send_Ping(…)` — the send fn is
// generated in the message's module. A `record` and not a bare `data` variant:
// the payload is copied into the ring at enqueue, so the type needs a
// calculable ABI row (E0307).
record Ping {}

actor Sink {

  fn spawn() -> Unit {}

  // The one slot. Dispatch is BY TYPE — a `Ping` routes here, and no `match`
  // decides it. `stop()` releases this instance's region and drops it from the
  // registry, which is what lets the root pump exit.
  fn receive<Ping>(m: Ping) -> Unit {
    announce();
  }

  // Helper — it touches `stop`, so under §2a it takes the receiver
  // (`announce()` becomes `SinkOps::announce(c)`; `stop()` becomes
  // `Actor::stop(c)` — a helper stopping the actor is exactly as legal as a
  // `receive` body doing it, plan §7).
  fn announce() -> Unit effect Log {
    Log::info("ping received\n");

    stop();
  }
}

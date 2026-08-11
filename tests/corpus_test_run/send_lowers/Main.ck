// send_lowers — the two-actor EXCHANGE stone, graduated from the app parked
// as `send_pending`.
//
// Parked, this app existed to pin a compile-time failure. Send/receive TYPING
// had landed, but the transport had not: a `send` reaching the lowering pass
// was an honest spanned error, so `ckc run tests/corpus/send_pending` failed
// AT COMPILE TIME and the app's job was to hold that error still. Its own
// header named the graduation: "when the spawn lowering lands, `make` is
// replaced by the real `Sink::spawn()` and this app graduates into an actual
// two-actor exchange". Both landed — actor birth (`Actor::start`, §5/§8) and
// the route from a handle's `send` to the instance's mailbox ring (§4:
// registry → ring → drain) — so the app is the exchange it promised to
// become, and the `_pending` in its name is retired with the error it pinned.
//
// Three things were forced by the surface that landed:
//
//   - `make()` is gone. It was the bootstrap stand-in for a real actor
//     reference — a fn declaring `-> Sink` whose body raised, so that
//     `Nothing` could flow into the declared surface. An actor is now brought
//     to life by the one spawn law, `Actor::start::<Sink::Sink>()`, which
//     returns a real `ActorRef<Sink::Sink>`; a stand-in that raises would be
//     a faked body, which the corpus forbids.
//   - `Sink` moved to its own module page. The §2a desugar emits `ck_start` /
//     `ck_send_*` / `ck_drain` at MODULE scope and the generated call sites
//     qualify them by module, so two actors in one file collide on those
//     names (E0304 `duplicate top-level declaration ck_start`) — one actor
//     per module file. The message type moves with the receiver, because the
//     send site rewrites to `<message module>::ck_send_<Msg>`.
//   - `data Msg { Ping }` became `record Ping {}`. A message payload is
//     COPIED into the ring at enqueue, so its type needs a calculable ABI row
//     (E0307); an all-bare union has no frame and therefore no row. A record
//     has one — this is the shape `counter/` ships.
//
// Proof: `Main` brings a `Sink` to life and sends it one `Ping`. Nothing in
// `Main` prints; the line comes out of `Sink`'s `receive<Ping>` slot, so it
// can only appear if the birth seated a region, the enqueue copied the
// message into that instance's ring, and the drain dispatched it to the slot
// selected BY TYPE. The handler then `stop()`s, which releases the region and
// empties the registry — the root pump's exit condition, and thus exit 0.
// Output: `ping received`, exit 0.

mod Main

actor Main {
  // The supervision logic, run by Bootstrap through the one spawn law
  // (`Spawn::spawn::<Main::Main>(sup)` — Supervisor.ck). The generated root
  // pump is appended after this body: it drains `sink` until the registry
  // empties (§3a — program exit IS the registry emptying).
  fn spawn() -> Unit {
    let sink: ActorRef<Sink::Sink> = Actor::start::<Sink::Sink>();
    sink.send(Sink::Ping {});
  }
}

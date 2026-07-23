// send_pending — the MA2c stone: a `send` that TYPE-CHECKS but does not LOWER.
//
// Send/receive TYPING landed at MA2c: `c.send(Msg::Ping)` below is checked
// against `Sink`'s receive set (`receive<Msg>` accepts it — docs/actors.md ·
// "Multi-typed receive"), and the receive body checks with its binder seeded.
// What does NOT exist yet is the transport: the CkLang `Mailbox.ck` +
// `Scheduler.ck` floor is MA3's slice, so a send reaching the lowering pass is
// an honest spanned error ("the `send` … does not lower yet"), never a
// silently-dropped statement. `ckc run tests/corpus/send_pending` therefore
// FAILS AT COMPILE TIME with that error — this app exists to pin it (the
// LoopUnsupported precedent, gated by `ck_driver/tests/send_pending_run.rs`).
//
// The actor reference itself is manufactured through the one channel that
// types today: `make()` below declares `-> Sink` (the manifest annotation the
// MA2c lift reads as the actor reference) and its body raises — `Nothing`
// flows into any declared surface. Actor CREATION (`Sink::spawn()` returning
// `Actor<Sink>`) now PARSES and TYPE-CHECKS (the `<Actor>::spawn()` front-end
// slice), but does not LOWER yet — see the sibling `spawn_pending` app that
// pins that. When the spawn lowering lands, `make` is replaced by the real
// `Sink::spawn()` and this app graduates into an actual two-actor exchange.

mod Main

trait Error { hint: String }

data NoActorRef composes Error {
  Creation,
}

data Msg {
  Ping,
}

actor Main {
  fn spawn() -> Unit {
    let c = make();
    c.send(Msg::Ping);
  }

  test {}
}

actor Sink {
  fn spawn() -> Unit {}

  fn receive<Msg>(_) {}

  test {}
}

// The bootstrap stand-in for `Sink::spawn()` — see the header comment.
fn make() -> Sink {
  Panic::raise(NoActorRef::Creation, "actor creation (Sink::spawn()) does not exist yet — MA4's slice")
}

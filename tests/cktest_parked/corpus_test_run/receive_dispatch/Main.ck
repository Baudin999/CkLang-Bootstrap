// receive_dispatch — the stone that declared `receive<T>` slots COMPILE.
//
// Two receive slots for two DISTINCT message types (the one-slot-per-type
// law, decisions-scheduler-model.md · "The scheduler is an actor"): under the
// §2a desugar each slot becomes an `impl Receive<Main, M>` row, the actor's
// `let mut` bindings become the state record the receiver `c` carries, and the
// generated `ck_recv_<tag>` table routes a delivered word to its handler (tag
// = the slot's declaration index). This app declares the slots and NOTHING
// sends to them: `ckc run` compiles both handlers into the freestanding binary
// beside the (empty) spawn behavior, and exits 0. "A declared receive slot
// compiles" is a property of the run path, which is the whole stone.
//
// Exact-value discrimination is kept in the handler bodies: they transform
// their messages DIFFERENTLY, so a wrong tag → handler pairing could not
// reproduce the 42 the pair sums to (`Num(19)` → 19 + 2 = 21; `Snd` → 21).
// Driving that sum end-to-end needs a SENDER, and a sender needs a second
// actor — one actor per module file, because the desugar emits `ck_start` /
// `ck_send_*` / `ck_drain` at module scope and two actors in one file collide
// on them. `counter_inc/` is that two-module app; this one stays the
// single-file compile stone it was parked as.
//
// **`spawn` ends its own life, and has to** (T13, the per-actor drive). An
// actor with a receive set registers a tick and is therefore LIVE — program
// exit is the last registration going away (`plan_actor_state.md` §3a), so an
// actor that never stops keeps the program running for ever, which is correct
// for a server and wrong for a compile stone with nothing to receive. Before
// the drive this app exited by accident: nothing drove the actor, so nothing
// noticed it was still alive. The `stop()` makes the fact explicit rather
// than incidental, and it costs the stone nothing — both handlers are still
// compiled into the binary, and still nothing sends to them.
//
// The message types are variants of ONE union, not a bare `Int` and a bare
// union: a message payload is copied into the ring at enqueue, so its type
// must have a calculable ABI row (E0307 — "this message type has no
// calculable value layout"). A primitive has no row, and neither does an
// all-bare union; a union with a payload variant has a frame, and every
// variant of it — payload-carrying or bare — rides that frame. `Cmd::Num(Int)`
// gives `Cmd` its frame, so `Cmd::Snd` is addressable as a message too.

mod Main

// The message union — defined OUTSIDE the actor so both sides agree on the
// type and its size (CLAUDE.md · the actor model). `Num` carries the word the
// tag-0 handler transforms; `Fst` / `Snd` are bare variants whose runtime
// value is their own tag.
data Cmd {
  Num(Int),
  Fst,
  Snd,
}

actor Main {
  // The handlers' observation channel. A `receive` slot returns `Unit` (the
  // `Receive<T, M>` trait's signature, Actor.ck) — the value a handler
  // computes is written to the actor's state, never returned.
  let mut total: Int = 0;

  fn spawn() -> Unit {
    stop();
  }

  // Tag 0. The binder `m` receives the message value; the handler proves the
  // payload arrived by transforming it (`19 → 21`).
  fn receive<Num>(m: Num) -> Unit {
    let n = match m {
      Cmd::Num(v) -> v + 2
      Cmd::Fst    -> 0
      Cmd::Snd    -> 0
    };
    total with mut (total + n);
  }

  // Tag 1. The message is `Cmd`'s bare `Snd` variant; the match proves the
  // VALUE (not just the routing) — `Snd` selects 21, `Fst` would yield 7.
  // The binder is `cmd`, not `c`: the desugar names the injected receiver
  // `c` (`fn receive(c: Main, cmd: Cmd::Snd)`), so a binder called `c`
  // collides with it (E0305).
  fn receive<Snd>(cmd: Snd) -> Unit {
    let n = match cmd {
      Cmd::Num(v) -> 0
      Cmd::Fst    -> 7
      Cmd::Snd    -> 21
    };
    total with mut (total + n);
  }

  test {}
}

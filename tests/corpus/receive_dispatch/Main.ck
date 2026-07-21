// receive_dispatch — the MA3c-1 stone: declared `receive<T>` slots COMPILE.
//
// Two receive slots for two DISTINCT message types (the one-slot-per-type
// law, decisions-scheduler-model.md · "The scheduler is an actor"): each
// body is hoisted into a handler fn under the two-word ABI
// `(state_region, msg_word)` and the actor gets a tag → handler dispatch
// table (tag = the slot's declaration index). No kernel exists to dispatch
// yet (MA3c-2), so the gate — `ck_driver/tests/receive_dispatch_run.rs`,
// the LC7 synthetic-driver precedent — compiles this app through the REAL
// front-end + hoisting path and drives each table entry's handler through
// `FuncAddr` + `CallIndirect` with a distinct message word:
//
//   tag 0, `receive<Int>`:  word 19 → 19 + 2       = 21  (the binder GOT the word)
//   tag 1, `receive<Cmd>`:  word  1 → Cmd::Snd arm = 21  (the tag word selects the arm)
//                                                   ── 42 = the exit code
//
// Exact-value discrimination: the handlers transform their words
// DIFFERENTLY, so a wrong tag → handler pairing cannot reproduce 42 (the
// Int handler maps 1 → 3; the Cmd handler has no arm for 19). The declared
// `-> Int` returns are the gate's observation channel — the MA3c-2 kernel
// dispatch runs handlers for effect and discards the word.
//
// `ckc run` on this app also compiles BOTH handlers into the freestanding
// binary beside the (empty) spawn behavior — "a declared receive slot
// compiles" is a property of the run path, not only of the probe.

mod Main

// The bare-variant message — its runtime value is ONE tag word (P2.3:
// `Fst` = 0, `Snd` = 1), the MA3a single-word Mailbox slot bootstrap.
data Cmd {
  Fst,
  Snd,
}

actor Main {
  fn spawn() -> Unit {}

  // Tag 0. The binder `m` receives the message word itself; the handler
  // proves it arrived by transforming it (`19 → 21`).
  fn receive<Int>(m) -> Int {
    m + 2
  }

  // Tag 1. The message word is `Cmd`'s variant tag; the match proves the
  // WORD (not just the routing) — tag 1 selects `Snd`'s 21, tag 0 would
  // yield `Fst`'s 7.
  fn receive<Cmd>(c) -> Int {
    match c {
      Cmd::Fst -> 7
      Cmd::Snd -> 21
    }
  }

  test {}
}

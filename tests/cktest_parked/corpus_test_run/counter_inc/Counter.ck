// Counter — the receiving actor of the PAYLOAD gate: its message is a SUM
// TYPE (`data CounterMessage { Inc(Int), Report }` — declared OUTSIDE the
// actor so both sides agree on the type and its size), one `receive` per
// VARIANT: the message type IS the dispatch, no routing `match` — the only
// `match` is the ordinary payload read inside the handler.
//
// The state surface is `plan_actor_state.md` §2: the actor's persistent state
// is its actor-scope `let mut` bindings. Under the §2a desugar this block IS
// `record Counter` plus impls of `ActorSpawn` / `Receive<Counter, M>` and a
// per-actor `CounterOps` trait — all dispatched by ordinary coherence.
//
// RUNTIME GATE (GREEN, the payload slice 2026-07-24): each `Inc(n)` crosses
// the mailbox ring AS ITS VALUE (the union frame — copy-in at enqueue,
// delivery at dispatch) and its payload is ADDED to the state — never `+ 1`;
// `counter_inc_run.rs` asserts the summed `counted to: 15`.

mod Counter

// The two message types the supervisor sends — defined OUTSIDE the actor
// block so both sides agree on the type and its size (CLAUDE.md · the actor
// model); the SENDER (mod Main) names them `Counter::Inc` / `Counter::Report`.
// They live in the actor's own page (no `.ckh`): an actor module publishes
// its whole surface, because the §2a desugar generates the module-level
// routing fns (`ck_send_*` / `ck_drain`) the send sites and the root pump
// call cross-module (routing slice, plan_actor_state.md §4/§8).
data CounterMessage {
  Inc(Int),
  Report
}

actor Counter {

  let mut index: u8 = 0::u8;

  // `spawn` is the user init — nothing to initialize beyond the field
  // defaults, which run at `Actor::start` (plan §5).
  fn spawn() -> Unit {}

  // One receive per message type. Sending an `Inc` routes HERE; a `Report`
  // routes below — by-type dispatch through the `Receive<Counter, M>` rows.
  // The PAYLOAD is the message's value (the payload slice): `Inc(Int)` is a
  // variant record riding the union frame, and its slot is read by the
  // ordinary payload `match` — the value is ADDED to the state, never `+ 1`.

  // `concurrency 5` (D2): `Main`'s spawn body sends FIVE `Inc`s before any
  // drain runs, so five must be resident at once. Each `receive` owns its own
  // mailbox now, and the depth is the author's to declare — the default 4
  // would raise `MailboxFull::NoFreeSlot` on the fifth send, correctly.
  fn receive<Inc>(m: Inc) -> Unit concurrency 5 {
    let n = match m {
      CounterMessage::Inc(v) -> v
      CounterMessage::Report -> 0
    };
    index with mut (index + n::u8);
  }

  fn receive<Report>(m: Report) -> Unit {
    // The 3-way concat folds to `String<82>`; `announce` takes the canonical
    // `String<64>` surface, so narrow through the newtype-ctor round-trip
    // (`Types.ck`'s TWO CONVENTIONS — re-present the rep `(position, len)`).
    let line = ("counted to: " ++ Show::show(index::u64)) ++ "\n";
    announce(String((| line.value.position, line.value.len |)));
  }

  // Helper — touches `stop`, so it takes the receiver under §2a
  // (`announce(…)` becomes `CounterOps::announce(c, …)`; `stop()` becomes
  // `Actor::stop(c)` — a helper stopping the actor is exactly as legal as a
  // `receive` body doing it, plan §7).
  fn announce(line: String) effect Log -> Unit {
    Log::info(line);

    stop();
  }
}

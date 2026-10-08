// Counter — the receiving actor, in its own module. It accepts TWO message
// types (the header's `record Inc {}` / `record Report {}` — message types are
// defined OUTSIDE the actor so both sides agree on the type and its size), one
// `receive` per type: the message type IS the dispatch, no `match`.
//
// The state surface is `plan_actor_state.md` §2: the actor's persistent state
// is its actor-scope `let mut` bindings — no `state { }` block, no privileged
// name. Under the §2a desugar this whole block IS `record Counter` (the
// binding as a defaulted field, plus the compiler-appended `id` header) plus
// impls of `ActorSpawn<Counter>` / `Receive<Counter, Inc>` /
// `Receive<Counter, Report>` and a per-actor `CounterOps` trait for the
// helper — all dispatched by the ordinary coherence law.
//
// RUNTIME GATE (declared red): `counter_run.rs`'s `counted to: 5` stays red
// until the routing slice — the receiver still reaches a frame copy (the
// §8-step-5 region-receiver generalization is the next slice) and `send` has
// no registry route yet (plan §4).

mod Counter

// The two message types the supervisor sends — defined OUTSIDE the actor
// block so both sides agree on the type and its size (CLAUDE.md · the actor
// model); the SENDER (mod Main) names them `Counter::Inc` / `Counter::Report`.
// They live in the actor's own page (no `.ckh`): an actor module publishes
// its whole surface, because the §2a desugar generates the module-level
// routing fns (`ck_send_*` / `ck_drain`) the send sites and the root pump
// call cross-module (routing slice, plan_actor_state.md §4/§8).
record Inc {}
record Report {}

actor Counter {

  let mut index: u8 = 0::u8;

  // `spawn` is the user init — nothing to initialize beyond the field
  // defaults, which run at `Actor::start` (plan §5).
  fn spawn() -> Unit {}

  // One receive per message type. Sending an `Inc` routes HERE; a `Report`
  // routes below — by-type dispatch through the `Receive<Counter, M>` rows.

  // `concurrency 5` (D2): `Main`'s spawn body sends FIVE `Inc`s before any
  // drain runs, so five must be resident at once. Each `receive` owns its own
  // mailbox now, and the depth is the author's to declare — the default 4
  // would raise `MailboxFull::NoFreeSlot` on the fifth send, correctly.
  fn receive<Inc>(m: Inc) -> Unit concurrency 5 {
    index with mut (index + 1::u8);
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

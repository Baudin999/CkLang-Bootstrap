// counter_inc — the PAYLOAD worked example (the owner's hand-authored gate,
// killed 2026-07-24): the root actor `Main` starts a `Counter` instance
// through the generated lifecycle, then sends it five payload-carrying
// increments through the owner's module-qualified, namespaced constructor
// spelling — `Counter::CounterMessage::Inc(2)` (three segments cross-module;
// the payload-free variant sends as its value,
// `Counter::CounterMessage::Report`). Each payload is COPIED into the
// instance's mailbox ring block at enqueue and delivered as the message
// value at dispatch (the payload law, `plan_actor_state.md` §4).

mod Main

actor Main {

  // The supervision logic, run by Bootstrap through the one spawn law
  // (`Spawn::spawn::<Main::Main>(sup)` — Supervisor.ck):
  // start Counter through its generated lifecycle, then enqueue five DISTINCT
  // increments (their SUM, 15, is what `Report` must observe — a dropped or
  // zeroed payload cannot print it) and the `Report`.
  // Payload sends (the owner's module-qualified, namespaced spelling —
  // `Counter::CounterMessage::Inc(2)`): five DISTINCT increments whose SUM
  // (1+2+3+4+5 = 15) is what `Report` must observe — a dropped or zeroed
  // payload cannot print 15.
  fn spawn() -> Unit {
    let counter: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
    counter.send(Counter::CounterMessage::Inc(1));
    counter.send(Counter::CounterMessage::Inc(2));
    counter.send(Counter::CounterMessage::Inc(3));
    counter.send(Counter::CounterMessage::Inc(4));
    counter.send(Counter::CounterMessage::Inc(5));
    counter.send(Counter::CounterMessage::Report);
  }
}

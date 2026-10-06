// counter — the actor-state worked example (`plan_actor_state.md` §8 target):
// the root actor `Main` starts a `Counter` instance through the generated
// lifecycle (`Actor::start` — acquire the region off the record fold, run the
// field defaults, run the user `spawn`, hand back `ActorRef { id }`), then
// talks to it by sending typed messages through the handle.
//
// STAGING (declared honestly): `Actor::start::<Counter::Counter>()` resolves
// through the coherence row the §2a desugar registered — but the ROUTE from
// `counter.send(…)` to the per-instance mailbox is the routing slice's (plan
// §4: registry → ring → tick drain). Until it lands, the handle's `send` has
// no lowering — the runtime gate (`counter_run.rs`, `counted to: 5`) stays
// red; this app's job THIS slice is to COMPILE under the new surface.

mod Main

actor Main {

  // The supervision logic, run by Bootstrap through the one spawn law
  // (`Spawn::spawn::<Main::Main>(sup)` — Supervisor.ck):
  // start Counter through its generated lifecycle, then send it five `Inc`s
  // and a `Report` — enqueue-and-return once routing lands (plan §4).
  fn spawn() -> Unit {
    let counter: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
    counter.send(Counter::Inc {});
    counter.send(Counter::Inc {});
    counter.send(Counter::Inc {});
    counter.send(Counter::Inc {});
    counter.send(Counter::Inc {});
    counter.send(Counter::Report {});
  }
}

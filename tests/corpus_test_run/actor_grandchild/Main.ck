// actor_grandchild — the T13 gate for the PER-ACTOR DRIVE (owner decision D4):
// every actor registers ONE `Floor::tick` in its own generated `ck_start` and
// services its OWN mailboxes when it fires. Nobody else's business.
//
// Two facts are wired into one stdout ordering, so a broken one cannot pass.
//
//   1. A GRANDCHILD DISPATCHES. `Grand` is started inside `Child`'s `receive`,
//      not in the root's `spawn`. The deleted root pump was built from a
//      page-local scan of the root's own `spawn` TEXT, so it could only ever
//      drain what that one function named: `Grand` was registered, addressable
//      and NEVER dispatched — the app printed the child's line, never the
//      grandchild's, and then tripped the pump's `while<1024>` bound. Under the
//      drive a grandchild is identical to a child, because the only thing that
//      makes an actor run is the row it registered for itself.
//
//   2. THE TICK CANNOT FIRE BEFORE `spawn` COMPLETES. `Child`'s `spawn` sends
//      ITSELF a `Wake` and only then prints. `child spawned` therefore has to
//      land before `child woke`: the registration is the last thing `ck_start`
//      does, after `ActorSpawn::spawn` has returned, so a message enqueued
//      DURING initialization cannot be dispatched into half-built state. (The
//      instance is addressable before it is initialised — `67760b30` moved the
//      mint ahead of the user body to fix a use-after-free — which is exactly
//      why the tick must not compose with that window.)
//
// Program exit is the last active row going away (`plan_actor_state.md` §3a):
// `Child` stops itself, `Grand` stops itself, nothing is left to fire, and the
// one recurrence in the entry shell ends. An actor that never stopped would
// keep the program alive indefinitely — correct, and why every actor here
// self-stops.

mod Main

actor Main {

  // The receive-less driver seat: start the child and hand it one message.
  // Nothing is appended to this body — no pump, no drain, no read of the
  // receiver after the last statement written here.
  fn spawn() -> Unit {
    let child: ActorRef<Child::Child> = Actor::start::<Child::Child>();
    child.send(Child::Go {});
  }
}

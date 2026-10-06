// actor_despawn — the T13 gate for the `despawn` lifecycle slot getting a real
// implementation (`plan_actor.md` §1b).
//
// `despawn` used to be REFUSED (E0314): nothing generated called it, so a body
// put there was declared, type-checked and never reached — a program whose
// cleanup lived in `despawn` did no cleanup, exited 0, and said nothing about
// it. Refusing it was the honest interim answer to "there is no home to run
// from".
//
// The per-actor drive supplied the home. §1b's worked example is
//
//     state { tickHandle: Handle }
//     fn spawn()   { tickHandle = Clock::tick(doSomething, 20ms) }
//     fn despawn() { /* cleanup the tickHandle */ }
//
// so the handle lives in `state` and dies in `despawn`, and the generated
// `Actor::stop` is now: run `despawn`, release the tick registration,
// deregister, free the region — in that order, because the first two read
// state the last one unmaps.
//
// **Why not a `defer`.** D4's wording said the registration is torn down in a
// `defer`. It cannot be: `defer` is BLOCK-scoped and runs at the enclosing
// block's normal exit (`ck_lower/src/lower/raise_lower.rs`), so a `defer` in
// the generated `ck_start` would fire the moment `ActorSpawn::spawn(c)`
// returned — tearing the tick down before the actor had ever run. §1b's
// `state` + `despawn` pair is older and more specific, and it is what works.
//
// The ordering is the whole gate: `despawn` must observe the state its actor
// accumulated (`counted to: 3`), which is only true if it runs BEFORE the
// region is unmapped.

mod Main

actor Main {

  fn spawn() -> Unit {
    let worker: ActorRef<Worker::Worker> = Actor::start::<Worker::Worker>();
    worker.send(Worker::Inc {});
    worker.send(Worker::Inc {});
    worker.send(Worker::Inc {});
    worker.send(Worker::Done {});
  }
}

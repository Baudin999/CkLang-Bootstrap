// counter — the Supervisor/Bootstrap worked example: spawn an actor GENERICALLY
// through the supervisor, then talk to it. Where `dummy_supervisor` spelled the
// spawn/install/send dance by hand for one actor, this drives it through the
// generic `Supervisor::spawnActor::<T>()` — the SAME call for any actor.
//
// The entry is `Bootstrap.ck` (this app declares no `fn main`): it spins up this
// root actor `Main`, whose `spawn` slot IS the supervisor. `spawn` spins up the
// `Counter` actor generically and sends it typed messages; `send` routes each
// BY TYPE to Counter's `receive<CounterMsg>` and delivers synchronously.

mod Main

actor Main {

  // The supervisor logic, run by `Bootstrap`'s `Main::Main::spawn()` call:
  //   1. spin up Counter generically — a `Mailbox<Counter>`, sized for Counter,
  //      with NONE of the by-hand `install`/wire the raw supervisor wrote;
  //   2. send it typed messages — `send` routes each `CounterMsg` to Counter's
  //      `receive<CounterMsg>`, delivered synchronously (send IS the dispatch).
  fn spawn() -> Unit {
    let counter = Supervisor::spawnActor::<Counter::Counter>();
    counter.send(Counter::Inc {});
    counter.send(Counter::Report {});
  }

  test {}
}

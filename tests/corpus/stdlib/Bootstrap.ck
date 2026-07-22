// Bootstrap — the DEFAULT actor-app entry (docs/bootstrap.md). There is ONE
// entry shape: a bare `fn main`. The app's OWN `fn main` always wins — it is
// the program's supervisor and spawns whatever actors it likes (owner,
// 2026-07-22: "spinning an actor up by allocating its memory is what a
// supervisor does, for any actor; `spawn` is just the init we run after").
// This stdlib `fn main` is only the FALLBACK, used when an actor app declares
// no `fn main` of its own: it starts the Supervisor, spawns the first actor,
// and drives its lifecycle. The `dummy_supervisor` corpus app is the worked
// example of an app that provides its own supervisor `fn main` instead.
//
// The single-actor spawn-kernel form: `Supervisor::begin()` emits the two spawn
// events, then this `main` calls the entry actor's `spawn` slot DIRECTLY — an
// ordinary static call (`Main::Main::spawn()` = module `Main` · actor `Main` ·
// slot `spawn`), because a slot is an ordinary fn (the slot-fn law), no spawn
// kernel or behavior-address handle required for the empty/literal case. Then
// `Supervisor::finish()` emits the despawn + the two arena observations.
//
// The entry actor is `Main` by convention (the app's `actor Main`), the same
// convention the driver's entry discovery already used. Multi-actor spawning,
// the arena install, and the crash path are later slices.

mod Bootstrap

fn main() -> Unit {
  Supervisor::begin();
  Main::Main::spawn();
  Supervisor::finish();
}

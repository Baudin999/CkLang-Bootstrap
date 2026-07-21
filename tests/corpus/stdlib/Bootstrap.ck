// Bootstrap — the actor app's entry (docs/bootstrap.md). There is ONE entry
// shape: a bare `fn main`. A plain program's is its own; an actor app's is THIS
// `fn main` (stdlib source), which starts the Supervisor, spawns the first
// actor, and drives its lifecycle. The compiler routes an actor app's entry
// here (it declares no `fn main` of its own — it declares an `actor Main`).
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

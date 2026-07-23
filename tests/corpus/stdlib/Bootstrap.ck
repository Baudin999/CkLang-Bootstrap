// Bootstrap — the DEFAULT actor-app entry (docs/bootstrap.md). There is ONE
// entry shape: a bare `fn main`. The app's OWN `fn main` always wins — it is
// the program's supervisor and spawns whatever actors it likes. This stdlib
// `fn main` is only the FALLBACK, used when an actor app declares no `fn main`
// of its own: it emits the spawn events, starts the entry actor, and emits the
// despawn/arena observations.
//
// The entry actor is `Main` by convention (the app's `actor Main`), the same
// convention the driver's entry discovery uses. Under the §2a desugar
// (`plan_actor_state.md`) `actor Main` IS `record Main` plus a generated
// `impl Actor<Main>`, so the start call is the ordinary qualified trait call
// `Actor::start::<Main::Main>()` — the turbofish is the universal pin: it
// names the implementing type, the coherence row `(Actor, [Main])` selects the
// one generated impl, and the call dispatches statically (no vtable, no new
// dispatch kind). `start` acquires the actor's region off the record fold,
// runs the field defaults + the user `spawn`, and hands back `ActorRef { id }`
// (staged: id 0 until `Supervisor::register` lands — plan §5 step 4).
//
// In the stdlib-only closure there is no `mod Main`, so the pin cannot
// resolve and the call stays honestly un-typed (fail-soft) — it settles at
// app-compile time, when the app's `Main` record + generated impl are in the
// closure. Multi-actor supervision and the crash path are later slices.

mod Bootstrap

fn main() -> Unit {
  Supervisor::begin();
  Actor::start::<Main::Main>();
  Supervisor::finish();
}

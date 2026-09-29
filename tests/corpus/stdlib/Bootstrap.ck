// Bootstrap — the DEFAULT actor-app entry (docs/bootstrap.md). There is ONE
// entry shape: a bare `fn main`. The app's OWN `fn main` always wins — it is
// the program's entry and starts whatever it likes. This stdlib `fn main` is
// only the FALLBACK, used when an actor app declares no `fn main` of its own.
//
// THE TOPOLOGY (owner ruling 2026-07-24): Bootstrap starts the SUPERVISOR —
// an ordinary actor, through the same generated lifecycle as every other —
// and then TELLS IT to spawn the app's entry actor. Started niladically, the
// Supervisor has nothing above it: it is the ROOT of the tree (registered
// into nothing; its ref carries its region address as its id — Supervisor.ck).
// The old inverted shape — the first child birthing its own parent through a
// bespoke registry-acquisition free fn, bracketed by begin/finish protocol
// calls — is deleted (arch rule R9 keeps it dead).
//
// The entry actor is `Main` by convention (the app's `actor Main`), the same
// convention the driver's entry discovery uses. `Spawn::spawn::<Main::Main>
// (sup)` is the ONE spawn law (Supervisor.ck): the turbofish is the universal
// pin — it names the implementing type, the coherence row `(Spawn, [Main])`
// selects the per-actor generated impl, and the call dispatches statically to
// `Main::ck_start(<the Supervisor's address>)` — the same call the child-start
// rewrite makes inside actor bodies, with Bootstrap passing the receiver
// explicitly because it IS the site that holds the fresh ref. `Main` is
// receive-less, so its `spawn` does the app's whole supervision (start
// children, send, pump the registry until it empties — §3a: program exit IS
// the registry emptying) and its instance is transient; when the spawn call
// returns, the tree has drained and `main` falls through to the exit.
//
// The Meta lines are the child's lifecycle events, re-homed from the deleted
// `begin`/`finish` as ordinary CkLang in the spawner's own page (the root's
// own `spawned_root` lives in the Supervisor's `spawn` — its own event, its
// own page). Single-actor ids, stated honestly — the multi-actor meta slice
// parameterizes them.
//
// THE BOOT (owner ruling #34, 2026-08-13). `Program::boot(sup.id)` is the
// program's DECLARED instances, started under the root Supervisor BEFORE the
// entry — "boot is neither a compiler-synthesised prologue (Rust magic) nor
// author `fn main` code (new syntax): it is the DECLARED semantics of
// Program.ck, executed by Bootstrap.ck — CkLang running CkLang." The roster
// has since moved into `config`'s `instances` key (2026-09-29). The line is
// ordinary CkLang written here, and `ck_load::desugar::boot` replaces it with
// one `Mod::ck_start(sup.id)` per declared instance — the same call the
// child-start rewrite makes inside actor bodies, with the Supervisor's
// registry base passed explicitly because this IS the site that holds it.
//
// It is OPT-IN BY DECLARATION, never ambient: a program declaring no instances
// (or writing no `instances` key at all) has this statement DELETED, so its
// binary is byte-identical to one built before the boot existed. The
// stdlib-only closure takes exactly that path, which is why this page still
// compiles alone with no roster anywhere.
//
// In the stdlib-only closure there is no `mod Main`, so the `Main::Main` pin
// cannot resolve and both pinned calls stay honestly un-typed (fail-soft) —
// they settle at app-compile time, when the app's `Main` record + generated
// impls are in the closure. Multi-actor supervision and the crash path are
// later slices.

mod Bootstrap

fn main() -> Unit {
  let sup: ActorRef<Supervisor::Supervisor> = Actor::start::<Supervisor::Supervisor>();
  Program::boot(sup.id);
  Meta::spawned(1, 0);
  Spawn::spawn::<Main::Main>(sup);
  Meta::despawned(1, 0);
  Meta::arena_high_water(1, 0);
  Meta::arena_reclaimed(1);
}

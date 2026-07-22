// dummy_supervisor — the exploration stone: what is the CkLang for SPAWNING
// actors, without treating `spawn` as special? A plain `fn main` acts as a
// hand-written supervisor (`dummySupervisor`) and spawns the actor `Foo`
// (declared in the sibling `Foo.ck`, `mod Foo`) three times. No `actor Main`,
// no stdlib `Supervisor`, no `Scheduler`, no synthesized `Bootstrap` entry.
//
// THE MODEL (owner, 2026-07-22), which the previous actor work got wrong:
// spawning an actor is NOT calling a magic `spawn` operation. It is two
// ordinary steps a supervisor performs, and it is generic over the actor and
// repeatable:
//
//   1. ALLOCATE the actor's memory — its own region. `Arena::install()`
//      acquires a fixed region and writes its header. THIS is "spinning the
//      actor up"; it does not care which actor it is.
//   2. INIT it — run the actor's `spawn` method over that memory. `spawn` is
//      just an ordinary fn (the slot-fn law), reached as the three-segment
//      static call `Foo::Foo::spawn(region, id)`, handed the region the
//      supervisor just reserved.
//
// Because the app declares its OWN `fn main`, that `fn main` is the program
// entry (the supervisor), and it starts whichever actors it likes, as many
// times as it likes. The stdlib `Bootstrap.ck` is only the DEFAULT supervisor,
// used when an actor app provides no `fn main` of its own. (This is the entry
// rule the `compile/mod.rs` selector was changed to honor — the app's `fn main`
// always wins.)
//
// Proof: three spawns print `Foo spawned` three times; each `Foo` verifies its
// own region round-trips its id (a wrong region raises). A clean run exits 0.
// Gated by `ck_driver/tests/dummy_supervisor_run.rs` (three lines, exit 0,
// freestanding — no `ck_rt`/libc symbols).

mod Main

// spawn ONE Foo: the whole spawn operation in two lines of ordinary CkLang —
// allocate the actor's region, then run its `spawn` init over it. Generic and
// repeatable; there is no special form here, just a memory acquire and a static
// call.
//
// The region is acquired raw from the OS (`Alloc::os_acquire`) — a `Region` is
// all an actor's memory ever is (CLAUDE.md · "The actor model": a mailbox is
// just a Region; state is a value in it). Its size is the actor's CALCULATED
// footprint, not a magic number: `sizeof::<FooState>()` folds at compile time to
// `Foo`'s state-record byte size (8, one `Int`) through the one record-layout
// law. `Foo` has no receivers, so the full ring-fence
// (`sizeof(state) + Σ concurrency(R)×block(R)`, plan_actor §1a) is the state
// record alone; when receivers land, the supervisor adds their block terms here.
fn spawnFoo(id: Int) -> Unit {
  let region = Alloc::os_acquire(sizeof::<FooState>());   // 1. allocate exactly Foo's footprint
  Foo::Foo::spawn(region, id);                            // 2. init: run Foo's spawn over it
}

fn spawnBar(id: Int) -> Unit {
  // it should be
  let region = Alloc::os_acquire(sizeof::<Bar>()); // the literal actor
  Bar::Bar::spawn();

  // here we need to send a message to Bar
  Bar::Bar::send<Int>(id);
}

// The dummySupervisor: it spawns `Foo` three times. A real supervisor would
// also track the children, own a mailbox, and tear them down (release each
// region) on exit — this dummy one only starts them, which is exactly the slice
// being explored: the CkLang needed to SPAWN.
fn dummySupervisor() -> Unit {
  spawnFoo(1);
  spawnFoo(2);
  spawnFoo(3);

  spawnBar(42);
}

// The program entry IS the supervisor. `fn main` runs the dummySupervisor and
// exits 0 — an ordinary freestanding `-> Int` entry, the same shape every
// non-actor corpus app uses, now driving actors.
fn main() -> Int {
  dummySupervisor();
  0
}

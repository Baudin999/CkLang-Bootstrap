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

// `Foo`'s state layout, as the supervisor sees it: one `Int` of state, written
// at the base of the region `Foo::spawn` initializes (`Foo.ck`). It is an
// ordinary `record` (the actor's `state` IS a record — CLAUDE.md · "The actor
// model": "the `state` block IS a module-level `let mut state: State` record"),
// so `sizeof::<FooState>()` folds through the ONE record-layout law to `Foo`'s
// footprint. Declared HERE, in the supervisor, because it is the supervisor that
// reserves the region — the size it allocates is a fact it owns.
record FooState {
  id: Int
}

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

// spawn ONE Bar and hand it a message — the TARGET SEND/RECEIVE model (owner),
// no longer the hand-driven wire. Three lines of ordinary CkLang, the supervisor
// driving nothing by hand:
//
//   1. SPIN UP: run Bar's `spawn` init (empty here — Bar inits no state).
//   2. INSTALL a mailbox FOR Bar: `Mailbox::install::<Bar::Bar>()` is turbofished
//      on the ACTOR and returns a `Mailbox<Bar>` — the ring TAGGED with its
//      delivery target. The tag carries the actor in the type; the supervisor
//      never sizes the ring by hand (`install` owns the sizing).
//   3. SEND, routed BY TYPE: `mailbox.send(id)` — the message's type (`Int`)
//      selects Bar's `receive<Int>` at compile time (the actor recovered from the
//      mailbox's `Mailbox<Bar>` tag), and delivery is GUARANTEED: with no
//      scheduler yet, `send` IS the dispatch — it delivers synchronously to Bar's
//      `receive` (the no-scheduler resolution of "who drives receive"). The
//      supervisor no longer `enqueue`s / `dequeue`s / calls `receive` by hand.
//
// Still pure CkLang over `Mailbox.ck` + the floor — no runtime transport. `.send`
// is the actor model's one built-in call site (like `Ty::Actor` send), diverted
// before the trait tables and lowered to the resolved `receive` dispatch.
fn spawnBar(id: Int) -> Unit {
  Bar::Bar::spawn();                          // 1. spin up (empty init)

  let mailbox = Mailbox::install::<Bar::Bar>();  // 2. Bar's inbox, tagged Mailbox<Bar>
  mailbox.send(id);                           // 3. send routes id → Bar's receive<Int>,
                                              //    delivered synchronously (fill + dispatch)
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

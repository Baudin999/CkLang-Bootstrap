// Foo — the actor being spawned, in its OWN file (a separate module `mod Foo`).
// One file = one module, and a file must declare the module its name spells
// (E0603/E0602 otherwise), so an actor named `Foo` lives in `Foo.ck` as
// `mod Foo`. It is reached from `Main.ck` as `Foo::Foo::spawn(…)` — the
// three-segment `module::actor::slot` static call. No `.ckh` header is needed:
// an actor's lifecycle slots are its PUBLIC runtime surface and resolve before
// the module-privacy gate (`ck_resolve::paths::narrow_in_module`).
//
// THE POINT (owner, 2026-07-22): `spawn` is NOT a special operation. Spawning
// an actor is two ordinary steps a supervisor performs — (1) ALLOCATE the
// actor's memory (its region), (2) INIT it by running its `spawn` method over
// that memory. `spawn` is just the init hook; it is an ordinary fn (the
// slot-fn law) that here takes the actor's own freshly-allocated region and an
// id, and initializes state in it. Nothing about the name `spawn` is magic.

mod Foo

trait Error { hint: String }

// The init-time integrity error: raised if the region the supervisor handed us
// does not round-trip the value we store — proof the actor is writing into its
// OWN memory, not someone else's.
data FooBroken composes Error {
  BadRegion,
}

actor Foo {
  // The `spawn` slot IS the init method. The supervisor has already allocated
  // this actor's region and passes it in as `mem`; `spawn` runs over it. It
  // takes arguments like any fn (the slot-fn law): the actor's own memory and
  // the supervisor-assigned id.
  fn spawn(mem: Region, id: Int) -> Unit {
    // Initialize state IN MY OWN REGION. The `state` record is reached by the
    // region being PASSED IN and written at a known offset — never an ambient
    // "current-actor cell" (CLAUDE.md · "The actor model": that adopt-evict
    // reachability is a REJECTED foreign problem). One `Int` of state at the
    // base of my region: store the id, read it back.
    Floor::store::<Int>(Floor::handle_at(mem, 0::usize), id);
    let readback = Floor::load::<Int>(Floor::handle_at(mem, 0::usize));
    let checked = verify(readback, id);

    // Observable proof this init ran: one line per spawn on stdout.
    announce();
  }

  test {}
}

// The region-integrity check, in statement/let position (LC10: a may-raise call
// must be bound, never an operand). A clean round-trip returns 0; a wrong
// read-back means the region was not this actor's own — a real raise.
fn verify(readback: Int, id: Int) -> Int {
  match readback == id {
    true  -> 0
    false -> Panic::raise(FooBroken::BadRegion, "Foo's spawn init did not round-trip its id through its own region — the supervisor handed the wrong memory")
  }
}

// Print `Foo spawned\n` over the raw write syscall leaf (`Bytes::of_str` +
// `Floor::write_bytes`) — the bare floor, so this stays about the spawn, not
// about the `Log` effect.
fn announce() -> Unit {
  let line: String = "Foo spawned\n";
  let len = Bytes::str_len(line);
  Floor::write_bytes(1::i64, Bytes::of_str(line), len::i64);
}

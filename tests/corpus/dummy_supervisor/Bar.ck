
mod Bar

// the error trait should come from Prelude.ck
// trait Error { hint: String }

// The init-time integrity error: raised if the region the supervisor handed us
// does not round-trip the value we store — proof the actor is writing into its
// OWN memory, not someone else's.
data BarBroken composes Error {
  BadRegion,
}

actor Bar {

  // this is the state of foo, it is just syntactic sugar over your
  state {
    id: Int = 1
  }

  // spawn does not get any arguments, passing it's Id might seem like a good idea,
  // but it's not. Knowing and depending on an id is not wise. But because we
  // manually spawn this, we will leave it for now.
  fn spawn() -> Unit {
    // should be empty, we do not init anything
  }

  // this is how we pass messages to an actor
  fn receive<Int>(idValue: Int) -> Unit effect Log {
    Log::info("here we go!!");

    // update the state, as you can see, `state` is in scope
    state with mut { id: idValue };

    // we can always read from the state
    verify(state.id, idValue);

    // Observable proof this init ran: one line per spawn on stdout.
    announce();

    // here we stop this actor
    stop();
  }

  fn announce() -> Unit effect Log {
    Log::info("this is the announce");
    let line: String = "Bar spawned: " ++ state.id::String;
    Log::info(line);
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

// Counter — the receiving actor, in its own module (spawned cross-module by the
// supervisor, the `dummy_supervisor`/`Bar` precedent). It accepts TWO message
// types, each with its OWN `receive` slot: the mailbox routes every `send` BY
// TYPE to the matching slot — the message type IS the dispatch, no `match`.

mod Counter

// The two message types, defined OUTSIDE the actor (owner: message types live
// outside so both sides agree on the type + its size). Distinct types, so the
// mailbox maps each to its own handler.
data Messages {
  Inc,
  Report
}

actor Counter {

  state {
    index: u8 = 0::u8
  }

  // `spawn` is the empty init — the supervisor spins Counter up by ALLOCATING
  // its mailbox (`Supervisor::spawnActor::<Counter::Counter>()`).
  fn spawn() -> Unit {}

  // One slot per message type. `send`ing an `Inc` routes HERE; a `Report` routes
  // to the slot below — the compiler-settled message-type → handler dispatch.
  fn receive<Inc>(m: Inc) {
    let newValue:u8 = state.index + 1::u8;
    state with mut { index: newValue }
  }

  fn receive<Report>(m: Report) -> Unit {
    let message: String = ("counted to: " ++ Show::show(state.index::u64)) ++ "\n";
    announce(message);
  }

  // Observable proof each message arrived and routed to its slot — one stdout line
  // per delivered message (the `Bar spawned` announce precedent).
  fn announce(line: String) -> Unit effect Log {
    Log::info(line);

    stop();
  }

  test {}
}

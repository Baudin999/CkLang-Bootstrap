// Child — the middle of the three. It self-sends during `spawn` (the ordering
// proof) and starts the GRANDCHILD from inside a `receive` (the dispatch
// proof), which is the position the deleted page-local scan could not see.

mod Child

record Wake {}
record Go {}

actor Child {

  // The self-send happens FIRST and the line prints SECOND, so `child spawned`
  // preceding `child woke` is a fact about the drive, not about this body.
  fn spawn() effect Log -> Unit {
    self.send(Child::Wake {});
    Log::info("child spawned\n");
  }

  fn receive<Wake>(m: Wake) effect Log -> Unit {
    Log::info("child woke\n");
  }

  // Started HERE, one level below where any page-local scan could reach.
  fn receive<Go>(m: Go) effect Log -> Unit {
    let g: ActorRef<Grand::Grand> = Actor::start::<Grand::Grand>();
    g.send(Grand::Go2 {});
    Log::info("child dispatched\n");
    stop();
  }
}

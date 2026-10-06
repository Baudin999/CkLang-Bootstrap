mod Main

record Ping {}

actor Counter {
   fn spawn() -> Unit {}
   fn receive<Ping>(m: Ping) -> Unit { stop(); }
}

actor Main {
   fn spawn() -> Unit {
      let peer: ActorRef<Counter> = Actor::start::<Counter>();
      peer.send(Ping {});
   }
}

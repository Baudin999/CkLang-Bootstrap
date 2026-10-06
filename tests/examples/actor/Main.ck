mod Main

actor Main {
   fn spawn() -> Unit {
      let peer: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
      peer.send(Counter::Ping { n: 1 });
   }
}

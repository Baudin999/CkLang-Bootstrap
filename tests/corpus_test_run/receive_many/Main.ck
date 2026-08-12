// receive_many — the root actor that starts `Sink` through the generated
// lifecycle and sends it one message of each of its FIVE types.
//
// One send per receive slot, four of them accumulating a distinct bit and the
// fifth reporting: the printed total is a bit set, so it can only read 15 if
// every accumulating handler ran exactly once and each message type routed to
// its own slot.

mod Main

actor Main {

  fn spawn() -> Unit {
    let sink: ActorRef<Sink::Sink> = Actor::start::<Sink::Sink>();
    sink.send(Sink::Bit1 {});
    sink.send(Sink::Bit2 {});
    sink.send(Sink::Bit4 {});
    sink.send(Sink::Bit8 {});
    sink.send(Sink::Report {});
  }
}

// Main — the entry actor, and deliberately the smallest one in the corpus.
//
// It starts the `Ticker` and hands it ONE message. That is the entire program
// text that drives anything: no `fn main`, no loop, no clock, no handle, no
// interval. Everything after this send is the runtime's per-actor drive
// (`ck_load/src/desugar/drive.rs`) picking up messages the Ticker put in its
// own mailbox.

mod Main

actor Main {
  fn spawn() -> Unit {
    let t: ActorRef<Ticker::Ticker> = Actor::start::<Ticker::Ticker>();
    t.send(Ticker::Tick {});
  }
}

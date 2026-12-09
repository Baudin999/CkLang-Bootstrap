mod Main

// `Tick` is a record, not an actor: there is no impl `Actor<Tick>`, so the Supervisor cannot stop it.
// refuses: E0702: 14, 26
record Tick { n: Int }

actor Counter {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Counter>(Tick { n: 1 });
    }

    // ANCHOR: stop
    fn receive<Tick, 1>(tick: Tick) effect Supervisor -> Unit {
        Supervisor::stop<Tick>();
    }
    // ANCHOR_END: stop
}

fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

mod Main

record Tick { n: Int }

// The config lists no actor, so the Supervisor would never start the Counter.
// refuses: E0911: 7, 1
actor Counter {
    fn receive<Tick, 1>(tick: Tick) -> Unit {
        Actor<Counter>::stop();
    }
}

fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

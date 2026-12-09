mod Main

// An actor holds no function but its start and its receives.
// refuses: E0915: 13, 5
record Tick { n: Int }

actor Counter {
    let mut last: Int = 0;

    fn receive<Tick, 1>(tick: Tick) -> Unit = Actor<Counter>::stop()

    // ANCHOR: count
    fn count() -> Int = last
    // ANCHOR_END: count
}

fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

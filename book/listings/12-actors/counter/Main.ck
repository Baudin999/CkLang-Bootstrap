mod Main

// ANCHOR: message
// The message a Counter receives: the number of the tick.
record Tick { n: Int }
// ANCHOR_END: message

// ANCHOR: actor
// The Counter sends itself three ticks when it starts. Its receive of ticks has three slots, so all three fit. The
// third tick stops it.
actor Counter {
    let mut last: Int = 0;

    fn start() effect Supervisor, Console -> Unit {
        Console::line("start");
        Supervisor::SendMessage<Counter>(Tick { n: 1 });
        Supervisor::SendMessage<Counter>(Tick { n: 2 });
        Supervisor::SendMessage<Counter>(Tick { n: 3 });
    }

    fn receive<Tick, 3>(tick: Tick) effect Supervisor, Console -> Unit {
        mut last with tick.n;
        match tick.n {
        | 1 => Console::line("tick 1")
        | 2 => Console::line("tick 2")
        | _ => Console::line("tick 3")
        }
        if last == 3 {
            Supervisor::stop<Counter>();
        } else {
        }
    }
}
// ANCHOR_END: actor

// ANCHOR: main
// main hands the program to the Supervisor. It starts the Counter, which writes `start` and sends its ticks, then
// serves the ticks in the order they were sent. The third stops the Counter, no actor is left running, and
// `Supervisor::start` returns.
// prints: start
// prints: tick 1
// prints: tick 2
// prints: tick 3
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
// ANCHOR_END: main

// ANCHOR: test
// A test's run calls the mock of Console, so the lines the actor writes are kept.
test fn the_counter_counts_to_three() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == ["start", "tick 1", "tick 2", "tick 3"])
}
// ANCHOR_END: test

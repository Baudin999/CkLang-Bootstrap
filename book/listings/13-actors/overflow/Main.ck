mod Main

record Go { n: Int }
record Tick { n: Int }

// ANCHOR: feeder
// The Feeder sends the Counter one tick in its first turn and four in its second. The Counter's mailbox of three slots
// cannot hold the fourth.
actor Feeder {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Feeder>(Go { n: 1 });
    }

    fn receive<Go, 2>(go: Go) effect Supervisor -> Unit {
        if go.n == 1 {
            Supervisor::send<Counter>(Tick { n: 100 });
            Supervisor::send<Feeder>(Go { n: 2 });
        } else {
            Supervisor::send<Counter>(Tick { n: 1 });
            Supervisor::send<Counter>(Tick { n: 2 });
            Supervisor::send<Counter>(Tick { n: 3 });
            Supervisor::send<Counter>(Tick { n: 4 });
            Supervisor::stop<Feeder>();
        }
    }
}
// ANCHOR_END: feeder

// ANCHOR: counter
// The Counter keeps the last tick it saw. Tick 1 says whether that field still holds the 100 of the tick before it.
actor Counter {
    let mut last: Int = 0;

    fn receive<Tick, 3>(tick: Tick) effect Supervisor, Console -> Unit {
        Console::line(tick.n.show());
        if tick.n == 1 {
            if last == 100 {
                Console::line("last is still 100");
            } else {
                Console::line("last is back to 0");
            }
        } else {
        }
        mut last with tick.n;
        if tick.n == 3 {
            Supervisor::stop<Counter>();
        } else {
        }
    }
}
// ANCHOR_END: counter

// The fourth tick finds the Counter's ring full and crashes the Counter, not the Feeder. The config restarts the
// Counter: its next turn begins with its fields back at their declared values, and the three ticks in its mailbox run
// on them. The fourth tick was never delivered, and the third stops the Counter.
// prints: 100
// prints: 1
// prints: last is back to 0
// prints: 2
// prints: 3
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// ANCHOR: test
// A test's run calls the Supervisor's mock, which delivers every message as the Supervisor does and counts it: the Go,
// tick 100, the second Go and ticks 1 to 3 were delivered, and tick 4, which found the mailbox full, was not.
test fn the_fourth_tick_is_not_delivered() -> Unit {
    let returned: Int = main();
    Assert::that(RoundRobin::mock.delivered == 6);
    Assert::that(RoundRobin::mock.undelivered == 1);
}
// ANCHOR_END: test

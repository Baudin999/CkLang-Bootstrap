mod Main

record Go { n: Int }
record Tick { n: Int }

// ANCHOR: feeder
// The Feeder sends the Counter one tick in its first turn and four in its second. The Counter's mailbox of three slots
// cannot hold the fourth.
actor Feeder {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Feeder>(Go { n: 1 });
    }

    fn receive<Go, 2>(go: Go) effect Supervisor -> Unit {
        if go.n == 1 {
            Supervisor::SendMessage<Counter>(Tick { n: 100 });
            Supervisor::SendMessage<Feeder>(Go { n: 2 });
        } else {
            Supervisor::SendMessage<Counter>(Tick { n: 1 });
            Supervisor::SendMessage<Counter>(Tick { n: 2 });
            Supervisor::SendMessage<Counter>(Tick { n: 3 });
            Supervisor::SendMessage<Counter>(Tick { n: 4 });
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
        match tick.n {
        | 100 => Console::line("tick 100")
        | 1 => {
            if last == 100 {
                Console::line("tick 1, last is still 100");
            } else {
                Console::line("tick 1, last is back to 0");
            }
        }
        | 2 => Console::line("tick 2")
        | _ => Console::line("tick 3")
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
// prints: tick 100
// prints: tick 1, last is back to 0
// prints: tick 2
// prints: tick 3
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

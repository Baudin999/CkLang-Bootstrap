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

// The fourth tick crashes the Counter, and the config does not restart it: its next turn stops it, and the ticks in
// its mailbox are dropped. The Feeder has stopped itself, so no actor runs and `Supervisor::start` returns.
// prints: tick 100
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

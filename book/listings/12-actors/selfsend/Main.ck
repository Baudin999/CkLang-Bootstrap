mod Main

record Tick { n: Int }

// ANCHOR: looper
// The Looper sends itself tick 2 while tick 1 runs. Tick 1's call holds the one slot until it ends, so the mailbox is
// full: the send crashes the Looper, and tick 2 is never delivered.
actor Looper {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Looper>(Tick { n: 1 });
    }

    fn receive<Tick, 1>(tick: Tick) effect Supervisor, Console -> Unit {
        if tick.n == 1 {
            Console::line("tick 1");
            Supervisor::SendMessage<Looper>(Tick { n: 2 });
        } else {
            Console::line("tick 2");
            Supervisor::stop<Looper>();
        }
    }
}
// ANCHOR_END: looper

// The config does not restart the Looper, so its next turn stops it, and `Supervisor::start` returns.
// prints: tick 1
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

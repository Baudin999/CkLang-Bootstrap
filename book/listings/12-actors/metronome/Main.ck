mod Main

// ANCHOR: ticks
// A tick, the n-th since the Metronome started.
record Tick { n: Int }

// The time between two ticks, 30 ms in nanoseconds.
const period: Int = 30_000_000;

// The ticks the Counter counts before it stops.
const ticks: Int = 5;
// ANCHOR_END: ticks

// ANCHOR: metronome
// The Metronome sends itself the first Tick from start. Each Tick it sleeps until its next deadline, one period after
// the last, sends the Tick to the Counter and the next Tick to itself. Its mailbox holds 2 slots, since the call that
// sends the next Tick still holds the slot of its own.
actor Metronome {
    let mut deadline: Int = 0;

    fn start() effect Supervisor, Clock -> Unit {
        mut deadline with Clock::now();
        Supervisor::SendMessage<Metronome>(Tick { n: 1 });
    }

    fn receive<Tick, 2>(tick: Tick) effect Supervisor, Clock -> Unit {
        mut deadline with deadline + period;
        Clock::sleepUntil(deadline);
        Supervisor::SendMessage<Counter>(tick);
        Supervisor::SendMessage<Metronome>(Tick { n: tick.n + 1 });
    }
}
// ANCHOR_END: metronome

// ANCHOR: counter
// The Counter counts its ticks and, on the last, stops the Metronome and itself.
actor Counter {
    let mut counted: Int = 0;

    fn receive<Tick, 1>(tick: Tick) effect Supervisor -> Unit {
        mut counted with counted + 1;
        if tick.n == ticks {
            Supervisor::stop<Metronome>();
            Supervisor::stop<Counter>();
        } else {
        }
    }
}
// ANCHOR_END: counter

// ANCHOR: main
// main starts the Supervisor, which serves the Metronome and the Counter until both stop.
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// A test's run calls the mock of MonotonicClock, which never sleeps: its time starts at 0 and each `sleepUntil` moves
// it on to the deadline. The Metronome slept 5 times, to 5 periods, 150_000_000 ns.
test fn the_metronome_ticks_five_times_on_the_mock_clock() -> Unit {
    let returned: Int = main();
    Assert::that(MonotonicClock::mock.sleeps == 5);
    Assert::that(MonotonicClock::mock.time == 150_000_000);
}
// ANCHOR_END: main

mod Main

// ANCHOR: nap
// Sleeps until `pause` nanoseconds past now, and answers the time it woke at. A time past the Int is clamped to its
// greatest value.
fn nap(pause: Int) effect Clock -> Int {
    let start: Int = Clock::now();
    Clock::sleepUntil(Int::clamp(start + pause));
    Clock::now()
}
// ANCHOR_END: nap

// The machine's clock counts on from boot, so a millisecond's nap wakes past 0.
// returns: 0
fn main() -> Int {
    let woke: Int = nap(1_000_000);
    if woke > 0 {
        0
    } else {
        1
    }
}

// ANCHOR: test
// The mock never sleeps: its time starts at 0, and a sleep moves it on to the deadline and counts itself.
test fn a_nap_moves_the_mock_on() -> Unit {
    let woke: Int = nap(20);
    Assert::that(woke == 20);
    Assert::that(MonotonicClock::mock.time == 20 && MonotonicClock::mock.sleeps == 1)
}

// A deadline already past leaves the time where it is, since the clock never steps back, and still counts a sleep.
test fn a_deadline_past_keeps_the_time() -> Unit {
    let first: Int = nap(20);
    let second: Int = nap(-5);
    Assert::that(first == 20 && second == 20);
    Assert::that(MonotonicClock::mock.sleeps == 2)
}
// ANCHOR_END: test

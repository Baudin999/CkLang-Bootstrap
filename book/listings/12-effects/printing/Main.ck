mod Main

// ANCHOR: countdown
// Writes the count from three down to one, then the lift-off.
fn countdown() effect Console -> Unit {
    Console::line("3");
    Console::line("2");
    Console::line("1");
    Console::line("Lift-off!")
}

// Writes that the countdowns are done.
fn done() effect Console -> Unit = Console::line("Done.")
// ANCHOR_END: countdown

// prints: 3
// prints: 2
// prints: 1
// prints: Lift-off!
// returns: 0
fn main() -> Int {
    countdown();
    0
}

// ANCHOR: test
// The mock keeps each line the run writes, in order.
test fn the_count_ends_in_lift_off() -> Unit {
    countdown();
    Assert::that(StdioConsole::mock.lines == ["3", "2", "1", "Lift-off!"])
}

// The mock keeps the first 16 lines: the four countdowns write 16, and the seventeenth line is not kept.
test fn the_mock_keeps_sixteen_lines() -> Unit {
    countdown();
    countdown();
    countdown();
    countdown();
    done();
    Assert::that(StdioConsole::mock.lines == [
        "3", "2", "1", "Lift-off!",
        "3", "2", "1", "Lift-off!",
        "3", "2", "1", "Lift-off!",
        "3", "2", "1", "Lift-off!"
    ])
}
// ANCHOR_END: test

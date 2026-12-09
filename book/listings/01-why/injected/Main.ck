mod Main

// ANCHOR: greet
fn greet(name: String) effect Console -> Unit = Console::line(name)
// ANCHOR_END: greet

// main's own body calls no operation of Console, so its row names none. The run main starts writes on stdout.
// prints: Ada
// returns: 0
fn main() -> Int {
    greet("Ada");
    0
}

// ANCHOR: test
// A test's run calls the mock of Console's provider, which keeps each line instead of writing it.
test fn greet_writes_the_name() -> Unit {
    greet("Ada");
    Assert::that(StdioConsole::mock.lines == ["Ada"])
}
// ANCHOR_END: test

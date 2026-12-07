mod Main

// main writes two lines on stdout, the greeting of the world and then the farewell, and answers 0. The run main starts
// never calls a mock: both lines reach stdout, through StdioConsole's own `line`, and none is kept in its mock.
// prints: Hello, world!
// prints: Goodbye.
// returns: 0
fn main() -> Int {
    let greeted: Unit = Greeting::greet("world");
    let parted: Unit = Greeting::farewell();
    0
}

// Each test is a run of its own, so the mock starts it with no line: main's two lines are the only two it keeps, in the
// order main writes them. Greeting.ck's test runs in the same program and keeps one line, so each count holds only when
// every run starts the mock's state afresh, whichever test runs first.
test fn main_greets_then_says_goodbye() -> Unit {
    let returned: Int = main();
    let written: List<String, 16> = ["Hello, world!", "Goodbye."];
    Assert::that(StdioConsole::mock.lines == written)
}

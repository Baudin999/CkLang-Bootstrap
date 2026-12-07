mod Main

// main writes two lines on stdout, the greeting of the world and then the farewell, and answers 0.
// prints: Hello, world!
// prints: Goodbye.
// returns: 0
fn main() -> Int {
    let greeted: Unit = Greeting::greet("world");
    let parted: Unit = Greeting::farewell();
    0
}

// Each test is a run of its own, so the mock starts it with no line: main's two lines are the only two it keeps, in the
// order main writes them.
test fn main_greets_then_says_goodbye() -> Unit {
    let returned: Int = main();
    let written: List<String, 16> = ["Hello, world!", "Goodbye."];
    Assert::that(StdioConsole::mock.lines == written)
}

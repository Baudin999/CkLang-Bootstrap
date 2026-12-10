mod Main

// One line that greets a name.
fn greet(name: String) effect Console -> Unit {
    let mut text: String = "Hello, ";
    mut text {
        match text.append(name) {
        | Unit => {}
        | CollectionFull => text = "Hello!"
        }
    }
    Console::line(text)
}

// The run main starts writes on stdout.
// prints: Hello, Ada
// returns: 0
fn main() -> Int {
    greet("Ada");
    0
}

// A test's run keeps each line in the mock instead of writing it.
test fn greet_writes_one_line() -> Unit {
    greet("Ada");
    greet("Grace");
    Assert::that(StdioConsole::mock.lines == ["Hello, Ada", "Hello, Grace"])
}

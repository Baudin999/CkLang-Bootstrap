mod Greeting

// "Hello, ", the name and "!", one line.
fn greet(name: String) effect Console -> Unit {
    let mut text: String = "Hello, ";
    for b in name {
        mut text with text ++ [b];
    }
    mut text with text ++ [33];
    Console::line(text)
}

fn farewell() effect Console -> Unit = Console::line("Goodbye.")

// A test's run calls the mock of StdioConsole for each line, which keeps it: one greeting is one line, the name in it.
test fn a_greeting_is_one_line_with_the_name() -> Unit {
    let greeted: Unit = greet("Ada");
    let written: List<String, 16> = ["Hello, Ada!"];
    Assert::that(StdioConsole::mock.lines == written)
}

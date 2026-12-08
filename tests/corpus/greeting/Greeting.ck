mod Greeting

// "Hello, ", the name and "!", one line. A String holds 64 bytes, so a name too long to fit with them leaves the line
// "Hello!".
fn greet(name: String) effect Console -> Unit {
    let mut text: String = "Hello, ";
    mut text {
        match text.append(name) {
        | Unit => {
            match text.append([33]) {
            | Unit => {}
            | CollectionFull => text = "Hello!"
            }
        }
        | CollectionFull => text = "Hello!"
        }
    }
    Console::line(text)
}

fn farewell() effect Console -> Unit = Console::line("Goodbye.")

// A test's run calls the mock of StdioConsole for each line, which keeps it: one greeting is one line, the name in it.
test fn a_greeting_is_one_line_with_the_name() -> Unit {
    greet("Ada");
    let written: List<String, 16> = ["Hello, Ada!"];
    Assert::that(StdioConsole::mock.lines == written)
}

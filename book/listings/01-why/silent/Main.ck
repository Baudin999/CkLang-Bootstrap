mod Main

// greet writes a line, but its signature names no effect, so the check refuses the call.
// refuses: E0413: 6, 22
// ANCHOR: greet
fn greet() -> Unit = Console::line("Hello")
// ANCHOR_END: greet

fn main() -> Int {
    greet();
    0
}

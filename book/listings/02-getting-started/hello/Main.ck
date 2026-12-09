mod Main

// main writes one line on stdout and answers 0.
// prints: Hello, world!
// returns: 0
fn main() effect Console -> Int {
    Console::line("Hello, world!");
    0
}

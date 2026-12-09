mod Main

// ANCHOR: main
// `show()` writes an Int's decimal digits, the most significant first, after a `-` when it is negative. 0 is the one
// digit 0.
// prints: 42
// prints: -7
// prints: 0
// returns: 0
fn main() effect Console -> Int {
    let answer: Int = 42;
    let below: Int = 0 - 7;
    let none: Int = 0;
    Console::line(answer.show());
    Console::line(below.show());
    Console::line(none.show());
    0
}
// ANCHOR_END: main

mod Main

// Fletcher-16 of "abcdefgh" is 0x0627: 1575, which main writes and answers.
// prints: 1575
// returns: 1575
fn main() effect Console -> Int {
    let sum: Int = Fletcher::checksum("abcdefgh");
    Console::line(sum.show());
    sum
}

mod Main

// A level as one byte. Not every Int is a u8, so every call must pass one that is.
fn level(reading: Int) -> u8 = reading::<u8>

// 300 is past 255, the largest u8.
// refuses: E0840: 8, 20
fn main() -> Int = level(300)::<Int>

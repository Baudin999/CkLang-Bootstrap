mod Main

// "hello world" is 11 bytes, and a String<5> holds 5.
// refuses: E0715: 6, 28
fn main() -> Int {
    let short: String<5> = "hello world";
    short.pos()
}

mod Main

// A String<32> may hold 32 bytes, and a String<5> holds 5: the conversion would lose bytes. `cut` is the named step
// that drops them.
// refuses: E0715: 8, 28
fn main() -> Int {
    let long: String<32> = "hello";
    let short: String<5> = long::<String<5>>;
    short.pos()
}

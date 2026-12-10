mod Main

// ANCHOR: main
// Console::line takes a String, a String<64>. A literal goes straight in. The joined String<11> goes in through
// `::<String>`, which widens it to 64 slots and loses nothing.
// prints: hello
// prints: hello world
// returns: 0
fn main() effect Console -> Int {
    Console::line("hello");
    let first: String<5> = "hello";
    let second: String<6> = " world";
    Console::line((first ++ second)::<String>);
    0
}
// ANCHOR_END: main

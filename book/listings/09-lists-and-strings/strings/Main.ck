mod Main

// ANCHOR: count
// A string is a list of bytes, so `for` walks its bytes.
fn count(text: String, target: byte) -> Int {
    let mut found: Int = 0;
    for b in text {
        if b == target {
            mut found with found + 1;
        }
    }
    found
}
// ANCHOR_END: count

// ANCHOR: main
// "hello" fills 5 of the 8 slots of a String<8>, and a bare String has 64 slots. "the quick brown fox" holds two o's,
// and `'o'::<byte>` is the byte of the character o.
// 8 + 5 + 64 + 2 is 79.
// returns: 79
fn main() -> Int {
    let word: String<8> = "hello";
    let text: String = "the quick brown fox";
    word.len() + word.pos() + text.len() + count(text, 'o'::<byte>)
}
// ANCHOR_END: main

// ANCHOR: equal
// Two strings are equal when they fill the same slots with the same bytes.
test fn strings_compare_their_filled_slots() -> Unit {
    let abc: String = "abc";
    Assert::that(abc == "abc");
    Assert::that(abc != "abd");
    Assert::that(abc != "abcd")
}
// ANCHOR_END: equal

// ANCHOR: bytes
// A read of a string's slot answers an Option of its byte, as any list's does.
test fn a_string_reads_a_byte_per_slot() -> Unit {
    let word: String<8> = "hello";
    let first: byte = match word[0] {
    | Some(b) => b
    | None => 0
    };
    Assert::that(first == 'h'::<byte>)
}
// ANCHOR_END: bytes

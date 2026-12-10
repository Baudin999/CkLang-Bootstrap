mod Main

// ANCHOR: char
// A Char is one Unicode scalar value: a letter, an escape or an emoji.
fn code(c: Char) -> Int = c::<Int>

test fn a_char_is_its_scalar_value() -> Unit = Assert::that(code('a') == 97 && code('\n') == 10 && code('\t') == 9 && code('\'') == 39 && code('€') == 8364)

// Chars compare by their scalar value.
test fn chars_order_by_value() -> Unit = Assert::that('a' < 'b' && 'Z' < 'a')
// ANCHOR_END: char

// The scalar value of 'A' is 65.
// returns: 65
fn main() -> Int = code('A')

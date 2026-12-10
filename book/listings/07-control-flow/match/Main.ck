mod Main

// ANCHOR: number
// A match over a number tests its literal arms in order, and its last arm binds every other value, here as `n`.
fn ordinal(day: Int) -> Int =
    match day {
    | 1 => 100
    | 2 => 200
    | n: Int => n
    }
// ANCHOR_END: number

// ANCHOR: char
// A match over a Char takes char literals, and ends with `_`, a binding no code reads.
fn kind(c: Char) -> Int =
    match c {
    | 'a' => 1
    | 'e' => 1
    | ' ' => 0
    | _ => 2
    }
// ANCHOR_END: char

// ANCHOR: bool
// A match over a Bool names both its values.
fn weight(heavy: Bool) -> Int =
    match heavy {
    | true => 10
    | false => 1
    }
// ANCHOR_END: bool

// ANCHOR: statement
// A match whose value nothing reads is a statement: each arm runs for what it does.
fn vowels(text: List<Char, size: 8>) -> Int {
    let mut count: Int = 0;
    for c in text {
        match kind(c) {
        | 1 => mut count with count + 1
        | _ => {}
        }
    }
    count
}
// ANCHOR_END: statement

test fn ordinals() -> Unit = Assert::that(ordinal(1) == 100 && ordinal(2) == 200 && ordinal(7) == 7)

test fn weights() -> Unit = Assert::that(weight(true) == 10 && weight(false) == 1)

test fn kinds() -> Unit = Assert::that(kind('a') == 1 && kind(' ') == 0 && kind('x') == 2)

test fn counts_vowels() -> Unit = Assert::that(vowels(['b', 'e', 'a', 'd']) == 2)

// 200 + 2 is 202.
// returns: 202
fn main() -> Int = ordinal(2) + kind('z')

mod Main

// ANCHOR: join
// `++` makes a list of both sizes: a String<3> and a String<4> make a String<7>. Slot i of the answer is slot i of the
// first, and slot 3 + j is slot j of the second. It changes neither.
fn join(first: String<size: 3>, second: String<size: 4>) -> String<7> = first ++ second
// ANCHOR_END: join

// ANCHOR: main
// "abc" fills the three slots of the first and "defg" the four of the second: the answer fills all 7.
// returns: 7
fn main() -> Int = join("abc", "defg").pos()
// ANCHOR_END: main

// ANCHOR: holes
// "ab" leaves slot 2 of its String<3> empty, so the joined string has a hole at 2: it is not "abdefg", and it shows as it.
test fn concat_keeps_every_slot_where_it_was() -> Unit {
    let joined: String<7> = join("ab", "defg");
    Assert::that(joined.pos() == 2);
    Assert::that(joined != "abdefg");
    Assert::that(joined.show() == "abdefg")
}
// ANCHOR_END: holes

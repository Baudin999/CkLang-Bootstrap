mod Main

// ANCHOR: main
// `cut<n>()` keeps the first n slots, each where it was, and drops the rest: "hello" cut to 3 is "hel", a String<3>.
// [1, 2, 3] in 8 slots cut to 2 is [1, 2] in 2. 3 + 2 is 5.
// returns: 5
fn main() -> Int {
    let s: String<3> = "hello".cut<3>();
    let xs: List<Int, 8> = [1, 2, 3];
    let ys: List<Int, 2> = xs.cut<2>();
    s.pos() + ys.pos()
}
// ANCHOR_END: main

// ANCHOR: test
test fn a_cut_keeps_what_it_keeps_in_place() -> Unit {
    let s: String<3> = "hello".cut<3>();
    Assert::that(s == "hel")
}
// ANCHOR_END: test

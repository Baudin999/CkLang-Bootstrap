mod Main

// ANCHOR: shorten
// C is any collection that can be cut. `C<size: n>` is C with its size set to n, so the answer is the argument's own
// type with n slots.
fn shorten<C, n: Size>(c: C) where C is Collection and Cut -> C<size: n> = c.cut<n>()
// ANCHOR_END: shorten

// ANCHOR: main
// xs cut to 2 is [1, 2], and "hello" cut to 3 is "hel": 2 + 3 is 5.
// returns: 5
fn main() -> Int {
    let xs: List<Int, 8> = [1, 2, 3];
    let ys: List<Int, 2> = shorten<n: 2>(xs);
    let s: String<3> = shorten<n: 3>("hello");
    ys.pos() + s.pos()
}
// ANCHOR_END: main

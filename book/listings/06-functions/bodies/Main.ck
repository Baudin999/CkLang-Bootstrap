mod Main

// ANCHOR: expression
// An expression body follows `=`: the function answers that one expression.
fn square(n: Int) -> Int = n * n
// ANCHOR_END: expression

// ANCHOR: block
// A block body runs its statements in order and answers its last expression.
fn sum_of_squares(a: Int, b: Int) -> Int {
    let first: Int = square(a);
    let second: Int = square(b);
    first + second
}
// ANCHOR_END: block

// ANCHOR: unit
// A function that answers Unit has nothing to answer: its block ends with a statement, and a call of it stands as a
// statement of its own.
fn greet(name: String) effect Console -> Unit {
    Console::line(name);
}
// ANCHOR_END: unit

// ANCHOR: main
// 3 * 3 + 4 * 4 is 25.
// prints: Pythagoras
// returns: 25
fn main() -> Int {
    greet("Pythagoras");
    sum_of_squares(3, 4)
}
// ANCHOR_END: main

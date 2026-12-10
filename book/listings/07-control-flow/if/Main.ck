mod Main

// ANCHOR: value
// An `if` with an `else` is a value: each branch answers one of the same type.
fn larger(a: Int, b: Int) -> Int = if a > b { a } else { b }
// ANCHOR_END: value

// ANCHOR: chain
// An `else if` chain tests in order, and the first test that holds picks its branch.
fn grade(score: Int) -> Int {
    if score >= 90 {
        1
    } else if score >= 70 {
        2
    } else {
        3
    }
}
// ANCHOR_END: chain

// ANCHOR: statement
// An `if` whose value nothing reads is a statement, and needs no `else`.
fn capped(n: Int) -> Int {
    let mut out: Int = n;
    if out > 100 {
        mut out with 100;
    }
    out
}
// ANCHOR_END: statement

test fn larger_picks_either_side() -> Unit = Assert::that(larger(3, 9) == 9 && larger(9, 3) == 9)

test fn grades() -> Unit = Assert::that(grade(95) == 1 && grade(75) == 2 && grade(10) == 3)

test fn capped_at_100() -> Unit = Assert::that(capped(250) == 100 && capped(42) == 42)

// 9 + grade 2 + 42 capped at 100 is 53.
// returns: 53
fn main() -> Int = larger(3, 9) + grade(75) + capped(42)

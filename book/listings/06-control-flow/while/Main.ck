mod Main

// ANCHOR: while
// `while<n>` runs its body while its test holds, at most n times: the steps from n to 1 of the Collatz sequence.
fn collatz(start: Int) -> Int {
    let mut n: Int = start;
    let mut steps: Int = 0;
    while<1000> n != 1 {
        if n rem 2 == 0 {
            mut n with n / 2;
        } else {
            mut n with 3 * n + 1;
        }
        mut steps with steps + 1;
    }
    steps
}
// ANCHOR_END: while

// 6, 3, 10, 5, 16, 8, 4, 2, 1 is 8 steps.
test fn six_takes_eight_steps() -> Unit = Assert::that(collatz(6) == 8)

// 27 takes 111 steps to reach 1.
// returns: 111
fn main() -> Int = collatz(27)

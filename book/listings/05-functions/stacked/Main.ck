mod Main

// ANCHOR: stacked
// `!even(n - 1)` waits for the inner call's answer, so each level stacks a frame of its own.
fn rec<32> even(n: Int) -> Bool = if n <= 0 { true } else { !even(n - 1) }
// ANCHOR_END: stacked

test fn twenty_is_even() -> Unit = Assert::that(even(20) && !even(7))

// 0, 2, 4, 6 and 8 are the 5 even numbers below 9.
// returns: 5
fn main() -> Int {
    let mut evens: Int = 0;
    for i in 9 {
        if even(i) {
            mut evens with evens + 1;
        }
    }
    evens
}

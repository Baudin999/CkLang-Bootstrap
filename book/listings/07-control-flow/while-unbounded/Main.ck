mod Main

// A `while` must name the most rounds it may run, so one without a bound is refused.
// refuses: E0123: 7, 5
fn main() -> Int {
    let mut n: Int = 0;
    while n < 3 {
        mut n with n + 1;
    }
    n
}

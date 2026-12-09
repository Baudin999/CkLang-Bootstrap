mod Main

// A `while` names the most passes it takes, as `while<64>`, so the compiler can count its steps.
// refuses: E0123: 7, 5
fn main() -> Int {
    let mut n: Int = 1;
    while n < 100 {
        mut n with n * 2;
    }
    n
}

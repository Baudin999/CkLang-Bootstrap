mod Main

// `twice` calls nothing, so a bound on its recursion claims something the code does not do.
// refuses: E0902: 5, 8
fn rec<4> twice(n: Int) -> Int = n * 2

fn main() -> Int = twice(21)

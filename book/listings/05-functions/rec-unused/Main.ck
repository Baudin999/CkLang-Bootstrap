mod Main

// twice never calls itself, so its `rec<8>` claims a recursion the code does not make.
// refuses: E0902: 5, 8
fn rec<8> twice(n: Int) -> Int = n + n

fn main() -> Int = twice(21)

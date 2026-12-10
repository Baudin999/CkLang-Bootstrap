mod Main

// A comparison answers a Bool, never another number, so `a < b < c` is refused.
// refuses: E0146: 5, 52
fn between(a: Int, b: Int, c: Int) -> Bool = a < b < c

fn main() -> Int = 0

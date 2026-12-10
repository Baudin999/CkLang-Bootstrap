mod Main

// No impl gives Char a `+`, so a sum of Chars is refused.
// refuses: E0728: 5, 30
fn next(c: Char) -> Char = c + 1

fn main() -> Int = 0

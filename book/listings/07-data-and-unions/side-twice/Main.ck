mod Main

// Steps is another name for Int, so the union names Int twice.
type Steps = Int

// refuses: E0804: 7, 30
fn aliased(n: Int) -> Int or Steps = n

fn main() -> Int = 0

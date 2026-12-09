mod Main

// count calls itself, and nothing bounds how deep its calls go, so the check refuses it.
// refuses: E0901: 6, 54
// ANCHOR: count
fn count(n: Int) -> Int = if n <= 0 { 0 } else { 1 + count(n - 1) }
// ANCHOR_END: count

fn main() -> Int = count(10)

mod Main

fn square(n: Int) -> Int = n * n

// square answers an Int, and nothing reads it, so the call is refused as a statement.
// refuses: E0863: 8, 5
fn main() -> Int {
    square(3);
    0
}

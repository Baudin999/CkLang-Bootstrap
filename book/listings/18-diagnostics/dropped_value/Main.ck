mod Main

fn square(n: Int) -> Int = n * n

// A call written as a statement drops what it answers. Only a call that answers Unit may stand alone.
// refuses: E0863: 8, 5
fn main() -> Int {
    square(3);
    0
}

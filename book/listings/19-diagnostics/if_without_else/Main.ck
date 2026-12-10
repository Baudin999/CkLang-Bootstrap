mod Main

// An `if` that ends a block is the block's value, so it has an `else`, even an empty one when the value is Unit.
// refuses: E0719: 12, 5
fn main() -> Int {
    let n: Int = 3;
    check(n);
    0
}

fn check(n: Int) effect Console -> Unit {
    if n > 2 {
        Console::line("big")
    }
}

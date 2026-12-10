mod Main

// A parameter is read only. A function that wants a changed value writes a local of its own.
// refuses: E0787: 6, 9
fn twice(n: Int) -> Int {
    mut n with n * 2;
    n
}

fn main() -> Int = twice(4)

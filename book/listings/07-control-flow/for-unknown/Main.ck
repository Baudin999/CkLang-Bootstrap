mod Main

// `for i in n` over a parameter has no count known at compile time, so it is refused.
// refuses: E0812: 7, 14
fn triangle(n: Int) -> Int {
    let mut total: Int = 0;
    for i in n {
        mut total with total + i + 1;
    }
    total
}

fn main() -> Int = triangle(6)

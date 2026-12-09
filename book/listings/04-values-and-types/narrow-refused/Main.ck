mod Main

// Nothing keeps x inside an i8, so the narrowing is refused at the call that passes it.
// refuses: E0840: 9, 5
fn any(x: Int) -> i8 = x::<i8>

fn main() -> Int {
    let big: Int = 300;
    any(big)::<Int>
}

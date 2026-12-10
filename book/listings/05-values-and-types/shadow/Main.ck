mod Main

// A second `let` of the name `price` would hide the first, so it is refused.
// refuses: E0312: 7, 9
fn main() -> Int {
    let price: Int = 10;
    let price: Int = price + 5;
    price
}

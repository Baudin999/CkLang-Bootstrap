mod Main

// Dollars and euros are two types, and no `+` takes both.
// refuses: E0728: 6, 21
fn main() -> Int {
    let mixed = $12 + EUR5;
    0
}

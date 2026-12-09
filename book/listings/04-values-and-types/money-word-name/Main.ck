mod Main

// While a claim owns `EUR`, a name `EUR2` could never be read, because `EUR2` is a literal. It is refused where it
// is declared.
// refuses: E1015: 7, 9
fn main() -> Int {
    let EUR2 = 2;
    0
}

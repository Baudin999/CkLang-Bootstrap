mod Main

// The shape where the parentheses come BACK, and it is not style.
//
// `two::List<Int, 8>.len()` — a `.` after the coercion target. A target's
// `<…>` is read as type arguments only when the token after its closing `>`
// cannot BEGIN an expression, and `.` continues one, so the `<` is taken for
// less-than and the line dies at E0146. `(two::List<Int, 8>).len()` is the
// spelling that works, and it is what the sibling fixture runs.
fn main() -> Int {
   let two: List<Int, 2> = [1, 2];
   let n: u8 = two::List<Int, 8>.len();
   n
}

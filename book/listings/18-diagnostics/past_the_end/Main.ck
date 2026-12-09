mod Main

const xs: List<Int, 4> = [1, 2, 3, 4];

// Slot 4 of a list of four slots lies past its end, and the compiler knows the index.
// refuses: E0756: 8, 14
fn main() -> Int {
    match xs[4] {
    | Some(x) => x
    | None => 0
    }
}

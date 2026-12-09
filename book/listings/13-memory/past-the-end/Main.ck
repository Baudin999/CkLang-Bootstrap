mod Main

// A list of 2 slots holds the slots 0 and 1, so slot 2 lies past its end.
// refuses: E0756: 8, 18
fn main() -> Int {
    let levels: List<Int, 2> = [40, 2];
    let at: Int = 2;
    match levels[at] { | Some(v) => v | None => 0 }
}

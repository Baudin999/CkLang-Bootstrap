mod Main

// A list of 2 slots holds 40 and has 1 slot free. Appending 2 and 3 needs 2 slots, so the append writes nothing and
// answers CollectionFull: the list still holds 40 alone, in its first slot.
// returns: 42
fn main() -> Int {
    let mut levels: List<Int, 2> = [40];
    let mut full: Bool = false;
    mut {
        match levels.append([2, 3]) {
        | Unit => {}
        | CollectionFull => full = true
        }
    }
    if full && levels.pos() == 1 { 42 } else { 0 }
}

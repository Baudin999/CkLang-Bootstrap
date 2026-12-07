mod Main

// The ten numbers sort to 3, 7, 7, 13, 19, 25, 42, 54, 61, 88, and 54 is in slot 7.
// returns: 7
fn main() -> Int {
    let xs: List<Int, Sorting::slots> = [42, 7, 19, 3, 88, 61, 25, 7, 54, 13];
    let sorted: List<Int, Sorting::slots> = Sorting::insertion_sort(xs);
    match Sorting::binary_search(sorted, 54) {
    | Some(slot) => slot
    | None => -1
    }
}

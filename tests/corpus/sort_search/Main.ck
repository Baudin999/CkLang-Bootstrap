mod Main

// Ten numbers in a list that holds twelve.
const unsorted: List<Int, Sorting::slots> = [42, 7, 19, 3, 88, 61, 25, 7, 54, 13];

const wanted: Int = 54;

// What main answers when the number is not there.
const missing: Int = -1;

// The ten numbers sort to 3, 7, 7, 13, 19, 25, 42, 54, 61, 88, and 54 is in slot 7.
// returns: 7
fn main() -> Int {
    let numbers: Sorting::Numbers = unsorted::<Sorting::Numbers>;
    match numbers.sort().search(wanted) {
    | Some(slot) => slot
    | None => missing
    }
}

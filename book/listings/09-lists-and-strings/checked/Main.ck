mod Main

fn at(xs: List<Int, size: 4>, i: Int) -> Int =
    match xs[i] {
    | Some(v) => v
    | None => 100
    }

// The indexes come out of a list's slots, which the compiler does not follow, so it cannot prove them inside the 4
// slots of xs. Slot 1 holds 2, and slot 3 is empty: 2 + 100 is 102.
// returns: 102
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2];
    let picks: List<Int, 2> = [1, 3];
    let mut total: Int = 0;
    for p in picks {
        mut total with total + at(xs, p);
    }
    total
}

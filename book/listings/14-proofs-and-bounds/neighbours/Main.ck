mod Main

// How often a level rises above the one before it. The test keeps the next slot, i + 1, inside the list.
fn rises(levels: List<Int, size: 4>) -> Int {
    let mut count: Int = 0;
    let mut i: Int = 0;
    while<3> i + 1 < levels.len() {
        let here: Int = match levels[i] { | Some(v) => v | None => 0 };
        let next: Int = match levels[i + 1] { | Some(v) => v | None => 0 };
        if next > here { mut count with count + 1; }
        mut i with i + 1;
    }
    count
}

// 10 to 20 rises, 20 to 12 falls, and 12 to 30 rises: 2.
// returns: 2
fn main() -> Int = rises([10, 20, 12, 30])

mod Sorting

// A list holds twelve numbers, and each pass of a search halves the slots that may hold its target: twelve slots take
// at most four passes.
const slots: Int = 12;
const halvings: Int = 4;

// The slots of a list of numbers, which holds twelve.
type Slots = List<Int, slots>

newtype Numbers = Slots

trait Sortable<T> {
    fn sort(xs: T) -> T
    fn search(sorted: T, target: Int) -> Option<Int>
}

// The sorted list with x placed before the first element above it.
fn insert(sorted: Numbers, x: Int) -> Numbers {
    let mut result: Slots = [];
    let mut placed: Bool = false;
    for y in sorted::<Slots> {
        if !placed && x < y {
            mut result with result ++ [x];
            mut placed with true;
        }
        mut result with result ++ [y];
    }
    if !placed {
        mut result with result ++ [x];
    }
    result::<Numbers>
}

impl Sortable<Numbers> {
    fn sort(xs: Numbers) -> Numbers {
        let mut sorted: Numbers = []::<Numbers>;
        for x in xs::<Slots> {
            mut sorted with insert(sorted, x);
        }
        sorted
    }

    // The slot of the target in the sorted list, halving the slots that may hold it. An empty slot ends the search.
    fn search(sorted: Numbers, target: Int) -> Option<Int> {
        let mut low: Int = 0;
        let mut high: Int = sorted::<Slots>.pos() - 1;
        let mut found: Option<Int> = None;
        let mut searching: Bool = true;
        while<halvings> searching && low <= high {
            let middle: Int = (low + high) / 2;
            match sorted::<Slots>[middle] {
            | None => { mut searching with false; }
            | Some(value) => {
                if value == target {
                    mut found with Some(middle);
                    mut searching with false;
                } else if value < target {
                    mut low with middle + 1;
                } else {
                    mut high with middle - 1;
                }
            }
            }
        }
        found
    }
}

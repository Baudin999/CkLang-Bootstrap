mod Sorting

// Each pass of a search halves the slots that may hold its target: twelve slots take at most four passes.
const halvings: Int = 4;

// The slots of a list of numbers.
type Slots = List<Int, size: slots>

// The sorted list with x placed before the first element above it: the elements at or below x, then x, then the
// elements above it. When the sorted list fills every slot, x finds none, and the list is as it was; sort never asks
// that, since it inserts each of at most slots numbers once.
fn insert(sorted: Numbers, x: Int) -> Numbers {
    let mut result: Slots = [for y in sorted::<Slots> if y <= x => y];
    let placed: List<Int, 1> = [x];
    let above: Slots = [for y in sorted::<Slots> if y > x => y];
    let mut inserted: Numbers = sorted;
    mut {
        match result.append(placed ++ above) {
        | Unit => inserted = result::<Numbers>
        | CollectionFull => {}
        }
    }
    inserted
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

// 5, 2 and 9 sort to 2, 5 and 9: 9 is in slot 2, and 4 is in none.
test fn a_sorted_list_finds_its_numbers_and_no_other() -> Unit {
    let unsorted: List<Int, slots> = [5, 2, 9];
    let sorted: Numbers = unsorted::<Numbers>.sort();
    match sorted.search(9) {
    | Some(slot) => Assert::that(slot == 2)
    | None => Assert::that(false)
    }
    match sorted.search(4) {
    | Some(slot) => Assert::that(false)
    | None => {}
    }
}

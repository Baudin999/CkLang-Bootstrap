mod Sorting

// The sorted list with x placed before the first element above it.
fn insert(sorted: List<Int, 12>, x: Int) -> List<Int, 12> {
    let mut result: List<Int, 12> = [];
    let mut placed: Bool = false;
    for y in sorted {
        if !placed && x < y {
            mut result with result ++ [x];
            mut placed with true;
        }
        mut result with result ++ [y];
    }
    if !placed {
        mut result with result ++ [x];
    }
    result
}

fn insertion_sort(xs: List<Int, 12>) -> List<Int, 12> {
    let mut sorted: List<Int, 12> = [];
    for x in xs {
        mut sorted with insert(sorted, x);
    }
    sorted
}

fn at(xs: List<Int, 12>, slot: Int) -> Int {
    match xs[slot] {
    | Some(x) => x
    | None => 0
    }
}

// The slot of the target in the sorted list, halving the slots that may hold it, or -1.
fn binary_search(sorted: List<Int, 12>, target: Int) -> Int {
    let mut low: Int = 0;
    let mut high: Int = sorted.pos() - 1;
    let mut found: Int = -1;
    while<4> low <= high && found < 0 {
        let middle: Int = (low + high) / 2;
        let value: Int = at(sorted, middle);
        if value == target {
            mut found with middle;
        } else if value < target {
            mut low with middle + 1;
        } else {
            mut high with middle - 1;
        }
    }
    found
}

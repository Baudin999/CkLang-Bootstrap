mod Main

// ANCHOR: doubled
// One element per element of xs, written straight into the list the caller receives.
fn doubled(xs: List<Int, size: 4>) -> List<Int, 4> = [for n in xs => n * 2]
// ANCHOR_END: doubled

// ANCHOR: big
// `if` keeps the elements it holds for. The capacity stays 5; the list fills as many slots as it kept.
fn big(xs: List<Int, size: 5>) -> List<Int, 5> = [for n in xs if n > 2 => n]
// ANCHOR_END: big

// ANCHOR: main
// [1, 2, 3] doubled is [2, 4, 6], and [1, 5, 2, 7, 3] keeps 5, 7 and 3. A body of more than one line takes braces.
// 3 kept, so 3 * 100 + 2 + 4 + 6 + 2 * 1 + 2 * 2 + 2 * 3 is 324.
// returns: 324
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2, 3];
    let ys: List<Int, 5> = [1, 5, 2, 7, 3];
    let kept: List<Int, 5> = big(ys);
    let wide: List<Int, 8> = [for n in xs => {
        let twice: Int = n * 2;
        twice
    }];
    let mut total: Int = kept.pos() * 100;
    for n in doubled(xs) {
        mut total with total + n;
    }
    for n in wide {
        mut total with total + n;
    }
    total
}
// ANCHOR_END: main

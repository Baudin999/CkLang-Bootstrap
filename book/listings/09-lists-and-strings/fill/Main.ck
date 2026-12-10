mod Main

// ANCHOR: push
// `append` writes the filled items of its argument into the free slots of the list, where the list lies. It answers
// Unit, or CollectionFull when the items do not all fit, and then writes nothing. `mut xs` lends the caller's list to
// this function, which writes it in place.
fn push(mut xs: List<Int, size: 4>, x: Int) -> Bool =
    match xs.append([x]) {
    | Unit => true
    | CollectionFull => false
    }
// ANCHOR_END: push

// ANCHOR: main
// Two pushes fit the two free slots, and the third finds the list full: 4 items and 2 pushes that worked, 42.
// returns: 42
fn main() -> Int {
    let mut xs: List<Int, 4> = [1, 2];
    let mut worked: Int = 0;
    if push(xs, 3) { mut worked with worked + 1; }
    if push(xs, 4) { mut worked with worked + 1; }
    if push(xs, 5) { mut worked with worked + 1; }
    xs.pos() * 10 + worked
}
// ANCHOR_END: main

// ANCHOR: full
// The error says how many slots were free and how many the items needed.
test fn an_append_past_the_free_slots_writes_nothing() -> Unit {
    let mut xs: List<Int, 4> = [1, 2, 3];
    let ys: List<Int, 2> = [7, 8];
    let mut free: Int = 0;
    mut {
        match xs.append(ys) {
        | Unit => {}
        | full: CollectionFull => free = full.free
        }
    }
    Assert::that(free == 1);
    Assert::that(xs == [1, 2, 3])
}
// ANCHOR_END: full

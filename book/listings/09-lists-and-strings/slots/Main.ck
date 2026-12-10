mod Main

// ANCHOR: main
// xs has 8 slots and fills the first two, so its first empty slot is 2. ys fills slots 0, 1 and 3: its first empty
// slot is 2 as well. 8 + 2 + 4 + 2 is 16.
// returns: 16
fn main() -> Int {
    let xs: List<Int, 8> = [4, 5];
    let mut ys: List<Int, 4> = [1, 2];
    mut ys[3] with 9;
    xs.len() + xs.pos() + ys.len() + ys.pos()
}
// ANCHOR_END: main

// ANCHOR: clear
// `clear(i)` empties one slot where it lies, and `clear()` every slot.
test fn clear_empties_slots_where_they_lie() -> Unit {
    let mut xs: List<Int, 4> = [1, 2, 3];
    xs.clear(0);
    Assert::that(xs.pos() == 0);
    Assert::that(xs.len() == 4);
    xs.clear();
    Assert::that(xs == []);
}
// ANCHOR_END: clear

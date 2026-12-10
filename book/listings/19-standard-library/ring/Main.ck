mod Main

// ANCHOR: ring
// Writes an item behind the others: 0 when it went in, or the slots of the ring when every one holds an item not read
// yet.
fn put(mut ring: Ring<Int, size: 3>, item: Int) -> Int {
    match ring.write(item) {
    | Unit => 0
    | full: RingFull => full.size
    }
}

// Takes the item written first, or 0 when the ring is empty.
fn take(mut ring: Ring<Int, size: 3>) -> Int {
    match ring.read() {
    | Some(item) => item
    | None => 0
    }
}
// ANCHOR_END: ring

// ANCHOR: main
// 1, 2 and 3 fill the three slots, and 4 finds the ring full: 3. The read takes 1, the item written first, and frees
// slot 0, so 5 goes round into it. The ring holds 3 items, and the reads take 2, 3 and 5 in the order they were
// written, then find it empty: 0.
// prints: 0
// prints: 0
// prints: 0
// prints: 3
// prints: 1
// prints: 0
// prints: 3
// prints: 2
// prints: 3
// prints: 5
// prints: 0
// returns: 0
fn main() effect Console -> Int {
    let mut ring: Ring<Int, size: 3> = Ring { slots: [], write: 0, read: 0 };
    let one: Int = put(ring, 1);
    Console::line(one.show());
    let two: Int = put(ring, 2);
    Console::line(two.show());
    let three: Int = put(ring, 3);
    Console::line(three.show());
    let four: Int = put(ring, 4);
    Console::line(four.show());
    let first: Int = take(ring);
    Console::line(first.show());
    let five: Int = put(ring, 5);
    Console::line(five.show());
    Console::line(ring.count().show());
    let second: Int = take(ring);
    Console::line(second.show());
    let third: Int = take(ring);
    Console::line(third.show());
    let fourth: Int = take(ring);
    Console::line(fourth.show());
    let none: Int = take(ring);
    Console::line(none.show());
    0
}
// ANCHOR_END: main

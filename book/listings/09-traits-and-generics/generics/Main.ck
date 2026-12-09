mod Main

// ANCHOR: pair
// A record over two type parameters. Each instance, such as Pair<u8, Int>, is a type of its own.
record Pair<A, B> { first: A, second: B }

// swap works at every instance: the call pins A and B from its argument.
fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> = Pair { first: p.second, second: p.first }
// ANCHOR_END: pair

// ANCHOR: count
// A value parameter is a number the type carries, here the capacity: each call pins U to the element and n to the
// capacity of its argument.
fn count<U, n: Size>(xs: List<U, n>) -> Int {
    let mut c: Int = 0;
    for x in xs {
        mut c with c + 1;
    }
    c
}
// ANCHOR_END: count

// ANCHOR: written
// No parameter holds T, so the call writes it after the name.
fn given<T>(n: Int) -> Int = n
// ANCHOR_END: written

// ANCHOR: main
// swap(swap(a)) is a again: its first is 3. xs fills 3 slots and "hi" 2 bytes. 3 + 3 + 2 + 4 is 12.
// returns: 12
fn main() -> Int {
    let a: Pair<u8, Int> = Pair { first: 3, second: 40 };
    let b: Pair<Int, u8> = swap(a);
    let back: Pair<u8, Int> = swap(b);
    let xs: List<Int, 5> = [7, 8, 9];
    let s: String<4> = "hi";
    back.first::<Int> + count(xs) + count(s) + given<Bool>(4)
}
// ANCHOR_END: main

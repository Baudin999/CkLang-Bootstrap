mod Main

// ANCHOR: pair
// A record over two type parameters. Each instance, such as Pair<u8, Int>, is a type of its own.
record Pair<A, B> { first: A, second: B }

// swap works at every instance: its parameter's type binds A and B, and the call pins them from its argument.
fn swap(p: Pair<A, B>) -> Pair<B, A> = Pair { first: p.second, second: p.first }
// ANCHOR_END: pair

// ANCHOR: count
// A value parameter is a number the type carries, here the capacity, a list's `size`. The parameter's type binds U
// to the element and n to the capacity, and each call pins both from its argument.
fn count(xs: List<U, size: n>) -> Int {
    let mut c: Int = 0;
    for x in xs {
        mut c with c + 1;
    }
    c
}
// ANCHOR_END: count

// ANCHOR: written
// No parameter binds T, so the function declares it and the call writes it after the name.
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

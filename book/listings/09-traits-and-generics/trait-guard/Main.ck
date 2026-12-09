mod Main

trait Area<T> {
    fn area(shape: T) -> Int
}

record Square { side: Int }
record Strip { length: Int, width: Int }

impl Area<Square> {
    fn area(shape: Square) -> Int = shape.side * shape.side
}

impl Area<Strip> {
    fn area(shape: Strip) -> Int = shape.length * shape.width
}

// ANCHOR: bigger
// `where T is Area` admits every type with an impl of Area, and the body calls it.
fn bigger<T>(shape: T, than: Int) where T is Area -> Bool = shape.area() > than
// ANCHOR_END: bigger

// ANCHOR: main
// A 3 by 3 square covers 9, more than 8, and a 1 by 5 strip covers 5, which is not. 1 + 0 is 1.
// returns: 1
fn main() -> Int {
    let mut n: Int = 0;
    if bigger(Square { side: 3 }, 8) { mut n with n + 1; }
    if bigger(Strip { length: 1, width: 5 }, 8) { mut n with n + 1; }
    n
}
// ANCHOR_END: main

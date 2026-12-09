mod Main

// ANCHOR: trait
// What a shape can tell: its area. A trait declares its methods by their signatures alone.
trait Area<T> {
    fn area(shape: T) -> Int
}
// ANCHOR_END: trait

// ANCHOR: impls
record Square { side: Int }
record Strip { length: Int, width: Int }

// A type has a trait because an impl says so, with the bodies.
impl Area<Square> {
    fn area(shape: Square) -> Int = shape.side * shape.side
}

impl Area<Strip> {
    fn area(shape: Strip) -> Int = shape.length * shape.width
}
// ANCHOR_END: impls

// ANCHOR: main
// The three spellings reach the one impl: on the value, through the trait at its type, and through the trait alone.
// 9 + 9 + 20 is 38.
// returns: 38
fn main() -> Int {
    let sq: Square = Square { side: 3 };
    let st: Strip = Strip { length: 4, width: 5 };
    sq.area() + Area<Square>::area(sq) + Area::area(st)
}
// ANCHOR_END: main

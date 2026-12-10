mod Main

// ANCHOR: shape
data Shape { | Circle { r: Int } | Square { side: Int } | Dot }
// ANCHOR_END: shape

// ANCHOR: narrow
// In the branch of `if s is Circle`, s is a Circle, so `s.r` reads its radius.
fn radius(s: Shape) -> Int = if s is Circle { s.r } else { 0 }
// ANCHOR_END: narrow

// ANCHOR: else
// The else of `if s is Dot` holds what is left, a Circle or a Square, and its match names those two alone.
fn width(s: Shape) -> Int {
    if s is Dot {
        0
    } else {
        match s {
        | Circle { r } => 2 * r
        | Square { side } => side
        }
    }
}
// ANCHOR_END: else

// ANCHOR: bool
// `s is not Dot` negates the test, and an `is` test is a Bool like any other.
fn solid(s: Shape) -> Bool = s is not Dot
// ANCHOR_END: bool

test fn radii() -> Unit = Assert::that(radius(Shape::Circle { r: 3 }) == 3 && radius(Shape::Dot) == 0)

test fn widths() -> Unit = Assert::that(width(Shape::Circle { r: 3 }) == 6 && width(Shape::Square { side: 4 }) == 4)

test fn solids() -> Unit = Assert::that(solid(Shape::Square { side: 1 }) && !solid(Shape::Dot))

// A circle of radius 20 is 40 wide, and a square of side 2 is 2 wide.
// returns: 42
fn main() -> Int = width(Shape::Circle { r: 20 }) + width(Shape::Square { side: 2 })

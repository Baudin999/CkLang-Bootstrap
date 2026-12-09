mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

const origin: Point = Point { x: 0, y: 0 };
const far: Point = Point { x: 3, y: 4 };

// The area of the rectangle whose opposite corners are the two points.
fn area(from: Point, to: Point) -> Int = (to.x - from.x) * (to.y - from.y)

// The rectangle from (0, 0) to (3, 4) is 3 wide and 4 high: its area is 12.
// returns: 12
fn main() -> Int = area(origin, far)

// Swapping the corners flips the sign of both sides, so the area stays the same.
test fn the_corners_may_come_in_either_order() -> Unit = Assert::that(area(far, origin) == 12)

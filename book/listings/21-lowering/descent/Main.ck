mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

// The area of the rectangle whose opposite corners are the two points.
fn area(from: Point, to: Point) -> Int = (to.x - from.x) * (to.y - from.y)

// Whether a point lies inside the rectangle from (0, 0) to (3, 4).
fn inside(p: Point) -> Bool = p.x >= 0 && p.x < 3 && p.y >= 0 && p.y < 4

// The rectangle is 3 wide and 4 high, and the point (2, 3) lies inside it.
// returns: 12
fn main() -> Int {
    let corner: Point = Point { x: 3, y: 4 };
    if inside(Point { x: 2, y: 3 }) { area(Point { x: 0, y: 0 }, corner) } else { 0 }
}

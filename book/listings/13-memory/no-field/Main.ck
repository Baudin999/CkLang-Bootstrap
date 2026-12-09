mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

const corner: Point = Point { x: 3, y: 4 };

// A Point has no field z, so the path corner.z names no offset.
// refuses: E0814: 10, 27
fn main() -> Int = corner.z

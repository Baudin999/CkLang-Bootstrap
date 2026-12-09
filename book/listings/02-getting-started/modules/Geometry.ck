mod Geometry

fn area(width: Int, height: Int) -> Int = width * height

// A rectangle 3 wide and 4 high covers 12 squares.
test fn three_by_four_is_twelve() -> Unit = Assert::that(area(3, 4) == 12)

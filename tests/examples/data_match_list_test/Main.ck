mod Main

data Shape {
   Circle(Int),
   Square(Int),
}

fn area(s: Shape) -> Int =
   match s {
      Shape::Circle(r) -> (r * r) * 3,
      Shape::Square(a) -> a * a,
   }

test fn area_of_a_square_is_its_side_squared() -> Unit effect Assert {
   Assert::equal(area(Shape::Square(6)), 36, "6 x 6 is 36");
}

fn main() -> Int {
   let xs: List<Int, 4> = [1, 2, 3, 4];
   area(Shape::Circle(2)) + xs[1]
}

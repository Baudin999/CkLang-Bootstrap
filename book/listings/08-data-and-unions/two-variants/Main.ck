mod Main

data Shape { | Circle { r: Int } | Square { side: Int } | Dot }

// After `s is not Dot`, s may still be a Circle or a Square, and only a Circle has `r`.
// refuses: E0774: 7, 48
fn radius(s: Shape) -> Int = if s is not Dot { s.r } else { 0 }

fn main() -> Int = radius(Shape::Dot)

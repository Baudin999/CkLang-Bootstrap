mod Main

data Shape { | Circle { r: Int } | Dot }

// A `let mut` may change between the test and the read, so no test narrows it, and the read of `r` is refused.
// refuses: E0775: 10, 22
fn main() -> Int {
    let mut s: Shape = Shape::Circle { r: 2 };
    mut s with Shape::Dot;
    if s is Circle { s.r } else { 0 }
}

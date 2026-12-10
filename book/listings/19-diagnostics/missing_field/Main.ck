mod Main

record Point { x: Int, y: Int }

// A record literal writes every field its record declares; this one leaves out `y`.
// refuses: E0950: 7, 20
fn main() -> Int = Point { x: 1 }.x

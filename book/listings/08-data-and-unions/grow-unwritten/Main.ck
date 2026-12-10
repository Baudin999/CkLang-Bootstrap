mod Main

record NoPath { from: Int, to: Int }

// The larger union holds every side of the smaller one, but the move into it is written, never silent.
// refuses: E0702: 7, 54
fn grow(r: Int or NoPath) -> Int or NoPath or Bool = r

fn main() -> Int = 0

mod Main

data Color { | Red | Green | Blue }

// The match names Red alone, so Green and Blue have no arm.
// refuses: E0719: 8, 5
fn shade(c: Color) -> Int =
    match c {
    | Red => 1
    }

fn main() -> Int = shade(Color::Green)

mod Main

data Color { | Red | Green | Blue }

// `_` would stand for Green and Blue without naming them.
// refuses: E0827: 10, 7
fn shade(c: Color) -> Int =
    match c {
    | Red => 1
    | _ => 0
    }

fn main() -> Int = shade(Color::Green)

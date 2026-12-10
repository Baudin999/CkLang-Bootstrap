mod Main

// A Bool has two values, so a match on one names both, and a catch-all arm is refused.
// refuses: E0793: 8, 7
fn weight(b: Bool) -> Int =
    match b {
    | true => 1
    | _ => 0
    }

fn main() -> Int = weight(true)

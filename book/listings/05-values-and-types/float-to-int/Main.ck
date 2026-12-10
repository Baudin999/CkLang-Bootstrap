mod Main

// An f64 may hold a fraction, a NaN or an infinity, which no Int holds, so `::<Int>` of one is refused.
// refuses: E0801: 5, 27
fn whole(x: f64) -> Int = x::<Int>

fn main() -> Int = 0

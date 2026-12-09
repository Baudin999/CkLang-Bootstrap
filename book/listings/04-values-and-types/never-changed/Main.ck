mod Main

// `speed` is declared mut, but nothing writes it, so the mut is refused.
// refuses: E0784: 6, 9
fn main() -> Int {
    let mut speed: Int = 30;
    speed
}

mod Main

trait Weigh<T> {
    fn weigh(x: T) -> Int
}

impl<T> Weigh<Option<T>> {
    fn weigh(o: Option<T>) -> Int = 1
}

// The impl above answers Weigh at Option<Int> already.
// refuses: E0709: 13, 6
impl Weigh<Option<Int>> {
    fn weigh(o: Option<Int>) -> Int = 2
}

fn main() -> Int = 0

mod Main

trait Area<T> {
    fn area(shape: T) -> Int
}

trait Weigh<T> {
    fn weigh(x: T) -> Int
}

// An impl takes no `where`: specialise with an arm's `where` inside the one impl.
// refuses: E0946: 13, 26
impl<T> Weigh<Option<T>> where T is Area {
    fn weigh(o: Option<T>) -> Int = 1
}

fn main() -> Int = 0

mod Main

trait Area<T> {
    fn area(shape: T) -> Int
}

record Circle { r: Int }

// No impl gives Circle the trait Area.
// refuses: E0846: 13, 7
fn main() -> Int {
    let c: Circle = Circle { r: 2 };
    c.area()
}

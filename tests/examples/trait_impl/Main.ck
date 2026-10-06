mod Main

trait Double<T> {
   fn twice(a: T) -> T
}

impl Double<Int> {
   fn twice(a: Int) -> Int = a * 2
}

fn main() -> Int = Double<Int>::twice(21)

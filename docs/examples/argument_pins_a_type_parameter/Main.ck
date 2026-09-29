mod Main

fn id<T>(x: T) -> T = x

fn some() -> Option<Int> = Option::Some(42)

fn main() -> Int = id(42)

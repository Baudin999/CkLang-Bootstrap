mod Main

fn pick<T>(x: T) -> T = x

fn main() -> Int = 42

test fn generic_call_has_no_bound() effect Assert {
  Assert::equal(pick::<Int>(7), 7, "identity")
}

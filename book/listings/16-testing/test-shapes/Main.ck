mod Main

fn main() -> Int = 0

// A test is the start of a run: nothing passes it a value, and nothing takes its answer.
// refuses: E0861: 8, 9
// refuses: E0861: 10, 9
test fn takes(n: Int) -> Unit = Assert::that(n == 0)

test fn answers() -> Int = 0

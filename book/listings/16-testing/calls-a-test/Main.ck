mod Main

// No call reaches a test, so the program main starts never holds one.
// refuses: E0862: 6, 5
fn main() -> Int {
    holds();
    0
}

test fn holds() -> Unit = Assert::that(1 == 1)

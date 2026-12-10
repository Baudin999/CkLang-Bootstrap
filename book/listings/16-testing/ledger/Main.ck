mod Main

// 50 less 8 is 42.
// returns: 42
fn main() -> Int = Ledger::withdraw(50, 8)

// main answers 42, and the test checks it.
test fn main_answers_42() -> Unit {
    let returned: Int = main();
    Assert::that(returned == 42)
}

mod Main

fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

// ANCHOR: main
// 90 is past 80, so the assert fails and crashes the run, which exits with 101.
// main never answers.
// returns: 101
fn main() -> Int = withdraw(80, 90)
// ANCHOR_END: main

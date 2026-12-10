mod Main

// withdraw asserts, but its row does not name Assert.
// refuses: E0413: 6, 5
fn withdraw(balance: Int, amount: Int) -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

fn main() -> Int = withdraw(80, 50)

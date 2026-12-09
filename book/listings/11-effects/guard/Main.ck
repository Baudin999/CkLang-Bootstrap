mod Main

// ANCHOR: withdraw
// What is left of a balance after a withdrawal. The withdrawal never takes more than the balance holds: withdraw
// asserts it, so its row names Assert.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
    Assert::that(amount <= balance);
    balance - amount
}
// ANCHOR_END: withdraw

// 50 is within 80, so the assert holds and 30 is left.
// returns: 30
fn main() -> Int = withdraw(80, 50)

// A test's row holds Assert without writing it.
test fn a_withdrawal_leaves_the_rest() -> Unit = Assert::that(withdraw(80, 50) == 30)

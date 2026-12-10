mod Ledger

// withdraw guards itself: an amount past the balance is a defect in its caller, and the assert crashes the run.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

// Taking 8 from 50 leaves 42.
test fn a_withdrawal_lowers_the_balance() -> Unit = Assert::that(withdraw(50, 8) == 42)

// Taking the whole balance leaves nothing.
test fn the_whole_balance_may_go() -> Unit {
    let left: Int = withdraw(42, 42);
    Assert::that(left == 0)
}

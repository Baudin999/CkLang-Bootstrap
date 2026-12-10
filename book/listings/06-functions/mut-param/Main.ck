mod Main

// ANCHOR: account
record Account { balance: Int }

// A mut parameter is the caller's place, lent for the call: deposit writes the account where it lies.
fn deposit(mut account: Account, amount: Int) -> Unit {
    mut account.balance with account.balance + amount;
}
// ANCHOR_END: account

// ANCHOR: main
// The caller passes a place it may write, a `let mut`, and sees the write after the call.
// returns: 42
fn main() -> Int {
    let mut savings: Account = Account { balance: 30 };
    deposit(savings, 12);
    savings.balance
}
// ANCHOR_END: main

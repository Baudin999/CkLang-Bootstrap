mod Main

record Account { balance: Int }

fn empty(mut account: Account) -> Unit {
    mut account.balance with 0;
}

// `savings` is a plain let, which nothing may write, so it cannot be lent to a mut parameter.
// refuses: E0788: 13, 11
fn main() -> Int {
    let savings: Account = Account { balance: 10 };
    empty(savings);
    savings.balance
}

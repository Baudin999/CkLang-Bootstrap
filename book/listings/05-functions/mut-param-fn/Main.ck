mod Main

record Account { balance: Int }

fn bump(mut account: Account) -> Unit {
    mut account.balance with account.balance + 1;
}

fn each(f: Fn(Account) -> Unit, account: Account) -> Unit {
    f(account);
}

// bump writes the place it is lent, and a Fn has no mut parameter, so bump is passed as no Fn.
// refuses: E0987: 17, 10
fn main() -> Int {
    let account: Account = Account { balance: 1 };
    each(bump, account);
    account.balance
}

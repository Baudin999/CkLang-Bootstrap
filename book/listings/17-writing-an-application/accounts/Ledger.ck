mod Ledger

fn balance(accounts: Accounts, id: Int) -> Int or UnknownAccount {
    let mut found: Int or UnknownAccount = UnknownAccount { id: id };
    for account in accounts {
        if account.id == id {
            mut found with account.balance;
        }
    }
    found
}

// Account 2 holds 300 cents.
test fn balance_reads_the_account_of_its_number() -> Unit {
    let accounts: Accounts = [Account { id: 1, balance: 500 }, Account { id: 2, balance: 300 }];
    match balance(accounts, 2) {
    | cents: Int => Assert::that(cents == 300)
    | UnknownAccount => Assert::that(false)
    }
}

// No account has the number 9.
test fn balance_of_a_number_no_account_has_is_an_error() -> Unit {
    let accounts: Accounts = [Account { id: 1, balance: 500 }];
    Assert::that(balance(accounts, 9) is UnknownAccount)
}

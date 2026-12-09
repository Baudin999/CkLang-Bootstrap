mod Ledger

// The slots of a list of accounts, which holds holders of them.
type Slots = List<Account, size: holders>

fn find(accounts: Accounts, id: Int) -> Option<Account> {
    let mut found: Option<Account> = None;
    for account in accounts::<Slots> {
        if account.id == id {
            mut found with Some(account);
        }
    }
    found
}

fn move(accounts: Accounts, transfer: Transfer) -> Accounts {
    let mut after: Slots = accounts::<Slots>;
    for (account, slot) in accounts::<Slots> {
        if account.id == transfer.from {
            mut after[slot].balance with account.balance - transfer.amount;
        } else if account.id == transfer.to {
            mut after[slot].balance with account.balance + transfer.amount;
        }
    }
    after::<Accounts>
}

impl Banking<Accounts> {
    fn apply(accounts: Accounts, transfer: Transfer) -> Outcome {
        if transfer.amount <= 0 || transfer.from == transfer.to {
            Outcome::Malformed
        } else {
            match find(accounts, transfer.from) {
            | None => Outcome::Malformed
            | Some(payer) => {
                match find(accounts, transfer.to) {
                | None => Outcome::Malformed
                | Some(payee) => {
                    if payer.balance < transfer.amount {
                        Outcome::Overdrawn { short: transfer.amount - payer.balance }
                    } else {
                        Outcome::Moved { accounts: move(accounts, transfer) }
                    }
                }
                }
            }
            }
        }
    }

    fn total(accounts: Accounts) -> Int {
        let mut sum: Int = 0;
        for account in accounts::<Slots> {
            mut sum with sum + account.balance;
        }
        sum
    }
}

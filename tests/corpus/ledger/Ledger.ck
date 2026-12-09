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

// The accounts with the payer and the payee in the slots of their ids.
fn settled(accounts: Accounts, payer: Account, payee: Account) -> Accounts {
    let mut after: Slots = accounts::<Slots>;
    for (account, slot) in accounts::<Slots> {
        if account.id == payer.id {
            mut after[slot] with payer;
        } else if account.id == payee.id {
            mut after[slot] with payee;
        }
    }
    after::<Accounts>
}

// The transfer between the two accounts it names: a payer's balance below 0 is an overdraft, and a payee's past what a
// balance holds leaves it full.
fn transferred(accounts: Accounts, payer: Account, payee: Account, amount: u32) -> Outcome {
    match u32::checked(payer.balance - amount) {
    | IntegerBound => Outcome::Overdrawn { short: amount::<Int> - payer.balance::<Int> }
    | left: u32 => {
        match u32::checked(payee.balance + amount) {
        | IntegerBound => Outcome::Full
        | received: u32 => {
            let paid: Account = Account { id: payer.id, balance: left };
            let credited: Account = Account { id: payee.id, balance: received };
            Outcome::Moved { accounts: settled(accounts, paid, credited) }
        }
        }
    }
    }
}

impl Banking<Accounts> {
    fn apply(accounts: Accounts, transfer: Transfer) -> Outcome {
        if transfer.amount == 0 || transfer.from == transfer.to {
            Outcome::Malformed
        } else {
            match find(accounts, transfer.from) {
            | None => Outcome::Malformed
            | Some(payer) => {
                match find(accounts, transfer.to) {
                | None => Outcome::Malformed
                | Some(payee) => transferred(accounts, payer, payee, transfer.amount)
                }
            }
            }
        }
    }

    fn total(accounts: Accounts) -> Int {
        let mut sum: Int = 0;
        for account in accounts::<Slots> {
            mut sum with sum + account.balance::<Int>;
        }
        sum
    }
}

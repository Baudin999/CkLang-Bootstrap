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

// ANCHOR: transfer
// The accounts with the amount taken from the payer and given to the payee.
fn moved(accounts: Accounts, order: Transfer) -> Accounts {
    let mut after: Accounts = accounts;
    for (account, slot) in accounts {
        if account.id == order.from {
            mut after[slot].balance with account.balance - order.amount;
        } else if account.id == order.to {
            mut after[slot].balance with account.balance + order.amount;
        }
    }
    after
}

fn transfer(accounts: Accounts, order: Transfer) -> Accounts or Overdrawn or UnknownAccount {
    match balance(accounts, order.from) {
    | unknown: UnknownAccount => unknown
    | paying: Int => {
        if paying < order.amount {
            Overdrawn { short: order.amount - paying }
        } else {
            match balance(accounts, order.to) {
            | unknown: UnknownAccount => unknown
            | Int => moved(accounts, order)
            }
        }
    }
    }
}
// ANCHOR_END: transfer

// ANCHOR: total
fn total(accounts: Accounts) -> Int {
    let mut sum: Int = 0;
    for account in accounts {
        mut sum with sum + account.balance;
    }
    sum
}
// ANCHOR_END: total

// ANCHOR: tests
const two: Accounts = [Account { id: 1, balance: 500 }, Account { id: 2, balance: 300 }];

// 200 cents leave account 1 and reach account 2, and the two still hold 800.
test fn a_transfer_moves_its_amount() -> Unit {
    match transfer(two, Transfer { from: 1, to: 2, amount: 200 }) {
    | after: Accounts => {
        Assert::that(total(after) == 800);
        match balance(after, 1) {
        | cents: Int => Assert::that(cents == 300)
        | UnknownAccount => Assert::that(false)
        }
    }
    | Overdrawn => Assert::that(false)
    | UnknownAccount => Assert::that(false)
    }
}

// Account 2 holds 300 cents, so a transfer of 450 from it is 150 short.
test fn a_payer_without_the_amount_is_overdrawn() -> Unit {
    match transfer(two, Transfer { from: 2, to: 1, amount: 450 }) {
    | Accounts => Assert::that(false)
    | Overdrawn { short } => Assert::that(short == 150)
    | UnknownAccount => Assert::that(false)
    }
}
// ANCHOR_END: tests

mod Ledger

// The ledger holds at most four accounts.
const holders: Int = 4;

record Account { id: Int, balance: Int }

record Transfer { from: Int, to: Int, amount: Int }

// A transfer either moves its money, and the ledger is the accounts after, or is refused: it is Overdrawn, by how far
// the paying account falls short, or Malformed, when an account is unknown, the two accounts are one or the amount is
// not above 0.
data Outcome {
  | Moved { accounts: List<Account, holders> }
  | Overdrawn { short: Int }
  | Malformed
}

fn find(accounts: List<Account, holders>, id: Int) -> Option<Account> {
    let mut found: Option<Account> = None;
    for account in accounts {
        if account.id == id {
            mut found with Some(account);
        }
    }
    found
}

fn move(accounts: List<Account, holders>, transfer: Transfer) -> List<Account, holders> {
    let mut after: List<Account, holders> = accounts;
    for (account, slot) in accounts {
        if account.id == transfer.from {
            mut after[slot].balance with account.balance - transfer.amount;
        } else if account.id == transfer.to {
            mut after[slot].balance with account.balance + transfer.amount;
        }
    }
    after
}

fn apply(accounts: List<Account, holders>, transfer: Transfer) -> Outcome {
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

fn total(accounts: List<Account, holders>) -> Int {
    let mut sum: Int = 0;
    for account in accounts {
        mut sum with sum + account.balance;
    }
    sum
}

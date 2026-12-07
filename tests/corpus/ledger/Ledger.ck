mod Ledger

record Account { id: Int, balance: Int }

record Transfer { from: Int, to: Int, amount: Int }

// A transfer either moves its money, and the ledger is the accounts after, or is refused: it is Overdrawn, by how far
// the paying account falls short, or Malformed, when an account is unknown or the amount is not above 0.
data Outcome {
  | Moved { accounts: List<Account, 4> }
  | Overdrawn { short: Int }
  | Malformed
}

fn balance_of(accounts: List<Account, 4>, id: Int) -> Int {
    let mut balance: Int = 0;
    for account in accounts {
        if account.id == id {
            mut balance with account.balance;
        }
    }
    balance
}

fn holds(accounts: List<Account, 4>, id: Int) -> Bool {
    let mut found: Bool = false;
    for account in accounts {
        if account.id == id {
            mut found with true;
        }
    }
    found
}

fn apply(accounts: List<Account, 4>, transfer: Transfer) -> Outcome {
    let available: Int = balance_of(accounts, transfer.from);
    if (transfer.amount <= 0 || !holds(accounts, transfer.from)) || !holds(accounts, transfer.to) {
        Outcome::Malformed
    } else if available < transfer.amount {
        Outcome::Overdrawn { short: transfer.amount - available }
    } else {
        let after: List<Account, 4> = [for account in accounts => move(account, transfer)];
        Outcome::Moved { accounts: after }
    }
}

fn move(account: Account, transfer: Transfer) -> Account {
    if account.id == transfer.from {
        Account { id: account.id, balance: account.balance - transfer.amount }
    } else if account.id == transfer.to {
        Account { id: account.id, balance: account.balance + transfer.amount }
    } else {
        account
    }
}

fn total(accounts: List<Account, 4>) -> Int {
    let mut sum: Int = 0;
    for account in accounts {
        mut sum with sum + account.balance;
    }
    sum
}

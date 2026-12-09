mod Main

// Three accounts open with 500, 300 and 0 cents.
const opening: Ledger::Accounts = [
    Account { id: 1, balance: 500 },
    Account { id: 2, balance: 300 },
    Account { id: 3, balance: 0 }
];

// The day's transfers.
const orders: List<Ledger::Transfer, Ledger::holders> = [
    Transfer { from: 1, to: 3, amount: 200 },
    Transfer { from: 2, to: 3, amount: 400 },
    Transfer { from: 3, to: 9, amount: 50 },
    Transfer { from: 2, to: 1, amount: 100 }
];

// ANCHOR: main
// The journal writes one line per transfer: the first and the fourth move their cents, the second is overdrawn and the
// third names an account that does not exist. Account 3 ends with 200 cents.
// prints: moved
// prints: refused: overdrawn
// prints: refused: unknown account
// prints: moved
// returns: 200
fn main() -> Int {
    let mut accounts: Ledger::Accounts = opening;
    for order in orders {
        mut accounts with Journal::post(accounts, order);
    }
    match Ledger::balance(accounts, 3) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}
// ANCHOR_END: main

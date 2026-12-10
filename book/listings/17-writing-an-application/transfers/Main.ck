mod Main

// Three accounts open with 500, 300 and 0 cents.
const opening: Ledger::Accounts = [
    Account { id: 1, balance: 500 },
    Account { id: 2, balance: 300 },
    Account { id: 3, balance: 0 }
];

// ANCHOR: main
// The day's transfers.
const orders: List<Ledger::Transfer, Ledger::holders> = [
    Transfer { from: 1, to: 3, amount: 200 },
    Transfer { from: 2, to: 3, amount: 400 },
    Transfer { from: 3, to: 9, amount: 50 },
    Transfer { from: 2, to: 1, amount: 100 }
];

// The first transfer moves 200 cents to account 3. The second is overdrawn, since account 2 holds 300, and the third
// names account 9, which does not exist: neither moves a cent. The fourth moves 100 from account 2 to account 1, so
// account 3 ends with 200.
// returns: 200
fn main() -> Int {
    let mut accounts: Ledger::Accounts = opening;
    for order in orders {
        match Ledger::transfer(accounts, order) {
        | after: Ledger::Accounts => { mut accounts with after; }
        | Overdrawn => {}
        | UnknownAccount => {}
        }
    }
    match Ledger::balance(accounts, 3) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}
// ANCHOR_END: main

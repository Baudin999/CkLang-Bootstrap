mod Main

// Three accounts open with 500, 300 and 0 cents.
const opening: Ledger::Accounts = [
    Account { id: 1, balance: 500 },
    Account { id: 2, balance: 300 },
    Account { id: 3, balance: 0 }
];

// Account 2 holds 300 cents.
// returns: 300
fn main() -> Int {
    match Ledger::balance(opening, 2) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}

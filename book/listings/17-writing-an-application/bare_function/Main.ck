mod Main

// `balance` is a function of Ledger, and Main calls it without its module's path.
// refuses: E0852: 7, 11
fn main() -> Int {
    let accounts: Ledger::Accounts = [Account { id: 1, balance: 500 }];
    match balance(accounts, 1) {
    | cents: Int => cents
    | UnknownAccount => 0
    }
}

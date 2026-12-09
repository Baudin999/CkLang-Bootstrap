mod Main

// Main calls `moved`, which Ledger.ck holds and Ledger.ckh does not declare: it is Ledger's own.
// refuses: E0313: 7, 43
fn main() -> Int {
    let accounts: Ledger::Accounts = [Account { id: 1, balance: 500 }, Account { id: 2, balance: 0 }];
    let after: Ledger::Accounts = Ledger::moved(accounts, Transfer { from: 1, to: 2, amount: 100 });
    Ledger::total(after)
}

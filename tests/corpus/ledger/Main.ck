mod Main

// A run reads at most eight transfers.
const batch: Int = 8;

// Three accounts hold 500, 300 and 0, 800 in all, in a list that holds four.
const opening: List<Ledger::Account, Ledger::holders> = [
    Account { id: 1, balance: 500 },
    Account { id: 2, balance: 300 },
    Account { id: 3, balance: 0 }
];

const transfers: List<Ledger::Transfer, batch> = [
    Transfer { from: 1, to: 2, amount: 200 },
    Transfer { from: 2, to: 3, amount: 400 },
    Transfer { from: 3, to: 1, amount: 500 },
    Transfer { from: 1, to: 3, amount: 300 },
    Transfer { from: 1, to: 2, amount: 1 },
    Transfer { from: 3, to: 2, amount: 250 },
    Transfer { from: 2, to: 2, amount: 10 }
];

// Seven transfers run, two of them overdrafts and one of an account to itself, which are refused, and the accounts end
// at 0, 350 and 450: still 800.
// returns: 800
fn main() -> Int {
    let mut accounts: Ledger::Accounts = opening::<Ledger::Accounts>;
    for transfer in transfers {
        match accounts.apply(transfer) {
        | Moved { accounts: after } => { mut accounts with after; }
        | Overdrawn { short } => { }
        | Full => { }
        | Malformed => { }
        }
    }
    accounts.total()
}

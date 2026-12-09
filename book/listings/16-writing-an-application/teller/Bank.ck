mod Bank

// Three accounts open with 500, 300 and 0 cents.
const opening: Ledger::Accounts = [
    Account { id: 1, balance: 500 },
    Account { id: 2, balance: 300 },
    Account { id: 3, balance: 0 }
];

// The teller takes this many transfers, then closes.
const day: Int = 4;

// ANCHOR: teller
// The Teller owns the accounts. It posts each transfer it receives, one at a time, and after the day's last it checks
// that the cents add up to what the accounts opened with and stops.
actor Teller {
    let mut accounts: Ledger::Accounts = opening;
    let mut posted: Int = 0;

    fn start() -> Unit {
    }

    fn receive<Ledger::Transfer, 4>(order: Ledger::Transfer) effect Supervisor, Console -> Unit {
        mut accounts with Journal::post(accounts, order);
        mut posted with posted + 1;
        if posted == day {
            let total: Int = Ledger::total(accounts);
            let mut line: String = "closed: ";
            mut line with Journal::joined(line, total.show());
            if total == Ledger::total(opening) {
                Console::line(Journal::joined(line, " cents, the books balance"));
            } else {
                Console::line(Journal::joined(line, " cents, the books do not balance"));
            }
            Supervisor::stop<Teller>();
        } else {
        }
    }
}
// ANCHOR_END: teller

// ANCHOR: clerk
// The Clerk hands the Teller the day's transfers and is done.
actor Clerk {
    fn start() effect Supervisor -> Unit {
        Supervisor::SendMessage<Teller>(Transfer { from: 1, to: 3, amount: 200 });
        Supervisor::SendMessage<Teller>(Transfer { from: 2, to: 3, amount: 400 });
        Supervisor::SendMessage<Teller>(Transfer { from: 3, to: 9, amount: 50 });
        Supervisor::SendMessage<Teller>(Transfer { from: 2, to: 1, amount: 100 });
        Supervisor::stop<Clerk>();
    }
}
// ANCHOR_END: clerk

mod Journal

// ANCHOR: post
fn post(accounts: Ledger::Accounts, order: Ledger::Transfer) effect Console -> Ledger::Accounts {
    match Ledger::transfer(accounts, order) {
    | after: Ledger::Accounts => {
        Console::line("moved");
        after
    }
    | Overdrawn => {
        Console::line("refused: overdrawn");
        accounts
    }
    | UnknownAccount => {
        Console::line("refused: unknown account");
        accounts
    }
    }
}
// ANCHOR_END: post

// ANCHOR: test
// A test's run writes through the mock of Console's provider, which keeps each line.
test fn each_transfer_writes_one_line() -> Unit {
    let accounts: Ledger::Accounts = [Account { id: 1, balance: 500 }];
    let after: Ledger::Accounts = post(accounts, Transfer { from: 1, to: 2, amount: 100 });
    Assert::that(StdioConsole::mock.lines == ["refused: unknown account"])
}
// ANCHOR_END: test

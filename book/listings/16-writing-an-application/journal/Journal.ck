mod Journal

// ANCHOR: joined
fn joined(text: String, extra: String) -> String {
    let mut line: String = text;
    match line.append(extra) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// 60 bytes leave room for 4 more, so 10 more do not fit, and the text comes back as it was.
test fn joined_keeps_a_text_too_full_for_more() -> Unit {
    let full: String = "012345678901234567890123456789012345678901234567890123456789";
    Assert::that(joined(full, "0123456789") == full)
}
// ANCHOR_END: joined

// ANCHOR: lines
// "moved 200 from 1 to 3".
fn moved_line(order: Ledger::Transfer) -> String {
    let mut line: String = "moved ";
    mut line with joined(line, order.amount.show());
    mut line with joined(line, " from ");
    mut line with joined(line, order.from.show());
    mut line with joined(line, " to ");
    joined(line, order.to.show())
}

// "refused: account 2 is 100 short".
fn short_line(order: Ledger::Transfer, short: Int) -> String {
    let mut line: String = "refused: account ";
    mut line with joined(line, order.from.show());
    mut line with joined(line, " is ");
    mut line with joined(line, short.show());
    joined(line, " short")
}

// "refused: no account 9".
fn unknown_line(id: Int) -> String = joined("refused: no account ", id.show())
// ANCHOR_END: lines

// ANCHOR: post
fn post(accounts: Ledger::Accounts, order: Ledger::Transfer) effect Console -> Ledger::Accounts {
    match Ledger::transfer(accounts, order) {
    | after: Ledger::Accounts => {
        Console::line(moved_line(order));
        after
    }
    | Overdrawn { short } => {
        Console::line(short_line(order, short));
        accounts
    }
    | UnknownAccount { id } => {
        Console::line(unknown_line(id));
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
    Assert::that(StdioConsole::mock.lines == ["refused: no account 2"])
}
// ANCHOR_END: test

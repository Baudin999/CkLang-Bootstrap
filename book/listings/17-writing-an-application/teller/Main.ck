mod Main

// The Supervisor starts the Teller, then the Clerk, which sends the four transfers into the Teller's mailbox. The Teller
// posts them in the order they were sent, and after the fourth the books balance: 800 cents before and after.
// prints: moved 200 from 1 to 3
// prints: refused: account 2 is 100 short
// prints: refused: no account 9
// prints: moved 100 from 2 to 1
// prints: closed: 800 cents, the books balance
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// ANCHOR: test
// A test's run calls the mock of Console's provider, which keeps the five lines the day writes.
test fn the_day_posts_every_transfer_in_order() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == [
        "moved 200 from 1 to 3",
        "refused: account 2 is 100 short",
        "refused: no account 9",
        "moved 100 from 2 to 1",
        "closed: 800 cents, the books balance"
    ])
}
// ANCHOR_END: test

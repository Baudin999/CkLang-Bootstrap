mod Main

// With a budget of 100, Trader skips symbol 0, which costs 120, and buys symbol 1, which costs 95.
// prints: skip symbol 0 at 120
// prints: buy symbol 1 at 95
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// A test's run calls the mock of Console's provider, which keeps the Trader's two lines.
test fn the_trader_decides_on_each_price() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == ["skip symbol 0 at 120", "buy symbol 1 at 95"])
}

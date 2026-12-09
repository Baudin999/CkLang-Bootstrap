mod Main

// ANCHOR: main
// The shelf holds five apples. Order 1 takes three and order 2 takes two, which empties it, so order 3 finds none.
// prints: order 1: reserved
// prints: order 2: reserved
// prints: order 3: sold out
// returns: 0
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}
// ANCHOR_END: main

// ANCHOR: test
// The test's run keeps the Log's lines in the mock of Console.
test fn the_third_order_finds_the_shelf_empty() -> Unit {
    let returned: Int = main();
    Assert::that(StdioConsole::mock.lines == ["order 1: reserved", "order 2: reserved", "order 3: sold out"])
}
// ANCHOR_END: test

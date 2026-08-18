// greeter_two_tests — the greeter, with TWO `Log` `test fn`s.
//
// This is the exact user scenario for the P2.6 shared-emission fix: a copy of the
// `greeter` corpus app whose bundled stdlib `Log` mock is exercised by two
// `test fn`s. Both tests call the SAME user fn `greet`, which calls the SAME
// effect op `Log::info`, which the bundled mock routes to `fn info(msg)` —
// appending a `LogLine` to the mock's owned `List<LogLine>` state.
//
// Before the fix the two tests each re-emitted `greet` (`ck_user_fn_<id>`) and
// the `Log` region (`ck_mock_state_<id>`) into the one test object, so Cranelift
// rejected it with `Duplicate definition of identifier: ...`. Now the shared user
// fn, the shared mock op, and the region are emitted once; each test re-inits the
// region at its own (sequential) entry, so state is fresh per test invocation.
//
// Isolation is asserted by distinct names: `greet_uses_the_name` greets
// "Vincent" and reads `entries[0].message == "Hi, Vincent"`; the second test
// greets "Ada" and reads `entries[0].message == "Hi, Ada"`. Had the two tests
// shared one region (state bled), the second would still see "Hi, Vincent" at
// index 0 and its assert would fail.

mod Main

// The shared function under test: names the `Log` interface in its effect row,
// resolved callee-driven. Under `ckc test` `Log::info` routes to the bundled mock.
fn greet(name: String) -> Unit effect Log {
  Log::info("Hi, " ++ name)
}

actor Main {
  fn spawn() -> Unit {
    greet("world"::String)
  }

  test {}
}

// Test ONE: greet "Vincent" and read its own captured line back at index 0.
test fn greet_uses_the_name(l: Log) effect Assert {
  greet("Vincent"::String);
  Assert::equal(l.entries[0].message, "Hi, Vincent", "first test greets Vincent");
  Assert::equal(l.entries[0].level, Log::LogLevel::Info, "first greeting logged at Info");
}

// Test TWO: greet "Ada" into its OWN fresh mock state. A bled region from the
// first test would put "Hi, Vincent" at index 0 and flip this assert to failed.
test fn greet_uses_the_name2(l: Log) effect Assert {
  greet("Ada"::String);
  Assert::equal(l.entries[0].message, "Hi, Ada", "second test sees fresh state, greets Ada");
}

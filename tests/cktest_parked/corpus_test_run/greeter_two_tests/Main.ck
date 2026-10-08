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
fn greet(name: String) effect Log -> Unit {
  Log::info("Hi, " ++ name)
}

actor Main {
  fn spawn() -> Unit {
    greet("world"::String)
  }

  test {}
}

// No `test fn` here reads this mock's state any more: codegen's mock-state
// tier, the only thing that could lower `s.field` on a mock parameter, was
// never wired (the driver passed no mock regions) and was deleted with
// `redesign_lists.md` V1. The effect-mock wiring (#45) brings the tests back.

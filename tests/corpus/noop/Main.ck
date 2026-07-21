// Main — the smallest runnable CkLang app: an entry actor that does nothing.
//
// "Running an application" boots the universal root supervisor and auto-spawns
// `actor Main` in `Main.ck` (docs/impl/runtime/substrate-and-supervisor.md ·
// "locked sub-decisions"; docs/modules.md · "Entry point"). This file is the
// minimum surface that makes that work: no state, no effects, no body.
//
// Every actor carries a `test {}` block — no exceptions, leaf entry actor or
// not (docs/actors.md · "test"). With nothing to mock and no state to seed,
// the block is empty.
//
// As the runtime grows (order 2: behavior evaluation; order 7: real effects),
// this app stays a noop — it is the floor's "hello, lifecycle" benchmark, the
// shape against which every later increment must remain clean.

mod Main

actor Main {
  fn spawn() {}
  test {}
}

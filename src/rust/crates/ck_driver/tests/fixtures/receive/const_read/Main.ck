// const_read — MA3c-2a error fixture: a `receive` body reading an actor
// ITEM that is not a `state` field.
//
// `state` fields lower since MA3c-2a (word Loads/Stores off the state
// region), but an actor-root `const` (and a helper `fn`) referenced inside
// a receive body still has no lowering — hoisting must stay the honest
// spanned `LowerError::ReceiveState`, never a garbage read. Driven by
// `receive_dispatch_run.rs`.

mod Main

actor Main {
  const LIMIT = 5

  spawn() -> Unit {}

  receive<Int>(m) {
    let x = LIMIT + m;
  }

  test {}
}

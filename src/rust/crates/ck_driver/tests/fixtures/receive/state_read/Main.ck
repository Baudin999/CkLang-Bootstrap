// state_read — MA3c-1 error fixture: a `receive` body reading actor state.
//
// The state field resolves (the per-actor item scope) and the body
// type-checks, but the per-actor state region a handler reads through its
// first ABI word is MA3c-2's kernel-slice bootstrap — hoisting must be the
// honest spanned `LowerError::ReceiveState`, never a garbage read. Driven
// by `receive_dispatch_run.rs`.

mod Main

actor Main {
  state {
    total: Int = 0,
  }

  spawn() -> Unit {}

  receive<Int>(m) {
    let x = total + m;
  }

  test {}
}

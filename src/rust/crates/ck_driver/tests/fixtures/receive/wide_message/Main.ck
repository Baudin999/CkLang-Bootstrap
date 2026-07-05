// wide_message — MA3c-1 error fixture: a `receive<T>` whose T cannot ride
// ONE mailbox word (a `String` is a two-word (ptr, len) value, and its bytes
// live in the SENDER's arena — send-is-serialize forbids the alias). The
// honest spanned `LowerError::ReceiveMessage` names MA4's message codec as
// the closing slice. Driven by `receive_dispatch_run.rs`.

mod Main

actor Main {
  spawn() -> Unit {}

  receive<String>(s) {}

  test {}
}

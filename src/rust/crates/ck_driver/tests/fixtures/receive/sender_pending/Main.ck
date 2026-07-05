// sender_pending — MA3c-1 error fixture: a `receive` body that REPLIES.
//
// `sender` binds (MA2c) and the fire-and-forget reply TYPE-CHECKS (opaque
// sends are deliberately unchecked), but a reply needs the send transport —
// MA3c-3's slice. Hoisting this handler must be the honest spanned
// `LowerError::ReceiveSender`, never a silently-dropped reply. Driven by
// `receive_dispatch_run.rs` through the REAL `compile_project_object` path.

mod Main

data Note {
  Ping,
}

actor Main {
  spawn() -> Unit {}

  receive<Note>(n) {
    sender.send(n)
  }

  test {}
}

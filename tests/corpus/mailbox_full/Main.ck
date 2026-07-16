// mailbox_full — the MA3a crash twin (the `arena_oom` pattern): enqueuing
// capacity+1 messages fires `Mailbox.ck`'s REAL raise through the LC10
// machinery, observed at the entry boundary.
//
// The ring is installed with capacity 2; the third enqueue finds
// `count == capacity` and takes `enqueue`'s `true` arm —
// `Panic::raise(MailboxFull::NoFreeSlot, …)` — the LOCKED decision
// (decisions-scheduler-model.md): a send into a full mailbox raises at the
// send site, immediately, with memory exactly as sized. NO backpressure
// (a parked message would be unaccounted state outside every declared
// bound), NO silent drop. `main` installs no `trap`, so the pending raise
// propagates past every frame to the freestanding entry boundary, which
// reports `<error>: <hint>` on STDERR and exits 101 — and the tail
// `Floor::write_bytes` never runs (no stdout): the raise BROKE the stack.
//
// Gated by `ck_driver/tests/mailbox_run.rs` — exit 101, stderr names
// `MailboxFull::NoFreeSlot`, stdout empty.

mod Main

fn main() -> Unit {
  let mb = Mailbox::install(2, 8);
  Mailbox::enqueue(mb, 1);
  Mailbox::enqueue(mb, 2);
  Mailbox::enqueue(mb, 3);
  let out_len = Bytes::str_len("unreachable: the third enqueue must raise"::<String>);
  Floor::write_bytes(1::<i64>, Bytes::of_str("unreachable: the third enqueue must raise"::<String>), out_len::<i64>);
}

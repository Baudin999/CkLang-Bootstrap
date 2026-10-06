# Run — ring_overflow

Carried over from the retired `ring_overflow_run.rs`, which asserted this by hand.

The **`Ring.ck` overflow** gate (the `mailbox_full` / `arena_oom` crash-twin
pattern): enqueuing capacity+1 values into the pure-CkLang `Ring.ck` ring
fires the locked no-backpressure decision (`plan_actor_state.md` §4,
decisions-scheduler-model.md: a full ring RAISES, never blocks and never
allocates) as a REAL LC10 crash.

- `ring_overflow` → **exit 101**: a capacity-2 ring takes two enqueues, then
the third finds every block live and raises `RingFull::NoFreeBlock` at the
enqueue site; untrapped, the raise BREAKS the stack (the tail
`Floor::write_bytes` never runs — empty stdout) and the entry boundary
reports `<error>: <hint>` on stderr. Also pins the cross-module may-raise
closure: the app's `main` gets a post-call cell check on a raising fn from
the `Ring` module.

Freestanding harness mirrors `mailbox_run.rs`. Docker + host binutils are
hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 101
stdout: ""
stderr_contains: "RingFull::NoFreeBlock"
stderr_contains: "ring is full"
```

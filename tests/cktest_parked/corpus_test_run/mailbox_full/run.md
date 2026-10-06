# Run — mailbox_full

Carried over from the retired `mailbox_run.rs`, which asserted this by hand.

The **`MA3a` `Mailbox.ck`** gate (`plan.md` row 14c's first checkpoint): the
bounded FIFO ring in PURE CkLang — a pre-allocated region of N slots
recycled by head/tail advance (NEVER a per-message allocation) — proves
FIFO order and wraparound, and the locked mailbox-full decision
(`docs/decisions/decisions-scheduler-model.md`: full = raise, never backpressure) fires
as a REAL LC10 crash.

Two fixtures:

- `mailbox_ring` → **exit 42**: four enqueues fill a capacity-4 ring
(`len == 4`), two dequeues drain the OLDEST two (FIFO, not LIFO), two
more enqueues WRAP the tail through recycled slots, four dequeues drain
across the wrap in arrival order, `len == 0` at the end — every value
proven by full-width `==` (distinct primes; any wrong order lands on a
distinct non-42 exit).
- `mailbox_full` → **exit 101** (the `arena_oom` crash-twin pattern):
enqueuing capacity+1 raises `MailboxFull::NoFreeSlot` at the send site;
untrapped, the raise BREAKS the stack (the tail `Floor::write_bytes` never runs
— empty stdout) and the entry boundary reports `<error>: <hint>` on
stderr. This gate also pins the `MA3a` cross-module may-raise closure:
the app's `main` gets a post-call cell check on a raising fn from
ANOTHER module.

Freestanding "Done when" properties mirror `bytes_roundtrip_run.rs`:
empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker +
host binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 101
```

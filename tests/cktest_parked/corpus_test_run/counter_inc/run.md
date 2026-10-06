# Run — counter_inc

Carried over from the retired `counter_inc_run.rs`, which asserted this by hand.

The **`counter_inc` payload** gate (the owner's hand-authored payload-slice
kill, 2026-07-24): a SUM-TYPE message (`CounterMessage { Inc(Int), Report }`)
crosses the mailbox ring AS ITS VALUE — block sizing off the union frame,
copy-in at enqueue, delivery at dispatch.

- `Main` sends five DISTINCT increments through the owner's module-qualified
  namespaced constructors (`Counter::CounterMessage::Inc(1..5)`) plus the
  bare-variant value `Counter::CounterMessage::Report`; each payload is
  copied into the instance's mailbox ring block at enqueue and delivered to
  `receive<Inc>` as the message value at dispatch.
- `receive<Inc>` reads the payload with the ordinary payload `match` and
  ADDS it to the persistent state — never `+ 1` — so only real payload
  crossing can produce the sum.

Proof: **exit 0**, stdout `counted to: 15\n` (1+2+3+4+5) — a dropped,
zeroed, or mis-offset payload cannot print 15.

Freestanding "Done when" properties mirror `dummy_supervisor_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
are hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 0
stdout: "counted to: 15\n"
```

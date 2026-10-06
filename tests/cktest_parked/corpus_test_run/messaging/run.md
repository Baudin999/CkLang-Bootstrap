# Run — messaging

Carried over from the retired `messaging_run.rs`, which asserted this by hand.

The **messaging exploration** gate: the `counter/` request/reply dialogue
(docs/actors.md · "Multi-typed receive") realized as PURE CkLang with ZERO
actor machinery — no `actor`/`spawn`/`receive`/`send`/`Supervisor`/
`Scheduler`. It proves that inter-party communication is a MEMORY DISCIPLINE
over the pure-CkLang `Mailbox.ck` ring, not a runtime primitive: a typed
`data Cmd` message, a hand-written (tag, payload) wire codec, a two-word
request channel + a one-word reply channel, and `match`-dispatch — all
CkLang over the floor the compiler already has.

The producer sends `Add(7)`, `Add(11)`, `Add(13)`, `Report` into the request
ring up front (asynchronous — the ring buffers the burst); the consumer
drains it, folds the payloads (7 + 11 + 13), and on `Report` publishes the
total into the reply ring; the producer reads it back and proves it is 31.
Distinct primes make any dropped, duplicated, or mis-decoded message land off
the summed total → off the all-checks-pass arm:

- `messaging` → **exit 42**: the reply held exactly the summed total.

Freestanding "Done when" properties mirror `mailbox_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils are
hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```

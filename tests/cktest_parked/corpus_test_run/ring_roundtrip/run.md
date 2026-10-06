# Run — ring_roundtrip

Carried over from the retired `ring_roundtrip_run.rs`, which asserted this by hand.

The **`Ring.ck`** gate (owner request, 2026-07-23 — "so much of what we do is
based on this idea of a Ring; I want it expressed in CkLang in the stdlib"):
the bounded ring of fixed-size blocks in PURE CkLang — a pre-allocated region
of N blocks recycled by read/write cursor CYCLE (NEVER a per-value
allocation) — proves FIFO order and the write cursor cycling past the end,
all CkLang over the floor the compiler already has. The ring is the
load-bearing memory idea of the runtime (receive blocks, mailboxes); this
stone gates the generalized shape.

- `ring_roundtrip` → **exit 42**: three enqueues fill a capacity-4 ring,
two dequeues drain the OLDEST two (FIFO, not LIFO), three more enqueues
CYCLE the write cursor past the end (block 3, wrap to 0, then 1 — recycled
storage over the released slots), four dequeues drain across the wrap in
arrival order, `len == 0` at the end — every value proven by full-width
`==` (distinct primes; any wrong order lands on a distinct non-42 exit).

Freestanding "Done when" properties mirror `messaging_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils are
hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```

# Run — receive_many

The **receive arity** gate: an actor may carry as many `receive` fns as its
author writes, and the generated mailbox arithmetic scales with them.

Until 2026-08-12 it could not. The §2a desugar writes the size law
(`header + sizeof(state) + Σ over receivers of concurrency × block_size`) out
as ordinary CkLang, and joined each Σ's terms with a bare `" + "`. CkLang
deliberately refuses unparenthesised same-precedence chaining (E0146 — "no
associativity is universal"), so at three receive fns `ck_mbbytes` and
`ck_filled` emitted `a + b + c` and the compiler rejected source it had just
generated itself; at four, the per-mailbox `ahead` offset did too. The cap was
TWO. A parenthesised left fold (`((a + b) + c)`) replaced the join at all three
sites.

Five receives is the smallest arity that puts three terms in `ahead` and five in
both whole-set sums, so one app exercises every site.

- `Main`'s spawn starts `Sink` through the generated lifecycle and sends one
  message of each of its five types. Each message type owns its own mailbox
  (one mailbox per `receive`, D1), so five mailboxes lie consecutively behind
  the state record inside the actor's one region.
- The four accumulating handlers each add a DISTINCT POWER OF TWO, so the
  total is a bit set. `Report` is sent last and the drain takes the globally
  oldest arrival stamp across the five mailboxes, so it observes all four.

Proof: **exit 0**, stdout `counted to: 15\n` (1+2+4+8) — a dropped handler, a
doubled dispatch, or two message types sharing a slot each produce a different
number, and the four cannot be observed at all unless the fifth ran too.

Freestanding "Done when" properties are the sweep's universal invariant: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB.

```run
exit: 0
stdout: "counted to: 15\n"
```

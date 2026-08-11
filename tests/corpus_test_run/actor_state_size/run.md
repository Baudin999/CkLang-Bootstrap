# Run — actor_state_size

Revived from `corpus_parked/` (2026-08-11): the `state { }` block was retired by the §2 surface, so the parser bailed out of the actor body; two `let mut` statements are the whole fix.

This is the state-as-record SIZE stone — its `spawn` is deliberately empty, so the contract is that it boots and exits cleanly. The size itself is a compile-time fact, gated by `sizes_query`.

```run
exit: 0
```

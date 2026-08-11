# Run — receive_dispatch

Revived from `corpus_parked/` (2026-08-11): three stale facts — `-> Int` returns violate `Receive<T,M>`'s `-> Unit`, bare-variant `data` has no ABI row so it cannot be a message payload, and the binder `c` collided with the desugar-injected receiver.

A compile-and-boot stone: it proves the receive shape resolves and links.

```run
exit: 0
```

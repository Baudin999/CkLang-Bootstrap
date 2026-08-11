# Run — primes

Carried over from the retired `primes_run.rs`, which asserted this by hand.

The **primes gate** — the first COMPUTATIONAL-SCALE stone (the Primes
drag-race seed): the sieve of Eratosthenes to 1,000,000 in pure CkLang
over the Memory floor — ~3.1M `while<N>` iterations (2,122,048 strikes +
the 999,999-step count walk) over a 1,000,001-byte flag region, a scale
no other stone reaches, designed entirely inside the landed language (no
integer `/` or `%`, no bit ops — one `::<u8>` byte per flag, strikes
advance by `j + f`; no allocation inside any loop — one up-front scratch
region holds every memory-held cursor).

The stone (`corpus/primes`) carries the proof as an exact-value chain
(the `mailbox_ring` pattern): `count == 78498` (pi(10^6), load-bearing),
999,983 (the largest prime under the limit) UNMARKED, 999,981
(= 3 * 333,327) MARKED, 2 unmarked, 4 marked — five distinct failure
exits (1..5), all held -> **exit 42**. This gate asserts that exit, the
freestanding sibling-gate properties (empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB), and REPORTS the timed container re-exec
of the linked binary (the `clock_coalesce_run.rs` measurement pattern —
compile time kept out by re-exec'ing): the whole sieve is pure CPU over
one mmap'd megabyte, so the round-trip is dominated by `docker exec`
overhead — a run measured in SECONDS would be pathological.

Docker + host binutils are hard requirements, so this is not `#[ignore]`d;
a process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```

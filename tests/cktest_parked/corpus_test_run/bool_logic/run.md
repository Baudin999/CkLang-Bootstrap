# Run — bool_logic

Carried over from the retired `bool_logic_run.rs`, which asserted this by hand.

The **B6a value-logical** gate (`plan_values.md` §10 Phase B): value-level
`&&` / `||` / `!` on `Bool` — SYMBOLS (the owner's three-layer taxonomy,
2026-07-09: TYPE logical = WORDS, VALUE logical = SYMBOLS, bitwise = B6b).
`&&` / `||` SHORT-CIRCUIT via the EXISTING branch tier (`a && b` ≡ `if a then
b else false`; `a || b` ≡ `if a then true else b`) — NOT a floor leaf, so the
ISA row-set stays 23; `!` rides the scalar tier (`!a` ≡ `a == false`, an
unsigned `icmp` of the 1-byte truth word).

One fixture, exiting **42**:

- `bool_logic` — proves the truth table of `&&` / `||` / `!` (checks 1..8,
each an independently-computed value in a `match`), AND proves SHORT-CIRCUIT
is real (checks 9..12) by OBSERVING it through the Memory floor: `poke(s,
at)` writes a `1` byte at `s[at]` and returns `true`; whether the RHS of a
`&&` / `||` ran is READ BACK from the `os_acquire`-zeroed region. A
short-circuited `false && poke(s, 0)` leaves `s[0]` at `0`; a non-short-
circuiting impl would run `poke` and flip it to `1`, breaking check 9 and
exiting `9` instead of `42`. Companion checks (`true && poke(s, 1)` ->
`s[1] == 1`) prove `poke` genuinely writes when reached, so a skipped
witness is short-circuit, not a dead `poke`. Mutating any truth-table
operand flips a distinct non-42 exit (1..12).

Freestanding "Done when" properties mirror `primes_run.rs` (the Memory floor
is inline syscalls — no libc, no `ck_rt`): empty NEEDED, empty `nm -u`, no
libc/`ck_rt` symbols, low KB. Docker + host binutils (`readelf`, `nm`) are
hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```

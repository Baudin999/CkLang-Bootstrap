# `effect Rand` — randomness

**Status: Sketched.** Operation contracts are pending the standard-library design pass.

## Role

`Rand` is the capability for non-deterministic random values. A function that draws from a random source must declare `effect Rand`. This makes randomness visible in signatures — the AI reading a function with `effect Rand` knows it is non-deterministic.

## Operation surface (sketched)

Per [../effects.md](../effects.md#standard-effect-set):

```
effect Rand {
  fn next_u64()                  -> u64
  fn range(lo: i64, hi: i64)     -> i64    // [lo, hi)
  fn bool()                      -> Bool
}
```

The full sketch will likely include:

- **Typed range operations** for each integer width and for floats.
- **Sample from a list** — pick one element uniformly.
- **Shuffle a list** — Fisher-Yates.
- **Cryptographic** vs **non-cryptographic** distinction. Likely two providers: `mod CryptoRand provides Rand` and `mod XorShiftRand provides Rand`, with the same effect surface. Which one a given environment resolves `Rand` to is selected once by infra-as-code config, not per actor.
- **Seeding.** A seedable mock for testing — the bundled `test` block needs `seed fn set_seed(s: u64)`.

Exact surface lands in the stdlib design pass.

## Why effect-tracked

Randomness is a side effect — calling `Rand::next_u64()` twice gives different values. The compiler reads `effect Rand` and:

1. Forbids calls from pure functions (no `effect` row).
2. Makes the dependency on a random source explicit at every call boundary.
3. Allows tests to substitute a deterministic mock without changing call sites.

## What is locked

- **Existence.** `Rand` is in the standard effect set.
- **Role.** Randomness.
- **Operation *names*.** `next_u64`, `range`, `bool` at minimum.

## What is pending design

- **Crypto vs non-crypto separation.** Two providers or two effects?
- **Float distribution operations.**
- **`range` semantics.** Half-open `[lo, hi)` or closed `[lo, hi]`?
- **Seeding API in the test block.**
- **Sampling from collections.**

## See also

- [../effects.md](../effects.md) — effect mechanics.

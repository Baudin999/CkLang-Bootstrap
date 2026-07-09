# plan_primes.md — make the sieve ~20× faster

Work item **#3** (see [plan.md](plan.md), work order). The sieve is CkLang over a
`Memory` region; the only native seam is the `mmap`/`clock_gettime` syscalls.
There is no magic optimizer — every speedup is an explicit, lowered change.

## Baseline (`tests/corpus/primes/README.md`)

Sieve to 1,000,000 ≈ 4.9 ms in-container; ~1,000 passes/5 s; **byte-per-flag** over
an `os_acquire` region (8× the memory traffic of a bitset); the `while<N>` bound
guard costs a counter+compare+branch **every hot iteration**; no `/`, no `%`;
single core; Cranelift emits mechanically (no unroll/vectorize). `primes_actor_garage`
(odds-only) measured ~1.66×.

## Phase 1 — source-level wins (no compiler change, available now)

Hand-written edits to `primes_actor_garage.ck`. These fit the "no magic optimizer"
rule exactly: each is an **explicit source rewrite**, not something the compiler
does behind your back. None needs a new floor leaf or language feature.

1. **Reuse the scratch region.** The drag-race "faithful" rule forces a *fresh
   flags allocation every pass*, but **internal execution state is exempt** — it
   is not the sieve array. Hoist `let scratch = Memory::os_acquire(64)` out of the
   hot pass into `spawn()` and thread it in as `run_pass(scratch)`, killing the
   `mmap`/`munmap` pair (two syscalls) per iteration.
2. **Hoist constant handles (LICM by hand).** The strike/scan loops recompute
   fixed offsets — `Memory::handle_at::<Int>(scratch, 8)` and friends — every
   iteration. Compute each handle **once** into a local above the `while<N>` and
   read the local inside. Cranelift does not hoist these for you; the source must.
3. **Unroll the strike loop.** Clear 4 or 8 multiples per iteration by hand. Fewer
   back-edges → fewer bound-guard counter+compare+branches (see ratchet #4) and
   more instruction-level parallelism. The bound stays declared; unrolling is a
   body rewrite, not an unbounded loop.

These stack, and each is measured on the same passes/5 s harness (ratchet #1) —
land each with its recorded number before touching the compiler.

## Phase 2 — compiler & language (the ratchet order, `primes/README.md` §§60–90)

To reach the fastest C++/Rust/Zig mid-field the compiler must grow
hardware-sympathetic operations. Each is a deliberate floor leaf or lowering,
ratcheted with its number.

1. **Passes/5 s harness** — the tracked number, so every step is *measured* (the
   Dave's-Garage drag-race line: `cklang;<passes>;<seconds>;1;…`).
2. **Bit-ops slice** — one bit per flag instead of one byte → ~1/8 the memory
   traffic, keeping the whole 1,000,000 sieve resident in L1. The prerequisite for
   the word-level and popcount steps. Needs the bit-op machine leaves
   (`and`/`or`/`shl`/`shr`).
3. **Branchless counting primitives** — the `match flag == 0` / `if` in the hot
   path mispredicts and stalls the pipeline. Give the surface a way to coerce a
   `Bool` to an `Int` (or compute over the flag word directly) so an increment is
   arithmetic, not conditional (`inc = 1 - flag`). Removes the data-dependent
   branch from the count.
4. **Guard elision by proof** — when a `while<N>` / `for` trip-count is statically
   ≤ its bound, drop the runtime bound guard (the MA1.2b `for`-range precedent).
   Removes the per-iteration counter+compare+branch from the hot loop (and
   compounds with Phase 1 #3's unroll).
5. **Word-level (`U64`) memory access** — load/store a full 64-bit word (64 odd
   numbers) in one op instead of byte-at-a-time, for both the strike stride and
   the count scan. Needs the word-width `Memory` leaf beside the byte one.
6. **`popcount` intrinsic** — once a word loads at once, a hardware population
   count (→ `POPCNT`/`VCNT`) counts 64 flags in one instruction, making the count
   phase near-instantaneous. One machine-op floor leaf.
7. **Per-core parallel sieve** — one actor per segment, share-nothing (the
   language's native shape), once the scheduler runs per-core. Composes 2–6.

Honest expectation: near-term competitive mid-field; the distinctive near-term win
is smallest-binary / fastest-startup. The ~20× target is the product of Phase 1
plus ratchets (2)–(7).

## Gate / done-when

A measured passes/5 s number ≈ **20×** the current baseline, gated by the harness
in `tests/corpus/primes` (or `primes_actor` for the meta-observed runtime). Each
Phase 1 edit and Phase 2 ratchet lands with its number recorded.

## Sources

`tests/corpus/primes/README.md` · `tests/corpus/primes_actor` ·
`tests/corpus/primes_actor_garage`.

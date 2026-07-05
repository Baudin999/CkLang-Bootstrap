# primes — the sieve stone, and the road to the drag race

## What this is

The sieve of Eratosthenes as a 100% CkLang corpus stone: `Main.ck` sieves to
1,000,000 through the `Memory` floor and proves the result by an exact-value
chain (`count == 78498` plus four marked/unmarked spot checks — see the
header comment). Long-term it seeds an entry in Dave Plummer's Primes drag
race (the `PlummersSoftwareLLC/Primes` repo), where the scored metric is
**passes per 5 seconds** — how many complete sieves of the 1,000,000 range a solution runs
in a 5-second window.

Everything in the linked ELF is compiled CkLang except the one seam every
CkLang binary shares: the ~9-instruction `_start`/`ck_syscall` hand-asm
(`stdlib.md`'s freestanding floor). No libc, no runtime library — `nm -u` is
empty and the binary is a ~KB-scale freestanding static ELF.

## Today's deliberate constraints

Each of these is a landed or locked design fact, not an accident — observed
directly while building the stone:

- **Byte-per-flag over an `os_acquire` region.** No bit ops lower yet, so
  each flag is one `::<U8>` byte (`os_acquire` zero-fills; the number IS its
  index across a 1,000,001-byte region) — 8x the memory traffic of a
  bit-packed sieve.
- **`while<N>`'s bound guard is ENFORCED at runtime** (bounded-everything is
  a lock, not a to-do): every hot-loop iteration pays the desugared counter
  increment + `i < N` compare + branch on top of the loop's own condition.
  The stone's bounds are the loops' exact arithmetic (999 factor passes,
  499,999 worst-case strike passes at f = 2, 999,999 count passes).
- **No integer `/` or `%`.** The sieve needs neither (the factor walk stops
  at `f * f < 1000001`; strikes advance by `j + f`) — but the drag-race
  OUTPUT contract does: printing `passes;duration;…` needs an itoa, which
  will be subtraction-based until `/` lowers.
- **Single core.** The cooperative scheduler is single-threaded bootstrap;
  there is no way to spend more than one core today.
- **Cranelift emits mechanically** — no unrolling, no vectorization, BY
  DESIGN (the boring-replaceable-backend lock; there is no as-if optimizer).

**Measured baseline (2026-07-05, the gate's figures):** binary 9,560 bytes;
one full sieve pass at 1,000,000 ≈ 4.9 ms inside the Alpine container
(200 back-to-back process spawns in 0.97 s wall, 0.89 s user — so ≈ 1,000
passes per 5 seconds even paying a full exec + mmap per pass); the
`ckc run` container round-trip is ~35–39 ms, dominated by `docker exec`
overhead, via `ck_driver/tests/primes_run.rs`.

## The roadmap, in ratchet order

Each step is a measurable slice; none may weaken a lock.

- **(a) Measure first.** A passes-per-5-seconds harness variant (re-sieve in
  a loop, count completed passes) → THE tracked number every later step must
  move. Until it exists, per-step claims are guesses.
- **(b) Bit-ops slice.** Shifts/AND/OR as machine-op-tier `= intrinsic`
  leaves (the `U8`/`size_of` precedent — each a single Cranelift
  instruction, no new inference) → bit-packed flags, 1/8th the memory
  traffic and the drag race's `bits=1` category.
- **(c) Guard elision BY PROOF.** When the compiler statically proves a
  loop's trip count ≤ its declared bound, the runtime guard is redundant and
  elidable — the `for`-literal-range precedent (MA1.2b: statically bounded,
  NO runtime guard). A proof, never a switch-off: the bound stays declared
  and enforced-by-construction.
- **(d) Wider strides.** `U64` block operations where the algorithm allows
  (bulk clears, word-at-a-time scans) — the machine-op width family the
  `U8` slice opened.
- **(e) Parallel sieve** when scheduler-per-core lands (the stated horizon
  goal): one actor per segment, share-nothing — the language's native shape
  for this workload.
- **(f) If ever needed:** a thicker optimizing second backend as another
  Floor-core consumer (the same architectural door as the CUDA emitter) —
  Cranelift itself stays boring.

The honest expectation: near-term competitive mid-field among compiled
languages; the top of the overall board is hand-tuned C++/Zig/asm and is a
long game. The immediate distinctive win is different — the smallest binary
and fastest startup in the repo (a ~KB-scale freestanding static ELF):
unscored by the drag race, but the language's thesis made visible.

## Drag-race entry checklist (future work)

- The output contract: `label;passes;duration;threads` on stdout plus
  `algorithm=base,faithful=yes|no,bits=N` tags — needs an itoa
  (subtraction-based until `/` lowers) and a float-formatted duration.
- A Dockerfile shipping `ckc` (their harness builds and runs each solution
  in its own container).
- The faithfulness-category call: byte flags = `bits=8`; bit-packed (step b)
  moves to `bits=1`.

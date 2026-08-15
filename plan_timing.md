# plan_timing.md — the self-hosted compiler's timing ledger

One entry per vertical slice, appended when the slice lands. Every number is
measured, never estimated (Law 3): the protocol below IS the claim, and an
entry without its protocol output is deleted. The ledger exists to watch the
curve as the language widens — the budget is **< 1 ms per compile** at full
language width, held by layout (plex packing), not by CPU.

## Protocol

```
# build the compiler once (Rust bootstrap, in-container link):
ckc --container ck-test --work timing run src/cklang/compiler --stdlib src/cklang/stdlib
# then time the freestanding binary directly on the host:
cd /tmp/ck-work/timing
rm -f a.out          # the container run left a root-owned a.out; without this
                     # every timed run exits 61 (output unwritable), silently
                     # skipping the write — the loop must be the FULL job
./compiler; test $? -eq 0 || echo "REFUSED — the timing below would be a lie"
t0=$(date +%s%N); for i in $(seq 1 1000); do ./compiler; done; t1=$(date +%s%N)
echo "$(( (t1-t0)/1000 )) ns/compile"   # (t1-t0)/1000 runs /1000 → ns; /1e6 → ms
./a.out; echo $?                        # the output must still run (Law 3)
```

Each run is the FULL job: process start → plex `mmap` → open+read `input.ck`
→ lex → recognize/parse → emit → write `a.out` → exit. No hot loops, no
warm process reuse — cold every time, the way a build tool is actually hit.
Machine: i9-14900KS, one core, sequential (§5: no synthetic load, no
contention runs).

## Ledger

| date | rev | slice (pipeline width) | workload | binary | plex | per-compile | output verified |
|---|---|---|---|---|---|---|---|
| 2026-08-15 | 282ad28c | lex (full vocabulary) → recognize (one shape: `mod Main`/`fn main() -> Int { 0..=255 }`) → emit fixed 132-byte ELF64 | 33 B source | 25 648 B | 66 048 B (src 64 KiB + ELF 512 B) | **~185 µs** (183–188 µs over 2×1000 runs) | a.out exits 42 ✓ |
| 2026-08-15 | 052707ca | + const declarations (`const N: Int\|u8 = lit;`, three tail forms, exact type/tail pairing); Elf.ck numbers derived as `const`s | 47 B source (const shape) | 26 024 B | 66 048 B (unchanged) | **~184 µs** (1000 runs) — const fold cost: zero | Int-const → 42 ✓ · u8-const `(E)::Int` → 7 ✓ |
| 2026-08-15 | 1bca763e | + expressions (`+ - * / %`, one op per level — E0146), multi-consts with forward refs, fn decls with params, `let` bindings, calls; the whole program folds to one number; fourteen-law err table | 143 B source (const + fn + let + call + u8 widening) | 54 752 B | 66 048 B (unchanged) | **~237 µs** (1000 runs); the 57 B const shape: **~197 µs** — width cost vs the 184 µs baseline: +13 µs comparable-shape, +53 µs full-width | target program → 64 ✓ · const shape → 42 ✓ |

## Reading the entry

- 2026-08-15: ~185 µs is dominated by fixed cost (process start, one mmap,
  two file round-trips); the compile work on a 33 B input is noise. This
  number is the FLOOR of the runtime model — what being a CkLang program
  costs before any real work — not evidence about compile speed at scale.
  ~5 400 compiles/s sequential, one core.
- 2026-08-15 (1bca763e): the evaluator vertical added its width at a flat
  plex (66 048 B, zero new reservation — everything folds in frames), so
  the +53 µs over the floor is walking, not cache misses: three passes
  over the declarations plus the source-as-symbol-table strategy, which
  re-lexes the const/fn section once per name reference. That re-scan is
  linear in references × declarations, bounded today by the 8/8/4/4
  envelopes. It is the term to watch when the envelopes widen: the day
  the curve bends is the day lookup needs a layout answer (a scan the
  plex packs tighter), never a table (Law 1). Protocol fix landed in the
  same slice: the loop now removes the container's root-owned a.out
  first — before this, every timed run exited 61 and skipped the write,
  so earlier rows understate the write cost by one 132-byte file write.

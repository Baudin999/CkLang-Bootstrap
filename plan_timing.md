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

## Reading the entry

- 2026-08-15: ~185 µs is dominated by fixed cost (process start, one mmap,
  two file round-trips); the compile work on a 33 B input is noise. This
  number is the FLOOR of the runtime model — what being a CkLang program
  costs before any real work — not evidence about compile speed at scale.
  ~5 400 compiles/s sequential, one core.

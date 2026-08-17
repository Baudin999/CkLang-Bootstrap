# timing/ — the self-hosted compiler's timing reports

One committed file per measurement: `timing/<stamp>-<rev>.md` — stamp
(`YYYYMMDD-HHMMSS`, the moment of the run) first so a plain `ls` reads
chronologically, rev second so every report still names the tree it
measured. Keying by rev alone had two faults: a short hash does not order,
and re-measuring one commit — a new bootstrap pin, a rebuilt machine, a
different core rotation — overwrote the earlier report instead of recording
a second observation of the same tree.

Written by `scripts/time-compile.sh` and never by hand. The script IS the protocol
(Law 3): in-container build, cold host runs of the freestanding compiler
pinned per core class (P and E, both, read from `/sys` SMT topology),
expected exit parsed from each workload's `// exit: N` header, every exit
code checked, output verified before and after each loop. Every assertion
is a refusal. A dirty `src/cklang` refuses: a report keyed by rev needs a
committed tree.

The budget is **< 1 ms per compile** at full language width, held by
layout (plex packing), not by CPU. The term to watch as envelopes widen:
the source-as-symbol-table re-scan, linear in references × declarations.

## Pre-script history (unpinned protocol — not comparable to reports)

These three rows predate the script: timed with an unpinned shell loop, so
the kernel's P/E scheduling choice is baked into each number (at `72a221e0`
the unpinned ~237 µs split into ~159 µs P-core / ~277 µs E-core once
pinned). Kept as history, superseded by `timing/<stamp>-<rev>.md` reports.

| date | rev | slice (pipeline width) | workload | binary | plex | per-compile | output verified |
|---|---|---|---|---|---|---|---|
| 2026-08-15 | 282ad28c | lex (full vocabulary) → recognize (one shape: `mod Main`/`fn main() -> Int { 0..=255 }`) → emit fixed 132-byte ELF64 | 33 B source | 25 648 B | 66 048 B (src 64 KiB + ELF 512 B) | ~185 µs (183–188 µs over 2×1000 runs) | a.out exits 42 ✓ |
| 2026-08-15 | 052707ca | + const declarations (`const N: Int\|u8 = lit;`, three tail forms, exact type/tail pairing); Elf.ck numbers derived as `const`s | 47 B source (const shape) | 26 024 B | 66 048 B (unchanged) | ~184 µs (1000 runs) — const fold cost: zero | Int-const → 42 ✓ · u8-const `(E)::Int` → 7 ✓ |
| 2026-08-15 | 1bca763e | + expressions (`+ - * / %`, one op per level — E0146), multi-consts with forward refs, fn decls with params, `let` bindings, calls; the whole program folds to one number; fourteen-law err table | 143 B source (const + fn + let + call + u8 widening) | 54 752 B | 66 048 B (unchanged) | ~237 µs (1000 runs); the 57 B const shape: ~197 µs | target program → 64 ✓ · const shape → 42 ✓ |

Protocol notes that still hold, learned the hard way: the loop must remove
the container's root-owned `a.out` first and assert the first compile's
exit — before that fix every timed run exited 61 and silently skipped the
write, so the two oldest rows understate the write cost by one 132-byte
file write.

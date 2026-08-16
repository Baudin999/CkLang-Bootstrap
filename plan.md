# plan.md — the pivot: recognizer → compiler (owner review, 2026-08-16)

Ground: a three-agent static audit of `/src/cklang` (2026-08-16, source
reading only, file:line evidence). Verdict: the back half is a real
compiler — Lower's interval proofs and branch refinement, the Σ-offset
layout law, the check/count/write three-mode walk, the 1:1 IR↔encoder
seam with Law-6 STEPs at the leaf, real ELF64, the 60/60 byte-identity
oracle. The front half is not: no parser, no AST (`Recognize` validates
shapes and returns byte positions), the one expression grammar spelled
THREE times (`skip_*` 28 fns, `eval_*` 25, `gen_*` 33 — Law 2), types a
13-entry integer roster matched by string-comparing spellings
(`Table.ck:32-63`), all bounds funneling into 17 hand-picked roots sized
to the demo corpus (`Grammar.ckx:297` admits it: "2.1 × the longest
identifier the corpus spells"). The self-host compiles 0% of its own
source; `Main.ck`'s `main()` has 5 lets against `MAX_LETS = 4`.

The pivot: stop adding features to three walks. Delete the demo parts,
build the tree once, move the proven laws onto it, then grow the grammar
toward `ckc.ck`'s own source. Order is dependency. Every part lands with
its cells and the full gate; corpus byte-identity is the proof wherever a
part claims "pure refactor".

**Kept unchanged:** `Lexer.ck` (complete for the whole language),
`Token`, `Emit`, `Elf`'s input path, `Ir`, Lower's interval algebra and
layout laws, `Table`'s uniqueness semantics, the corpus oracle.

---

## P1 — guard the lexer's terminal scans (Law-4 bill, immediate)

`Lexer.ck:71,75,79,85`: `rec<128/32/256/512>` scans whose guard is
`i < len`, not the declared width — a 129-char identifier silently
overruns its frame reservation (declared ≠ provable, the losing
direction). Fix: each scan counts and refuses at its width with a
distinct error code through `Main.ck`'s exit table. Four cells, both
sides (widest-accepted passes, one-past refuses). Independent of
everything below; lands first.

## P2 — delete the pure path

`Recognize::recognize` → one folded `Int` → `Elf::emit_exit_elf`'s
132-byte template carries 47 of 60 corpus rows. A compiler has no
"fold the program to one number" mode; its existence forces the ~2,200
LOC `eval_*` duplicate of Lower's walk (Law 2). `Gen.ck:346-364` already
proves the real path handles a folded tail. Delete the pure path, the
template, and every `eval_*` member the deletion strands (the folding
that `const` initializers and dead-branch elision genuinely need stays —
it becomes the const-eval visitor in P6). All 60 corpus rows ride the
input path; images may change bytes ONCE here, then the oracle re-pins.

## P3 — Gen stops re-walking: every size the IR states is read, never re-derived (owner, 2026-08-16) — LANDED `7148ea22`; residue: `measure_fn`'s text half rides handoff bill 1 (P9's prerequisite)

The IR is live and carries its own truth — per-row `size_of`, Σ-bytes
and Σ-steps as header words. A count walk that re-derives a number the
stream states is a second spelling of it: Law 2, not an optimization
note. `Gen::build_lay` (`Gen.ck:159-166`) runs a whole-program check
walk (`is_emitted`) plus a full count walk (`measure_fn`) per row —
eight times; `gen_if_at` (`Lower.ck:1221-1238`) re-walks each arm in
count mode to size its jump. Fix: lower each fn ONCE into the stream;
layout addresses are Σs over the rows the lowering actually produced; a
jump's displacement is the Σ `size_of` of its arm's rows, read from the
stream (a reserved row completed before flush is lawful — the IR is the
construction medium; flush stays decision-free). `is_emitted`,
`measure_fn`, and the count-mode arm re-walk die. Count mode survives
only where a decision must precede row production; the part's audit is
that nothing size-shaped is derived by walking source once rows exist.
Needs nothing from P4/P5. Proof: pure refactor — corpus byte-identity
60/60, cells at the same count.

## P4 — bootstrap door: index into a list of records (Rust, Law-5 licensed)

The one probed blocker (2026-08-16): the bootstrap does not lower an
index into a `List<RecordT, N>`, so `Ir` rides a manual-stride Region
and `Table` is a 20-field record. The door cell exists in refusing form;
this slice flips it green. This is the same lowering door D1 opened for
scalars, widened to record elements. Nothing in `/src/cklang` grows
until this lands — it is what makes P5 mechanical instead of another
hand-unrolling.

## P5 — D1 buffers replace the nine hand-unrolled shapes

`Table { e0…e19 }`, `GSlots { s0…s7 }`, `Lay` (8 rows), `Fields`,
`Params`, `GArgs`, `Lit`, plus ~40 if-chain accessors and
`Gen::build_lay`'s eight literal `lay_row` calls become `List<Entry, N>`
element access. Semantics unchanged — uniqueness law, linear scan
(D3(a)), same cells. Proof: corpus byte-identity 60/60 before/after.
Also paid here: `Gen.ck:95`'s bare `20` reads `Table::MAX_ROWS`;
`Ir`'s Region stride becomes real element access.

## P6 — the parser: parse once into the node arena

The load-bearing part. A parse pass producing a node arena — handles +
spans, never inline recursion (the ruled AST shape), a D1 buffer of node
records sized by the Law-1 Σ over per-production counts × the source
envelope. `Recognize.ck` dies; the three parallel walks become ONE tree
and three visitors: check, count, write survive as Lower's modes reading
nodes instead of re-lexing bytes; const-eval is the fourth visitor. This
also deletes the remaining whole-program re-walks P3 left (`fn_index_from`
per call site, `fn_ref` re-parsing params per lookup, the check walk
re-walking callee bodies per call site under `MAX_CALL`). The expression
grammar becomes the designed one — ordered choice, Pratt tails — so
`2 + 3 + 4` stops being a compile error. Proof: corpus byte-identity on
everything the old subset accepted, plus new chain/associativity cells.

## P7 — types become rows, not spellings

The type of a thing is a table-row reference, not an `Int` from a
string-compare roster. Field types consult the table: any scalar leaf or
record row (today `field_is_int` is `span_is(src, …, "Int")`,
`Eval.ck:1213` — ten of thirteen scalars cannot be a field). Sub-word
field widths enter the Σ-offset law (`rec_words`' 64-bit-only wall,
`Lower.ck:155-162`, falls). The per-code carve-outs die: `ref_ok`'s
`code != 1` / `code != 12` arms (`Eval.ck:1607-1611`, `Lower.ck:912`)
become one width/signedness law — no type has its own gate. Bool/Char
consts stop being declaration-only dead ends. Scalar widths are READ
from the seeded rows, retiring `Table.ck:76-82`'s confessed restatement.

## P8 — calls resolve through the table, never by spelling

`Floor::mmap/munmap/read_bytes`, `Bytes::at`, and the four-word `Region`
template are recognized by comparing source bytes against literal names
(`Gen.ck:34-61`, `Lower.ck:531,845,894`) — the §2 STOP tell, a codegen
match on a stdlib name, until now unlisted as a bill. Fix: Floor leaves
and stdlib fns register as table rows carrying signatures; call sites
resolve like any name; hardcoded return ranges (`[-4095,len]` at
`Lower.ck:874`, `[0,255]` at `Lower.ck:947`) move into the rows.

## P9 — every root computed: the Σ-law replaces the ratios

`C_TEXT = 15` and `C_INSTR = 3` are empirical per-source-byte ratios,
protected by no check, and safe today ONLY because the demo caps make a
denser program unspellable — raising any cap without this part is silent
overrun into the adjacent plex field. Replace both with the composed Σ
the envelopes already determine (T14's named fix: Σ over MAX_FNS bodies
of bounded link costs); their landing deletes both consts. Also paid
here: `ELF_SCRATCH`'s "round envelope over 983,239" becomes the computed
number (§1 STOP tell); dead `MAX_TOKENS` is deleted or made to bind —
a bound that does not bound is prose (Law 3). Prerequisite: the
bootstrap const-fold reorder (handoff bills 1–2: `while<N>`/`rec<N>` and
const-init casts read module consts), so every envelope is spelled once.

## P10 — raise the roots to the self-host target, then grow the grammar

Only after P6 (one tree) and P9 (Σ, not ratios) do the 17 roots move —
and they move to the envelope `ckc.ck`'s own source needs, measured from
the tree, not guessed: today's numbers land near `MAX_FNS ≈ 256` (Eval
declares 245), records ≈ 16, fields ≈ 16, lets/params ≈ 16, source per
module ≥ 128 KB. Grammar growth is then ordered by what the compiler's
own smallest files need first: `Token.ckh` (data-unions, non-Int record
fields, cross-module `mod` + `.ckh`) → `Lexer.ck` (`match`, `while<N>`,
`String` byte access) → outward. Each construct is ONE visitor case on
the P6 tree, never three walks. `String` lands as the owner's 2026-08-16
formulation: `newtype String<n> = List<char, n>` with its traits — not
the current `type String = String<64>` alias (`stdlib/Types.ck:73`).

---

**Queued behind P10, unchanged in content:** floats (old plan §7 — 7a
IEEE first, the five-minute bootstrap probe decides its shape); data as
sugar over the record law (old §4) enters as an ordinary P10 growth step.

**Bills absorbed by this plan** (no separate register): lexer scan
guards → P1; `eval_*` duplication + pure path → P2/P6; size re-derivation
beside a live IR (`build_lay`/`is_emitted`/`measure_fn`, count-mode jump
sizing) → P3; hand-unrolled shapes + bare `20` → P5; string-compare
types + per-code carve-outs + width restatement → P7; stdlib-name
codegen match + hardcoded return ranges → P8; ratio envelopes +
`ELF_SCRATCH` + dead `MAX_TOKENS` + handoff bills 1–2 → P9;
`Emit::setcc_op`'s `else { 0 }` fallback (handoff bill 3) → P7's
total-leaf comparison code, landing with it.

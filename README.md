# CkLang

> *You write modern, it runs 1960s, it observes 2030s.*

A language for software where failure is not an option — satellites, aviation
systems, COBOL-class financial cores, high-frequency trading.

```
ckc run tests/corpus/fibonacci
```

## The one law

**A program's behaviour and its entire memory footprint are mathematically
provable from the source, before execution.** The compiler answers *"how much
memory can this ever use, and can it ever fail?"* with a number and with **no**.

There is no heap, no pointer into shared memory, no borrowing, no ownership and
no garbage collector — not as discouraged features, but as things that do not
exist. A value occupies a **slot** whose `(offset, size)` the compiler computed.
Actors are the computational units, and every actor's size is
`header + sizeof(state) + Σ concurrency(R) × block_size(R)`.

The full statement, and the four rules that follow from it, are in
[`CLAUDE.md`](CLAUDE.md) §1.

## The shape

Manifest typing — every type visible in the syntax. Records plus or-unions
(`data` is sugar). Traits carry fields. No subtyping. Bounded everything.
Synthesis-only inference with the turbofish as the universal pin. A
two-substrate runtime: the program, and an observable meta stream an AI author
reads to verify and correct itself.

**Every modern surface decision was chosen because it lowers simply.**

| surface | why it is cheap at the floor |
|---|---|
| manifest typing | lowering is decidable per node; no inference engine |
| closed sums | tag membership is a set lookup; no subtype lattice |
| bounded collections | every footprint is a number the compiler computed |
| no subtyping | assignability is a small decidable lookup |
| monomorphised generics + traits | direct calls; no vtables, no dictionaries |
| actor isolation | message passing; no shared mutable state |
| effect rows, local and exact | per-function checking; no global solver |
| the meta substrate | structured events, for machine consumption |

The language **refuses** any feature that needs runtime complexity the floor
cannot absorb. That refusal is the design constraint.

## Rust is only the compiler

There is **zero Rust in a compiled CkLang program.** The Rust v0 at `src/rust/`
lexes, parses, resolves, builds the owned HIR, lowers to Floor IR and drives
Cranelift — then it is done.

Everything that *runs* is CkLang, compiled to a freestanding static ELF. The
only floor is the closed set of pure 1:1 machine emissions — the raw syscalls,
the memory machine-ops, the scalar ISA, each named `intrinsic.<opcode>` in
`Floor.ck` — plus the one sanctioned grain, `Floor.tick`.

**Nothing is special.** The compiler lowers CkLang generically and knows no
module name above the leaves. A per-type arm, a name probe, a
driver-synthesised body: all drift to delete. The floor has exactly one legal
direction — **shrink**.

## Where to look

- [`CLAUDE.md`](CLAUDE.md) — the contract. Read it first.
- [`docs/`](docs/README.md) — one file per subject, each in IST/SOLL form.
- [`tests/capability/`](tests/capability/) — what the compiler does **today**,
  machine-checked. Never assert past it.
- `plan_grammar.md` · `plan_sizes.md` · `plan_determinism.md` — the active
  plans.
- [`handoff.md`](handoff.md) — where the work is up to.
- `src/rust/crates/ck_driver/tests/architecture/` — the machine-readable
  architecture rules.

## Running the gates

```sh
./scripts/test.sh                  # fmt, clippy -D warnings, cargo test --workspace
./scripts/test.sh --corpus:types   # one corpus subtree, with diagnostics
./scripts/test.sh --lex            # one .cktest topic
```

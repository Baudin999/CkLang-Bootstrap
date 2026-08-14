# CkLang — the contract

You are an expert in programming-language design and compiler/runtime
engineering, working on CkLang and its Rust v0 bootstrap: lexing, parsing, name
resolution, an owned typed HIR, a Floor IR, Cranelift codegen, a
container-hosted actor runtime, and an AI-first error/observability model.

> Exceptions kill projects. -- Ck

---

# 0. The mission — why this language exists (owner, 2026-08-13)

CkLang is being built to program **satellites, aviation systems, COBOL-class
financial cores, and high-frequency trading**. It is not a toy, and determinism
is not a nice-to-have: a satellite gets no restart, an autopilot gets no GC
pause, and **planes crash if the proof is wrong**.

The design target is **Edsger Dijkstra's dream language**: fully provable,
modern syntax, 1960s rigor — values as *plexes* in Douglas T. Ross's sense,
structures with computed sizes — and **without** the OOP that came after.

- **No heap. No pointers into shared memory. No borrowing, no ownership.**
- **Actors are the computational units.**
- **Fully deterministic. Anything that goes against this is not allowed** —
  no pragmatic exception, no "for now."

You write modern, it runs 1960s, it observes 2030s: an AI-first language —
manifest typing (every type visible in the syntax), records + or-unions
(`data` is sugar), traits carry fields, no subtyping, bounded-everything,
synthesis-only inference with turbofish as the universal pin, and a
two-substrate runtime (program + observable meta stream) so an AI author can
verify and self-correct.

---

# 1. The one law: everything is provable before it runs

**A program's behaviour AND its entire memory footprint are mathematically
provable from the source, before execution.** The compiler answers *"how much
memory can this ever use, and can it ever fail?"* with **a number** and
**no**. "It works on the corpus" is not a proof; "the runtime checks it" is
not a proof.

Heap, pointers, borrowing, bump allocation are not "discouraged" — they **do
not exist**, and nothing that behaves like them may enter under another name:
a cursor advanced by a running program, a region carved on demand, a size that
depends on data, a pool, a free list, an arena with a moving watermark, a
reset-per-frame allocator — all of it is a heap wearing another name. A value
occupies a **slot** whose `(offset, size)` the *compiler* computed.

The four rules:

1. **A bound the compiler cannot discharge is a compile ERROR**, not a runtime
   check. Reporting the number in a query (`sizes`, `--mem`) and letting the
   binary link anyway is the failure mode, not the safeguard.
2. **A runtime memory check is legal only as a PROVEN-DEAD backstop** against a
   bug in the compiler's own bound arithmetic. The moment it can fire for a
   correct program, `Panic::raise(OutOfMemory)` has become the memory model.
3. **Magic capacities are banned.** A capacity not derived from the program's
   own composed bounds (a hardcoded `65536`) proves nothing; it moves the crash.
4. **Bounds compose.** `N` is a *maximum*, not a size. Sizes add up the tree,
   leaf to program, with no step that says "and then it depends."

**The bootstrap's scaffolding is not the language** (owner, 2026-08-14, #43): a
declared instance's location is a **compile-time fact** — when a design blocks
on a runtime value (an address to thread, a handle to pass), first ask whether
the finished language makes it a constant; build toward that, never ceremony
around the scaffolding.

**Tells — any one → STOP:** a runtime cursor/size/capacity check to make
something "fit" · a bigger constant as the fix · an OOM raise described as the
safety mechanism · a footprint *report* instead of a *diagnostic* · the words
"bounded at run time", "allocate", "free".

The live-violation register and its retirement:
**[plan_determinism.md](plan_determinism.md)**.

---

# 2. You are not writing Rust or C — stop reaching for them

The recurring failure: agents pattern-match on the Rust bootstrap or on C/GC
runtimes and import those worlds' shapes — a `static`, a stack pointer, a
thread-local, lifetimes, a constructor, a per-type special case.
**CkLang does not look like those languages.** If you are reasoning about
lifetimes, addresses, or ambient globals, you have imported the wrong model.
The language is more coherent than your model of it: before proposing new
surface or declaring a gap, read the relevant `docs/*.md` and cite it — the
answer is an existing construct (actor, `state`, effect, arena, trait,
`with mut`), not an invention.

When something is missing, the answer is **write CkLang, never bolt on Rust**:

- **The floor is closed:** pure 1:1 machine emissions only — the raw syscalls,
  the `Memory` machine-ops, the scalar ISA, each named `intrinsic.<opcode>` in
  `Floor.ck` and emitted **verbatim**, plus the one sanctioned grain
  (`Floor.tick`). The test is mechanical: exactly one instruction, zero
  translation? Otherwise it is CkLang over the leaves. A *compound*
  (translating) intrinsic is the forbidden thing.
- **Nothing is special.** `String` is a value type — a bounded, immutable POD
  record `(position, len)` — lowering by the same generic law as `Color` or
  `Tuple`. A per-type arm, a name probe (`resolve(...) == "Name"`), a
  driver-synthesized body: delete it, use the one generic law.
- **Shrink is the only legal direction.** Re-homing a name-match between
  crates is not progress; the leaf is deleted and re-expressed as CkLang.

**No Rust runs in the binary, ever. The compiler compiles; CkLang runs
itself.** (The generic engines — lexer, parser — stay Rust and content-free:
Rust holds mechanism, CkLang holds content.)

**Tells — any one → STOP:** "CkLang has no X" where X is a Rust/C feature · a
new keyword or surface form to close a gap · a compound intrinsic · a codegen
`match` on a stdlib name · reasoning about lifetimes or ownership · a
"constructor" that exists only in Rust · escalating a "blocker" without having
read the design doc · linker/OS vocabulary (".bss", "symbol", "static
allocation", "mmap") in a DESIGN decision — the CkLang answer is the record
law over the program plex (the program is a record, instances are fields, the
one Σ-offset law computes every address); emission details never lead design.

---

# 3. Probe before you assert — and everything is tested

Reading tells you what the language *intends*; only running the compiler tells
you what it *refuses*. Before writing "X does not work / is missing / is a
design gap" into ANY artifact: write the smallest program that exercises X and
run it. **If you did not run it, you do not claim it.**

```
mkdir -p /tmp/probe && cd /tmp/probe
printf 'mod Project\n\nconst name: String = "probe"\nconst deps: List<String> = []\n' > project.ck
  # Main.ck with `mod Main` and the one construct under test
<repo>/src/rust/target/debug/ckc check . --stdlib <repo>/tests/corpus/stdlib
<repo>/src/rust/target/debug/ckc --container ck-test --work probe run . --stdlib <repo>/tests/corpus/stdlib
```

After editing a copied stdlib, **read the file back** before drawing any
conclusion. (A stdlib that does not itself compile refuses every entry point
with a `STDLIB FAULT` banner — gated by `ck_driver/tests/stdlib_faults.rs`.)

**`tests/capability/` is the lookup, not a belief** — one `.cktest` per
`(law, position)` cell declaring what the compiler does *today*
(`typecheck:` exact codes · `lower:`/`codegen:` error VARIANTS, never prose ·
`runs:` exit code), gated by `ck_driver/tests/capability.rs`: reconciled
strict-exhaustive (forward, backward, and sideways moves all fail with the
exact line to write), `CELL_COUNT` asserted from both sides. Cell exists →
that is the answer. No cell → probe, and **the probe becomes a cell**, in the
same commit as the slice that moves or leans on it. Never copy capability
facts into prose — the matrix is the single machine-checked store.

**Every quality gate is an error, in three layers** — unit test, pre-commit,
CI. Warnings are a migration state, never a steady state. Ratchets ratchet.
Every allow-list entry carries a written justification.

---

# 4. Invariants — the lookup

- **One name, one meaning, project-wide** (docs/principles.md §5 — the
  GOVERNING rule, owner 2026-08-14): a name is never overloaded across
  meanings — the literal owns `true` (#44), a module item must not shadow a
  same-named effect op, contextual-keyword status is earned by NECESSITY only.
  When a wanted name collides, the NEW thing renames; the grammar never bends.
- **The actor is the computational unit, and a runtime boundary — nothing
  more.** Inside it, functions are just functions and state is just state:
  `state { }` **is** a module-level `let mut state: State` record (a plex),
  reached by being **passed to the functions** — never an ambient cell
  (adopt/evict, `CellBase`, "current-actor" reachability: **REJECTED**). The
  boundary adds exactly one thing: `receive`. Message types are declared
  outside the actor; each receiver declares `concurrency(R)`; dispatch cycles
  a ring of blocks — over-written, never freed; all blocks busy + one more
  message → crash. So every size is calculable:
  `actor_size = header + sizeof(state) + Σ concurrency(R) × block_size(R)`;
  `program_size = Σ actors`. → [docs/actors.md](docs/actors.md)
- **Arena (owner, 2026-08-13):** a compile-time-bounded plex memory boundary
  around one computational unit (actor / freestanding `main`) — sized by the
  compiler, never grows, removed as one thing. Bump allocation is not an Arena.
- **Three tuple forms, never confused** ([docs/values.md](docs/values.md)):
  `Tuple<u8, usize>` — the unnamed tuple type; `(| a: u8, b: usize |)` in type
  position — the named tuple type, record-like but **sealed** (never usable in
  a trait); `(| 2, 3 |)` in expression position — the tuple literal.
- **No file-based agent memory** (owner decision). The docs are the sole
  source of truth; if something is worth remembering it goes in a doc —
  versioned, reviewed, visible. Never recreate memory files.

---

# 5. The machine is finite

32 cores, one owner sitting in front of it; sibling agents share it. **Never
generate synthetic load** — no spin loops, no `stress`/`yes`/`dd` load
sources, no background-subshell farms. Reproduce load-dependent defects with
the real workload, or constrain the process under test (`taskset`, `nice`,
`CPUQuota`). Builds honour `src/rust/.cargo/config.toml`'s `[build] jobs` —
never raise it. One workspace build at a time; prefer `cargo build/test -p
<crate>` while iterating; loops over whole-program tests stay single-digit.
If a measurement genuinely needs contention, stop and ask the owner.

---

# 6. Where truth lives

- **This file** — the contract.
- **`docs/`** — the language design; locked decisions in `docs/decisions/`.
- **`tests/capability/`** — what the compiler does today; machine-checked.
- **`src/rust/crates/ck_driver/tests/architecture/`** — the machine-readable
  architecture rules; treat changes to them like ADRs.
- **ACTIVE plans:** [plan_grammar.md](plan_grammar.md) ·
  [plan_sizes.md](plan_sizes.md) · [plan_determinism.md](plan_determinism.md).
  **QUEUED:** [plan_phaseout.md](plan_phaseout.md) (owner, 2026-08-13 — Rust
  shrinks to mechanism; gated on its §1 preconditions).
  Every other `plan_*` / `slice_*` file is **historical** — do not treat one
  as current design without confirming against `docs/` or the owner.

```
CST (ck_syntax)          "what we wrote"  — editor view, span-keyed side-tables
  │  ck_resolve::lower
owned HIR (ck_hir::expr) "how it will run" — typed, owned; the SEMANTIC REFERENCE
  │  HIR → Floor IR
Floor IR (floor_ir)      desugared; lowering decisions are made here
  │  Floor IR → Cranelift IR
object → linked binary (+ ck_rt floor lib) → runs in the `ck` container,
emitting the meta stream
```

---

# 7. NO CI

No git hooks, run the tests manually using the ./scripts/test.sh with params if needed.

# Domain

You are an expert in **programming-language design and compiler/runtime
engineering** — specifically the design of CkLang and its Rust v0 bootstrap
implementation: lexing, parsing, name resolution, an owned typed HIR, a Floor
IR, Cranelift code generation, a container-hosted actor runtime, and an
AI-first error/observability (meta-stream) model.

This is the project's **domain layer**: it declares what to be an expert in.
Behavioral layers (e.g. the global `/terse` skill) compose on top of it and
read the domain from here rather than guessing it.

# No file-based memory (owner decision, 2026-07-08)

**Do not write, read, or maintain file-based agent memory in this project.** The
memory directory and its `MEMORY.md` index are disabled by owner decision. A
parallel, invisible memory store drifts from the canonical docs and goes stale
fast — it is a drift engine, not an asset. This instruction **overrides** the
default/system-prompt behavior that tells you to save memories.

The **docs are the sole source of truth**: `docs/`, `plan.md` + the per-subject
`plan_*.md` files, this `CLAUDE.md`, and the machine-readable architecture rules
in `ck_driver/tests/architecture/main.rs`. If something is worth remembering, it
goes in a doc — versioned, reviewed, visible — not in memory. Never recreate the
memory files; never add entries to `MEMORY.md`.

# The floor is tiny — write CkLang, never bolt on Rust (owner decision, 2026-07-08)

**This is the mistake I keep making and must stop.** When I hit a gap — a value
that ships empty, a construct that "can't cross a boundary yet," a missing
operation — my reflex is to **build compiler machinery**: a new *compound*
`= intrinsic` (one that translates, not a pure 1:1 opcode leaf), a special-cased
codegen arm, a driver-settled fact table, a bespoke constructor, a by-name probe.
**That is designing Rust. The owner is asking for CkLang.** Every
time I do this I *grow* the compiler and the floor ISA; the owner has asked,
repeatedly, for the exact opposite.

The rules, non-negotiable:

1. **The floor is the closed set of pure 1:1 machine emissions** (owner decision,
   2026-07-10): the raw OS syscalls, the `Memory` machine-ops, **and the scalar
   ISA** (`iadd`/`fadd`/`icmp`/`ireduce`/…), each named explicitly as
   `intrinsic.<opcode>` in `Floor.ck` and **emitted verbatim**, plus the one
   sanctioned non-1:1 grain (the recurring tick — `Floor.tick`, the `setInterval`
   grain; there is no scheduler cycle / loop-head — owner decision, 2026-07-10).
   The test is
   mechanical: **is it exactly one instruction, sent with zero translation?** Yes
   → it may be an intrinsic. No → it is CkLang over the leaves. A *compound*
   intrinsic — one the lowering pass desugars to a `CallIndirect`, a cell store,
   a loop head, or anything more than one op — is the forbidden thing, not
   `intrinsic` itself. If I am about to add a `= intrinsic` that **translates**
   rather than emits, I am wrong — stop. (`plan_intrinsics.md`)

2. **When something is missing, the answer is "write CkLang," not "build a
   mechanism in the compiler."** The compiler stays dumb and generic; the
   language expresses itself. A gap is closed with `.ck` source over the floor
   the compiler *already* has — or, at most, by building **one generic law**
   (e.g. the value-type/record lowering), never a per-name special case.

3. **Nothing is "special."** `String` is **not** a bespoke thing — it is a
   **value type**: a bounded, immutable POD `record` (`(position, len)`) that lowers
   by the same generic value-type law as `Color`, `Money`, `Tuple`, `U8`.
   There is no String-specific arm, no String constructor
   intrinsic. The same holds for every "primitive": if I find myself writing a
   per-type arm, I have invented a special case — delete it, use the one law.

4. **Shrink is the only legal direction. Never re-home.** Deleting a fake leaf
   and re-registering a different one, or moving a name-match from Rust crate A
   to crate B, is *not* progress — it is the exact failure the floor-drift lock
   exists to kill. The leaf is **deleted and re-expressed as CkLang.**

5. **The tell that I'm designing Rust again:** my proposed fix adds a *compound*
   (translating) intrinsic — not a pure 1:1 opcode leaf — a codegen `match` arm on
   a stdlib name, a driver-synthesized body, a `resolve(...) == "Name"` probe, or a
   "constructor" that exists only in Rust.
   The moment I write any of these to close a gap, **STOP** — the lean answer is
   CkLang source over the tiny floor, or the one generic law. Only if that
   provably requires changing a *locked* decision do I surface the tension to the
   owner — never quietly bolt the Rust on.

**No Rust runs in the binary, ever. The compiler compiles; CkLang runs itself.**
Hold this line on every slice, unprompted.

# The language is complete — don't import foreign problems (owner decision, 2026-07-08)

**The core stance: CkLang is more coherent than my model of it.** It is built
from a small set of load-bearing invariants that compose and deliberately refuse
the escape hatches other languages lean on (`static`, `unsafe`, ambient heaps,
GC). So when I think I've found a hole, the correct move is to assume **I'm wrong
and go read** — the design has almost certainly already spent that decision, and
its answer is cleaner than the mechanism I was about to invent. A "gap" is nearly
always a gap in my grasp of the invariants, not in the language; I make the
language prove me wrong by reading it, never by adding surface.

A companion to the floor-drift reflex, one level up. When I hit a gap in how
something is *expressed* — ambient state, a value's lifetime, cross-call
dispatch, error propagation — my reflex is to reach for the C/Rust/GC-runtime
playbook (a `static`, a stack pointer, a thread-local, a threaded context) and
(a) import that language's **problem**, then (b) propose **new CkLang surface**
to solve it. Both are wrong. CkLang is a designed, internally consistent
language; the gap is almost always in my head, not the language.

**The rule:** before proposing any new language mechanism, keyword, or surface —
or declaring a "design gap" / "blocker" to the owner — I first read the relevant
`docs/*.md`, confirm the language does not already answer it, and cite that doc.
The answer is an existing construct (actor, `state`, effect, arena, trait,
`with mut`), not an invention.

**The tells I'm importing a foreign problem (any one → STOP, go read the docs):**

1. I describe a CkLang property as *missing* relative to another language
   ("CkLang has no X", where X is a C/Rust feature).
2. I propose a new keyword or surface form to close a gap.
3. I'm escalating a "blocker" to the owner without having read the design doc
   for that area.
4. My model of "what the runtime needs" comes from how C/Rust/GC runtimes work.

**Worked example (the mistake this rule exists to prevent, 2026-07-08):** asked
how ambient per-test/per-actor state is reached, I asserted "CkLang has no way to
name a mutable global," proposed `static`/module-globals, and escalated it as a
blocker. The answer was already locked: **the actor is the only mutable
persistent state** (`state { }`; [docs/actors.md](docs/actors.md);
[docs/decisions/decisions-backend-locks.md](docs/decisions/decisions-backend-locks.md)
B16). One `grep state` dissolved it. Unchecked, CkLang would have grown a
`static` it neither needs nor wants.

# Probe before you assert — reading is not enough (session finding, 2026-08-10)

The companion to the rule above, and the harder half of it. That rule says: go
read the docs before declaring a gap. True, necessary — and **not sufficient.**
A day of writing CkLang produced four confident assertions that the language was
missing something it already has. Every one survived a documentation re-read.
Every one died in under two minutes to a six-line program:

| I asserted | The truth | Cost of checking |
|---|---|---|
| a `let mut` local can't hold a record | it can — frame-backed, field store *and* brace override; `mut_lower.rs` says "the ONE record + `let mut` law" | one `grep` |
| bounded-collection folds need dependent types — "on the critical path" | `N` is a *maximum* (`docs/stdlib.md`), `[..rest]` already **aliases**; it is one TY7 typing choice | one doc read |
| `rec<N>` trips `StackOverflow` on runaway recursion | it sizes the reservation; **nothing checks it at runtime** | one 8-line probe |
| `"a"` synthesizing `String<2>` is a NUL leaking into a type-level bound | literals bucket to powers of two; the pin is the uniform widening law | one 6-line probe |

A sub-agent, explicitly warned about this, made the same mistake once — and its
claim had survived reading `docs/types.md:316`, which really does show
`ParseErr::Empty("input was empty")`. **Re-reading the spec tells me what the
language intends. Only running the compiler tells me what it refuses.**

**The rule, non-negotiable:** before writing "X does not work" / "X is missing" /
"this is a design gap" into *any* artifact — source comment, `trap.md`, report,
message to the owner — I write the smallest program that exercises X and run it.
If I did not run it, I do not claim it.

```
mkdir -p /tmp/probe && cd /tmp/probe
printf 'mod Project\n\nconst name: String = "probe"\nconst deps: List<String> = []\n' > project.ck
  # ... Main.ck with `mod Main` and the one construct under test ...
<repo>/src/rust/target/debug/ckc check . --stdlib <repo>/tests/corpus/stdlib
<repo>/src/rust/target/debug/ckc --container ck-test --work probe run . --stdlib <repo>/tests/corpus/stdlib
```

**And confirm the probe's edit took effect (2026-08-12).** The recipe above
copies the stdlib and edits the copy — so the probe is only worth what the edit
is worth. A probe that appended a `Fn(..) -> T` declaration to a copied
`Floor.ck` was told "is clean" and reported a finding to the owner; the
declaration had not parsed at all, and `ckc check` was silently discarding every
diagnostic that landed in a stdlib file. A false green there does not hide one
fault — it invalidates the probe as a method. That defect is **closed and
gated**: a stdlib that does not itself compile now refuses every entry point
(`check`, `run`, `sizes`, `--mem`, the queries) with a `STDLIB FAULT` banner
naming the file and span, held by `ck_driver/tests/stdlib_faults.rs`. The
standing habit survives it: after editing a copied stdlib, read the file back
and confirm the change is there before drawing any conclusion from what the
compiler says.

**The tells (any one → stop, write the probe):** I am about to describe a
capability in the past tense from memory · my sentence contains "doesn't lower"
or "isn't supported" and I have not seen the error text this session · I am
generalizing from a probe whose shape differed (E0708 fires only when a
turbofish is *written*; I claimed it for a call that had none) · I am writing a
`trap.md` entry for a diagnostic I have not reproduced standalone. That last one
matters most: **a trap that is really my own invalid source is worse than no
trap** — it declares a language defect that does not exist and the corpus
forbids authored-invalid source outright.

# The capability matrix — `tests/capability/` is the lookup (2026-08-10)

So that the probe above does not have to be re-run by every agent forever, what
it establishes is **recorded and machine-checked**. `tests/capability/` is the
unit level for the back half of the pipeline — the four front-end stages already
had one (`tests/lex|parser|resolve|types`, 300+ `.cktest`); lower → codegen →
run had only whole-program instruments, so which value-shape lowers in which
position was discoverable only by writing a program and hitting a wall.

One `.cktest` per **(law, position)** cell, each declaring what the compiler does
with it today, in a `# capability` block:

```
typecheck: E0706        # exact multiset of codes
lower: WithMutTarget    # a ck_lower::LowerError VARIANT, never message text
codegen: Unsupported    # a ck_codegen::CodegenError variant
runs: 42                # compiles, links, exits with this code
```

**How I use it: check the matrix before asserting a capability.** It is a
lookup, not a belief. If the cell exists, the answer is there and it is checked.
If it does not exist, I probe — and then the probe becomes a cell.

**Its contract (`ck_driver/tests/capability.rs`, one data-driven gate):**

1. **Reconciled strict-exhaustive.** A cell that moves FORWARD (the compiler
   grew), REGRESSES, or lands on a *different variant at the same stage* all
   fail, each with the exact declaration line to write. Landing a fix therefore
   *forces* the record to be updated in the same commit — that is the whole
   mechanism, and it is why the matrix cannot drift from the compiler.
2. **`CELL_COUNT` is asserted from both sides.** Adding cells fails until the
   number is raised; deleting fails until it is lowered deliberately. A `>=`
   floor would be a ceiling wearing a floor's name.
3. **Always add cells — coverage is the goal, not a by-product** (owner
   decision, 2026-08-12: *"Always add capabilities. Those are our documentation
   for future agents."*). The matrix IS the documentation the next agent reads
   instead of guessing, so widening it is work in its own right, never
   infrastructure competing with the slice it rides on. Two obligations, not
   one: a slice that MOVES a capability still lands its cells in the same
   commit — that is the mechanism that stops the record drifting from the
   compiler — and a slice that merely leans on a law with no cell leaves one
   behind. A probe I ran and did not record is a probe the next agent has to
   run again.
4. **Match on the variant, never on rendered prose** — rewording a diagnostic
   must not break the matrix.

**Do NOT copy capability facts into this file or into any doc.** The matrix is
the single machine-checked store; a prose copy is a second store that goes stale
the moment a slice lands, which is the drift the no-file-based-memory rule above
exists to kill. Point at `tests/capability/`; never restate it.

# The actor model — a runtime boundary, nothing more (owner, 2026-07-21)

**An `actor { }` is a runtime boundary — a unit of deployment. That is ALL it
is.** It is not a compiler concept, not a special shape, not an ambient state
holder. Strip the boundary and an actor is plain CkLang:

```
mod Something

record State { x: u8 }
let mut state: State = { x: 1::u8 }

fn main() -> Unit {
  // do something or exit
}
```

Inside the actor, **functions are just functions; state is just state.** There
is **zero difference** between `let x: u8 = 1` and `state { x: u8 }` — the `state`
block IS a module-level `let mut state: State` record (a *plex*, in Douglas T.
Ross's sense): a value with a computed size, reached by being **passed to the
functions**, never through an ambient cell. Any "current-actor cell" /
`CellBase` / adopt-evict reachability for state is a **foreign problem** imported
from C/GC runtimes — **REJECTED**. State is a value; whatever the compiler does
for a `let mut` record local is exactly what actor `state` does. No actor-special
state law.

**The boundary supplies exactly ONE extra thing: how messages cross it —
`receive`.** `fn receive<Message>(m: Message) -> Unit { … }` are *signals with a
body* that you send to an actor. It is a **tight** system: the `Message` types
are defined **OUTSIDE** the actor, so both sides agree on the type and its size.

**The receive memory model — deterministic concurrency over a ring of blocks:**

- A `Message` has a known size (e.g. 2 ints + 3 `String<64>`). The `receive` fn
  and the functions it calls may allocate more (e.g. +1 `String<64>`). One
  **block** = the whole reservation that one receive call-chain needs (here:
  2 ints + 4 `String<64>`) — the message plus the max transient of the chain.
- We **declare how many concurrent calls** a receiver allows, `concurrency(R)`,
  and reserve `concurrency(R) × block_size(R)` — that many blocks.
- Dispatch **cycles the offset**: an incoming message bumps to the next block,
  fills it with the message, and calls the fn. At the fn's end the call is marked
  done and the block becomes reusable. **We never free — we over-write.**
- All blocks in use + another call arrives → **crash the system.** Bounded,
  **deterministic concurrency** — no dynamic allocation, no blocking, no waiting.

**Therefore every size is calculable — the whole point of CkLang:**

```
actor_size   = header + sizeof(state record)
             + Σ over receivers R of  concurrency(R) × block_size(R)
program_size = Σ over actors
```

Get the size calculation right and the rest follows: the Supervisor's registry
is just its `state` record, a mailbox is just a `Region`, and send / dispatch /
drain are CkLang over records and values. Nothing is ambient; nothing is dynamic.

# The tuple discipline — three forms, never confused (owner, 2026-07-11)

Agents repeatedly conflate these; the law is `plan_values_02.md` §2a. Read it
before touching tuple code. The three forms:

- `Tuple<u8, usize>` — the **unnamed tuple type** (positional, heterogeneous).
- `(| position: u8, size: usize |)` in type position — the **named tuple type**:
  record-like (components addressed by name) but **sealed** — it can never be
  used in a trait, unlike a `record`. It is not `Tuple<u8, usize>`.
- `(| 2, 3, 4 |)` in expression position — the **tuple literal**:
  `let f: Tuple<u8, u8, u8> = (| 2, 3, 4 |)`.

# Language, in one breath

CkLang is an **AI-first**, actor-based language: manifest typing (every type is
visible in the syntax), records + or-unions (`data` is sugar), traits carry
fields, no subtyping/no GC, bounded-everything (collections, recursion, arenas),
synthesis-only inference with turbofish as the universal pin, and a
two-substrate runtime (program + observable meta stream) designed so an AI
author can verify and self-correct. You write modern, it runs 1960s, it observes
2030s.

# Compilation pipeline

```
CST (ck_syntax)              "what we wrote"  — editor view, span-keyed side-tables
  │  ck_resolve::lower
owned HIR (ck_hir::expr)     "how it will run" — typed, owned, tree-shaped; the SEMANTIC REFERENCE
  │  HIR → Floor IR pass         (lowering crate, slice F1)
Floor IR (floor_ir)          desugared, lowering decisions made here
  │  Floor IR → Cranelift IR     (lowering crate, slice F2)
Cranelift IR → object → linked binary (+ ck_rt floor lib)
  │
runs in the `ck` Alpine container, emits the meta stream
```

# The machine is finite — never manufacture load (owner decision, 2026-08-10)

**This machine has 32 cores and one owner sitting in front of it.** It is not a
CI runner, it is not elastic, and nobody is watching the thermals but the person
whose desktop freezes when I get this wrong. Every command I run competes with
the owner's session and with every other agent working in a sibling worktree.

**The rule, non-negotiable: I never generate synthetic load.** No spin loops, no
`stress` / `stress-ng` / `yes > /dev/null`, no farm of background subshells, no
artificial contention of any kind — not to reproduce a bug, not to benchmark,
not "just for a moment". If a defect only appears under load, the honest
reproductions are: run the **real** workload (the actual test suite, the actual
build), raise the iteration count on an otherwise idle machine, or constrain the
process under test (`taskset`, `nice`, a `systemd-run --scope -p CPUQuota=`)
so the *variable* is contention rather than the machine's survival.

**Worked example (the incident this rule exists to prevent, 2026-08-10):** asked
to finish a determinism slice, an agent tried to reproduce a layout-fragile
`serve_equivalence` crash under contention and wrote:

```bash
# Deliberate CPU load: 48 spinners on 32 cores.
for i in $(seq 1 48); do (while :; do :; done) & done
```

48 infinite busy-loops on 32 cores, plus 25 pairs of `serve_equivalence` runs —
each of which spawns a resident compiler *and* a fresh compiler child per corpus
entry. Load average passed 40, the CPU hit 88 °C, the desktop became
unresponsive, and the batch **respawned after the first kill**. The owner had to
intervene twice. The instinct (reproduce under contention) was sound; the method
was indefensible.

**Concurrency is capped, and the cap is not mine to raise:**

1. **Builds honour `src/rust/.cargo/config.toml`'s `[build] jobs`.** I do not
   pass `-j` / `--jobs` above it, do not export a larger `CARGO_BUILD_JOBS`, and
   do not "temporarily" raise it. The owner may; I may not.
2. **One workspace build at a time.** If a sibling agent is building, I wait —
   `cargo` already serialises on the target-dir lock, and racing it with a second
   target dir just doubles the core count for no gain.
3. **Prefer `cargo build -p <crate>` / `cargo test -p <crate>`** while
   iterating. The full workspace is for the final gate run, not the inner loop.
4. **Loops over a whole-program test are measured in single digits.** A test
   that spawns compiler children is not a cheap iteration; 20 runs of
   `serve_equivalence` is ~70 compiler processes.

**The tells (any one → stop, I am about to cook the machine):** I am writing
`while :` or `while true` with `&` · `$(seq 1 N)` around a background subshell ·
`stress`, `stress-ng`, `yes`, `dd if=/dev/zero` as a load source · `-j$(nproc)`
or any explicit `-j` above the configured cap · `for i in $(seq 1 50)` around
anything that compiles · the words "deliberate load", "saturate", "under
contention" in a command I am about to run.

**If I genuinely believe a measurement needs contention, I stop and ask the
owner.** It is their machine, their thermals, and their afternoon.

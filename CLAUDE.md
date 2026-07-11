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

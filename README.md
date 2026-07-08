# CkLang

see an example: `ckc run tests/corpus/helloWorld`

**A programming language for the AI authoring era.**

CkLang writes like a 2024 type-driven language, runs like a 1972 Smalltalk image with the speed of 2010 Rust, and observes itself like a debugger from a decade we haven't reached yet. The synthesis is the design — none of those properties is the goal alone, and none of them is sacrificed for the others.

## The synthesis in one paragraph

A small set of 1960s/70s disciplines — Algol block structure, Pascal manifest typing, ML closed sums, Hewitt actors, Erlang isolation, Cyclone regions, Smalltalk introspection — assembled with modern surface ergonomics (closed sums + pattern matching, monomorphized generics, structured errors, effect rows) and an AI-first commitment that treats *every type as authorial context* and *every observable event as feedback*. The result is a language whose runtime is small enough to hold in your head, whose execution is direct enough to lower nearly 1-to-1 to machine code, and whose surface is rich enough that an AI author has everything it needs from the source alone.

## The through-line

**Every modern feature was chosen because it lowers simply.** Each surface decision has a 1960s-shaped justification at the runtime level:

| Modern surface | 1960s/70s runtime story |
|---|---|
| Manifest typing (every type visible in source) | Lowering is decidable per-node, no inference engine |
| Closed sums (`data` is records + or-unions) | Tag membership is a set-lookup, no subtype lattice |
| Bounded collections (`List<Int>(12)`) | Arenas can be statically sized, no allocator strategy |
| No general subtyping | Assignability is a four-case decidable lookup |
| Monomorphized generics + traits | Direct calls, no vtables, no dictionaries |
| No GC | Per-actor arenas, region-free on actor stop |
| Closed existentials only | C-style layout, no runtime type info |
| Effect rows (local + exact) | Per-function checking, no global solver, parallelizable |
| Actor isolation | Erlang-style message passing, ownership-on-send |
| Meta substrate (structured events) | Smalltalk introspection, structured for AI consumption |

The language **refuses** to add a feature that requires runtime complexity the floor can't absorb cheaply. That refusal is the design constraint. The synthesis falls out of it.

## How it compiles and runs — Rust is only the compiler

**Rust is only the compiler. There is zero Rust in a compiled CkLang program.** The Rust v0 at `src/rust/` lexes, parses, resolves, builds the owned HIR, lowers to Floor IR, and drives Cranelift — then it is done. Nothing Rust survives into the binary.

**Everything that *runs* is CkLang** — the boot sequence, the supervisor, the scheduler, the mailbox, every actor — lowered HIR → Floor IR → Cranelift IR → x86-64 → a freestanding **Alpine** ELF. Alpine is the only target. The floor stdlib units (`Supervisor.ck`, `Scheduler.ck`, `Mailbox.ck`, `Clock.ck`, `Meta.ck`, `Arena.ck`) are ordinary CkLang source, compiled like everything else.

**The only floor is the raw OS syscall** — `clock_gettime`, `openat`, `write`, `nanosleep`, the hand-mapped intrinsic leaves — plus the single `Scheduler::cycle` kernel back-edge. Nothing else is native. (`ck_rt`, the old Rust runtime library, was deleted at FS8.)

There is one axis not to confuse with this. It is **not** "Rust vs CkLang in the binary" — there is no Rust in the binary, ever. The only live distinction is whether a piece of runtime logic is written as **CkLang source** (through the normal lexer → parser → resolve → HIR → Floor front-end) or is temporarily **hand-built as Floor IR by the compiler's driver** (`BodyBuilder`, at compile time). Both lower to identical assembly; the compiler-synthesized form is a migration state to retire, not the design. **"Rust lowers the runtime" is never a correct reading.**

**No special cases.** The compiler lowers CkLang **generically** — it knows no module names above the leaves. A call lowers to a call, a match to a match; the *only* name-aware code is the registered leaf set (the syscalls, the `Memory` machine-ops, `Scheduler::cycle`). `Supervisor`, `Bootstrap`, `Test`, `Scheduler`, `Mailbox`, `Arena` mean **nothing** to the compiler — they are ordinary CkLang modules. Any Rust that special-cases a *named* construct is drift to delete, not architecture: a `supervisor_lower.rs`, a synthetic `entry_body`, a `Bootstrap.ck` that implies a `bootstrap.rs`, or a **fake leaf** — a `Supervisor::{dispatch,adopt,evict,raise_word}` or `Test::*` registered `= intrinsic` though it is expressible in CkLang (`dispatch(behavior)` is an ordinary call of a function value; the cells are `Memory::load`/`store`). `Supervisor.ck` must be **0 intrinsics**. *We lower leaves; we express CkLang in CkLang. It is not Rust calls in a different language.* The floor ISA has exactly one legal direction: **shrink** — every fake leaf is deleted and re-expressed as CkLang, never re-homed.

## What this is for

CkLang is built for **AI authors** as first-class users. A human-readable surface is welcome but not the primary constraint. The AI wants:

- **Rich semantic context** — manifest types, declared effects, structured errors, all visible without reading a function body
- **Predictable execution** — no hidden allocations, no GC pauses, no vtable indirection, no implicit conversions
- **Fast iteration** — per-function checking, no global solver, Go-speed-or-better compile
- **Verifiable behavior** — a structured event stream the AI consumes for verify-and-adapt, not log strings to grep
- **Recoverable mistakes** — typed errors that compose, ambient asserts that observe without aborting

No current language hits this stack. TypeScript has the surface but runs slow. Rust has the runtime but is hostile to AI authoring (lifetime annotations are a context-bomb). Go has the compile speed but lacks the type expressiveness. Erlang has the actors but is dynamically typed. CkLang's bet is that the 1960s-runtime / modern-surface synthesis is exactly the right shape for the AI era.

## Load-bearing decisions

These are locked. They guide every implementation choice and every API design.

- **Manifest typing.** Every type is visible in the source — never propagated inward, never reconstructed by a global solver. Synthesis-only inference, universal turbofish. See [docs/impl/type-system/](docs/impl/type-system/).
- **Bounded collections.** Every collection type carries its maximum size: `List<Int>(12)`, `String(256)`, `Map<K, V>(N)`. A bare `List<T>` is never accepted. Bounds compose; arenas are exact. See [docs/types.md](docs/types.md#collections-carry-a-maximum-size).
- **No general subtyping.** Assignability is a four-case lookup: identity, tag-membership-into-union, `Nothing`-into-anything, `String`/`EmptyString` split. See [docs/impl/type-system/type-representation.md](docs/impl/type-system/type-representation.md).
- **No special cases in lowering.** The compiler lowers CkLang generically to a fixed leaf set (syscalls, `Memory` machine-ops, `Scheduler::cycle`) and knows no module names above it. Name-aware lowering — a `supervisor_lower.rs`, a synthetic entry, a "fake leaf" — is drift to delete, not architecture. The ISA only shrinks. See [How it compiles and runs](#how-it-compiles-and-runs--rust-is-only-the-compiler).
- **No GC.** Per-actor arenas, statically sized from the actor's reachable types. Region-free on actor stop. See [docs/impl/memory-model/arenas.md](docs/impl/memory-model/arenas.md).
- **Two-substrate runtime.** Every program has a program substrate (what runs) and a meta substrate (structured events observable by the AI / harness). `emit` is `send` — meta events are ordinary actor messages. See [docs/meta-substrate.md](docs/meta-substrate.md).
- **Actor isolation.** Actors are the only concurrency unit. `send` is serialize-transmit-deserialize semantically (zero-copy under the as-if optimizer where co-located). No shared mutable state across actors. See [docs/actors.md](docs/actors.md).
- **One semantics, plural lowerings.** The HIR's semantics are the formal anchor; the as-if optimizer reclassifies actors to direct-call (synchronous-local), one-foreign-call (native-leaf), or full-floor (multi-actor concurrent) lowerings, with the meta-stream diff as the contract. See [docs/runtime.md](docs/runtime.md).
- **Errors are data.** Every error is a `data X composes Error`; raise-vs-return is transport, not type. Errors return; `Panic::raise` breaks the stack. See [docs/errors.md](docs/errors.md).
- **AI-first commitment.** Verbosity is the design intent. Types are authorial context. The meta stream is feedback. The language is shaped for AI authors, not human comfort. See [docs/principles.md](docs/principles.md).
- **No warnings.** Quality gates are errors or they don't exist. See [docs/00_why.md](docs/00_why.md).
- **Closed modules.** No third-party extension of records, traits, or effects. Cooperate upstream instead.
- **Editor IS a CkLang program.** `ck edit` is a CkLang program (actors + UI-as-data, egui as renderer). Turtles all the way down. See [docs/editor.md](docs/editor.md).

## Status

CkLang is currently in **bootstrap** — a Rust v0 compiler at `src/rust/`. The front end is partly landed: lexer, parser, module loader / linker (L1–L5), and name resolution (N1–N5). The type checker (TY1–TY8) and effect-row checker are designed and pending; the runtime cascade is well underway — the Cranelift backend, the actor lifecycle, the cooperative scheduler kernel, and the mailbox have landed (through MA3c) — see [docs/impl/runtime/README.md](docs/impl/runtime/README.md). Note the split (see [How it compiles and runs](#how-it-compiles-and-runs--rust-is-only-the-compiler)): the **runtime is already CkLang** — `ck_rt`, the old Rust runtime library, was deleted at FS8, and the produced binary contains no Rust. The remaining **self-hosting** horizon is a *separate* axis: rewriting the *compiler itself* in CkLang. The Rust v0 is a stand-in for that compiler, on a tracked path to the destination, not a permanent choice.

For impl status by slice: [docs/impl/slices.md](docs/impl/slices.md). For the runtime cascade: [docs/impl/runtime/README.md](docs/impl/runtime/README.md). For the type-system cascade: [docs/impl/type-system/README.md](docs/impl/type-system/README.md).

## The slogan

> *Writes like a 2024 type-driven language. Runs like 1972 Smalltalk. Optimizes like 2010 Rust. Observes like a 2030 debugger that doesn't exist yet.*

That's the design. Every decision in [`docs/`](docs/) serves it. Every commit should preserve it.

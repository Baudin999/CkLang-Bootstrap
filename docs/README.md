# CkLang

An AI-first programming language — terse, type-safe, and designed for machine authorship over human comfort.

## What makes it different

CkLang is built on the bet that the next generation of programmers — human and AI — needs a language where the compiler verifies more, where every line does only what its punctuation says it does, and where architecture is enforced by the type system rather than convention.

The targets:

- **Terse but unambiguous.** Small keyword set. Orthogonal four-symbol grammar. No hidden control flow.
- **90%+ of bugs caught at compile time.** No nulls. No exceptions. No unhandled errors. No surprise I/O. No resource leaks.
- **Architecture baked in.** No classes; compile-time dependency resolution via capabilities.
- **Async, cleanup, and effects in the core language**, not bolted on. Concurrency is via typed actor mailboxes — the v1 transport; channels and pub-sub are post-v1 library patterns layered on `Mailbox` ([open questions](open-questions.md)).
- **No garbage collector.** Memory is scoped by the actor model — actor-local arenas, with ownership transferred on `send`. No tracing pauses, no hidden deallocation; allocation context is visible in the effect row via `Alloc<Ctx>`.
- **Compiler-team-grade error messages**, with stable error codes and "did you mean" suggestions.
- **The editor ships with the language.** `ck edit` is part of the toolchain and is itself a CkLang program — actors produce UI as data, egui paints. Source editor, diagnostics, live actor tree, endpoint inspector, replay scrubber, AI-patch review — one tool, one process, one place the human goes. Turtles all the way down.

## Status

CkLang is in the design phase. There is no implementation yet. These documents capture the decisions made so far and the questions still open.

## Where to look

- **[principles.md](principles.md)** — what we're optimizing for and what we learn from Go, Zig, Rust
- **[syntax.md](syntax.md)** — the orthogonal four-symbol grammar, the wildcard, the keyword algebra
- **[types.md](types.md)** — `data` declarations (sum types), generics, pattern matching, primitives
- **[records.md](records.md)** — product types, construction, update with `with`, implicit return
- **[traits.md](traits.md)** — type-class behavior contracts, impls, the strict orphan rule, type constraints
- **[effects.md](effects.md)** — effect declarations, the mandatory `test` block, `test fn` for test functions, mocks-as-parameters
- **[actors.md](actors.md)** — the unit of execution, the slot model, multi-typed `receive`, HTTP auto-routing, supervision
- **[modules.md](modules.md)** — file = module, mandatory `mod` header line, `.ckh` header + `.ck` impl pair, structural visibility
- **[configuration.md](configuration.md)** — the three config layers: effect surface, `config.{env}.ck` resolution, and the `.env` runtime-values layer (`LOG_LEVEL`, `CK_TRANSPORT`, secrets)
- **[errors.md](errors.md)** — the `effect` clause, error propagation, `catch`, defer
- **[assert.md](assert.md)** — invariant checks as meta-substrate observations (soft asserts + `Assert::guard`), the observability hook
- **[meta-substrate.md](meta-substrate.md)** — the AI-input substrate: Meta effect, MetaEvent schema, subscription, custom telemetry
- **[runtime.md](runtime.md)** — the execution engine: one-semantics/plural-lowerings, the actor lowering taxonomy, the native floor, FFI-as-actor, the floor's up/downcalls
- **[editor.md](editor.md)** — the bundled editor: `ck edit`; UI as actor output; runtime inspection, hot reload, deterministic replay
- **[compiler-level-testing.md](compiler-level-testing.md)** — multi-file fenced fixtures + auto-DI'd compiler artifacts + `Testing::trap` operation + four validators that co-evolve with the compiler
- **[http-routing.md](http-routing.md)** — language-level route grammar, per-method slots, OpenAPI emission, runtime dispatch from socket to actor
- **[stdlib/](stdlib/README.md)** — the standard library: per-effect and per-type files (`effect_*.md`, `type_*.md`) plus an index of what's locked, sketched, and pending
- **[open-questions.md](open-questions.md)** — what's not yet decided

## Implementation

Docs describing how the compiler, runtime, and editor are built live under `docs/impl/`. See [impl/README.md](impl/README.md) for the planned doc set and current blocking status — implementation docs are not authored while open design questions in [open questions](open-questions.md) gate the relevant content.

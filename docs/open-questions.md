# Open Questions

Design decisions not yet resolved. Roughly ordered by when they need to be answered: the first few must land before the compiler implementation starts; later items can wait until the language has more real use.

## Compiler-architecture phase

### 1. `comptime` semantics

Borrowed in spirit from Zig: the compile-time language is the same as the runtime language. Open: how `comptime` interacts with effects (presumably its own effect or a function attribute), how it composes with generics, and what the `build.ck` file actually looks like.

### 2. Compile-speed budget

Hard constraint: Go-speed compilation (second-scale builds for medium-sized projects). When the type/effect/capability system threatens that, simplify rather than accept slowness. The goal is aspirational and will not be fully reached, but it stays as a north star — the criterion for *when* a feature is too expensive needs a concrete benchmark suite.

### 3. Bare `return` in `-> Unit` functions

Allowed for early exit, with semantics to be nailed in the compiler-architecture phase. Specifically: how it interacts with the first-return-wins precedence, and whether the implicit-return rule needs additional clauses to handle "no value present" cases.

### 4. Assert details (deferred from `assert.md`)

The principles in `assert.md` are stable, but several details wait for the compiler-architecture pass:

- The full recognized predicate set for flow-sensitive narrowing. v1 baseline: `is` checks, length comparisons, `EmptyString` equality, sum-variant discrimination. What else?
- The soft-vs-hard policy syntax — per-site annotation, per-actor declaration, mode-based default, or some combination.
- The explicit-hint form: `assert(p)` auto-hint vs `assert(p, "explanation")`.
- Placement rules: anywhere a statement is legal, or only at boundary positions (function entry, loop entry, etc.).

### 5. `TaggedValue` shape

`TaggedValue` is referenced from many `MetaEvent` variants (see [meta-substrate.md](meta-substrate.md)) but not yet specified in [types.md](types.md). It is a stdlib closed sum type over the language's primitives plus user-defined records and variants. The exact shape — variant set, encoding overhead, serialization story — needs to land alongside the stdlib design.

### 6. Value-level identifier casing

PascalCase for type-level declarations (`data`, `record`, `trait`, `effect`, `actor`, `mod`) is locked. For values — function names, variable bindings, field names — `snake_case` vs `camelCase` is still undecided. Affects the canonical formatter.

## Language-level

### 7. Intersection types

`and` is currently constraint-only (`T is Iter and T is Show`). Whether it lifts to a type constructor (`Iter and Show` as a type) is deferred. Intersection types interact poorly with inference and add real implementation complexity; v1 stays without them.

### 8. Actor `uses` inheritance

Each actor declares its own `uses { Effect <- Provider }` bindings; child actors do not inherit from their spawner. Open whether this is the right default, or whether inheritance with override should be allowed for ergonomic reasons. v1 stays self-contained per actor.

## Standard library

### 9. Standard library scope

What goes in the stdlib (and is therefore the *language's* idiom) vs. an external package. Decisions here shape what idioms the AI will reach for. Tentative direction: stdlib is opinionated and complete enough that 90% of programs need no external dependencies. Specifically open: whether `Db` is a stdlib effect or library-defined.

## V2 deferrals

These are intentionally deferred to v2. Each has a defined v1 default; v2 adds capability without breaking the v1 contract.

### 10. Custom supervisor logic

v1 supervision uses declarative policies (`const supervise = Permanent`, etc.) — the runtime applies them mechanically. v2 may need custom supervisor *actors* that intercept child crashes and make programmatic decisions (different policy per child, fan-out restarts, dynamic re-supervision). The likely shape is a `supervisor actor MyKind { ... }` declaration with a callback slot; exact design is open.

### 11. Per-actor meta-mode override

v1 has one runtime mode (`release` / `dev` / `debug`) for the whole program. v2 might allow individual actors to run in `debug` while the rest run `release` — useful for staged investigation of a specific subsystem.

### 12. Mid-flight mode switching

v1 mode is set at process start. v2 might allow runtime control — dial telemetry up on a running production process without restarting it.

### 13. Meta-substrate wire format

v1 commits to the `MetaEvent` schema (see [meta-substrate.md](meta-substrate.md)); consumers serialize at the substrate boundary. v2 picks an actual wire format — OTLP, JSONL, Protobuf, custom — for inter-process and inter-host event flow.

### 14. AI-client connection protocol

The protocol by which an AI agent connects to the substrate (gRPC, HTTP+SSE, local socket, embedded shared-memory) is deferred until the AI loop is mature. v1 ships the substrate; protocols layer on top.

### 15. Live patching hints

Events that signal "the AI should consider patching this code path" — out of scope until the AI loop is more mature.

### 16. Event schema evolution

`MetaEvent` is closed (see [Closed modules](principles.md#closed-modules)). New variants are additive in spirit, but the versioning policy for the substrate — how subscribers handle older or newer variants — is deferred until the schema sees real use.

### 17. Persistent event storage

Events in v1 are in-memory and transient; consumers persist on their side if they need history. Built-in persistence (rotation policies, retention limits, replay) lives in v2.

### 18. Lint rule "prefer assert over panic for invariant violations"

Decided in spirit (assert.md states the smell). Currently leaning v1 — the rule is only useful if it bites from the start. If the rule turns out too coarse and produces too many false positives, demote to v2.

## Future direction (undesigned, intentionally noted)

These are sketches, not designs. The user has flagged them as the right direction without committing to a shape.

### 19. Formal specification files (undesigned)

The header file (`Name.ckh`) carries the API contract — module prose, signatures, types, docstrings. A future `.cks` file (name tentative — could be `.spec.ck`) would carry the **formal specification**: design-by-contract preconditions and postconditions, behavioral invariants, property-based-test specifications, examples-as-contracts that aren't tests but obligations.

The shape is undecided:

- DSL? Prose? Mix?
- Pre/post conditions in some formal language (Eiffel-style `require`/`ensure`)?
- Embedded property tests with quantifiers?
- Cross-module assumptions and obligations?

If it lands, the context triangle (header → test → meta) becomes a four-corner context (header → formal spec → test → meta), with each corner consumed differently by the AI's verify-and-adapt loop.

Far off. Noted for the direction.

### 20. Package-level specification files (undesigned)

Beyond per-module specs, a `<package>.cks` file would define the spec of an entire package or domain. For a Customer Domain, it might declare:

- The aggregates and their boundaries
- The actor types and their responsibilities
- The database and storage requirements
- Cross-aggregate consistency rules
- Possibly **infrastructure-as-code in CkLang** — typed, structured, with the same design philosophy as the rest of the language; meant to replace YAML/HCL/etc. for system topology

This is the natural extension of the AI-first commitment to the architectural level: the AI reads the package spec before reading any individual module, so it understands the domain shape before the code shape.

Far off. Noted.

### 21. Record & replay

Capture the meta-substrate event stream from a running program; replay it later. Use case: the AI sees a production failure, hypothesizes a fix, replays the captured stream against the patched code, and verifies the originally-emitted failure event no longer fires.

Replay model is undecided — pure event replay, deterministic re-execution, or hybrid with checkpointed snapshots. Probably gets its own doc (`record-replay.md`) when designed.

### 22. Dynamic runtime — AI-spawned actors

The AI should be able to *define new actor types at runtime*, compile them on the fly, inject them into the supervision tree, observe their behavior via the meta-substrate, and either promote them to the codebase or discard them. This requires a compiler embedded in the runtime — a JIT — which is in tension with the Go-speed compile-time budget. The combination is what the AI-first commitment ultimately argues for, but the design space is large (scope of dynamic-ness, safety model, hot reload, persistence) and not yet sketched.

### 23. Message interception

The user noted "intercept messages so we can create trace routes without changing the functionality." For *observation only*, the meta-substrate's `MessageSent` + `MessageReceived` events plus trace-id correlation already cover the use case — a subscriber actor can reconstruct any route without modifying senders or receivers. For *transformation* of messages in flight (middleware-style), a separate primitive is needed and not yet designed. Open: which interpretation, observation or transformation?

## Branding

### 24. README tagline

Currently *"A terse, type-safe, AI-friendly programming language."* The AI-first commitment principle (see [principles.md](principles.md#designed-for-ai-not-for-human-comfort)) argues for a more direct framing — e.g., *"An AI-first programming language"* or *"A programming language designed for AI authorship."* Keep as-is or update?

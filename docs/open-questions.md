# Open Questions

Design decisions not yet resolved. Roughly ordered by when they need to be answered: the first few must land before the compiler implementation starts; later items can wait until the language has more real use.

## Compiler-architecture phase

### 1. ~~`comptime` semantics~~ — DROPPED (2026-05-22)

**Dropped.** The "compile-time language = runtime language" direction borrowed from Zig does not fit CkLang's design. Each Zig use case for `comptime` has a cleaner CkLang answer:

| Zig use of `comptime` | CkLang's answer |
|---|---|
| Generic / parametric types | `<T>` syntax across the docs. |
| Compile-time constants / lookup tables | `const` declarations with specified evaluation rules — see new item [#25](#25-const-evaluation-rules). |
| Reflection over types (drives serialization, mock injection, route extraction from `const path`) | Compiler-internal trait emission — e.g. an auto-derived `Tag` trait for `to_tagged_value`. Not user-extensible. |
| Conditional compilation | `build.ck` selects which modules link, not user code branching on target — see new item [#26](#26-buildck-shape). |
| DSL embedding / macro-style metaprogramming | Actively rejected by [Closed modules](principles.md#closed-modules). User-extensible code-gen would let third parties extend closed surfaces — the failure mode the language exists to prevent. |
| Build configuration (`build.zig`) | `build.ck` — an ordinary `.ck` module run at build time. Not the same as "user code that runs at compile time." See [#26](#26-buildck-shape). |

Removing `comptime` makes the language strictly smaller without losing capability. If a concrete program later needs something the four replacement mechanisms cannot do, re-open then.

Two questions survive the drop and become new items at the end of this document:

- [#25 — `const` evaluation rules](#25-const-evaluation-rules)
- [#26 — `build.ck` shape](#26-buildck-shape)

Companion edits made the same day:

- `principles.md` — the "From Zig" table dropped "comptime instead of macros" (Take) and "duck-typed comptime" (Skip); macros + comptime now appear together in the Skip column as forms of user-extensible metaprogramming rejected on closed-modules grounds.
- `impl/04-name-resolution.md` — the "compile-time evaluation of constants used in type positions" dependency now points at item #25 instead of the dropped item #1.

### 2. ~~Compile-speed budget~~ — CLOSED as not-an-open-question (2026-05-22)

**Closed.** This was never an open design question; it was an aspirational principle already documented in `principles.md` being misread as a measurable threshold to design.

The earlier framing — "the criterion for when a feature is too expensive needs a concrete benchmark suite" — assumes a substrate that does not exist. There is no IR, no asset format, no canonical CkLang program to benchmark, and no compiler past the front end. Proposing numbers ("cold build <10s, incremental <500ms") with nothing to measure them against is fiction; proposing a per-PR ratchet for those fictional numbers is performative.

The aspiration stays exactly as stated: **Go's compilation speed is the Mount Everest CkLang pursues, not a measurable gate.** It guides the design instinct that rejects features pushing us further from the dream. Inventing a meetable bar in place of the aspiration would *soften* the principle by converting it into something that can be "satisfied" — exactly the failure mode the aspirational framing exists to prevent.

Concrete benchmarking belongs to a future implementation pass, after IR + asset format land and there is a real program to compile. A new open question can be opened *then* — about benchmark methodology and threshold-setting — when both halves of the question have substance.

Locked alongside this closure:

- `principles.md` reworded to drop "hard constraint" language and use Mount-Everest framing instead.
- `impl/README.md` adds **"single-pass parser, multi-pass validation"** to the architectural decisions list — the compile-speed-respecting front-end shape we already know we want. The validation passes (effects, traits, types) require the full module graph and are necessarily multi-pass; the parser does not need to be.

### 3. ~~Bare `return` in `-> Unit` functions~~ — CLOSED as already-answered (2026-05-22)

**Closed.** This was not actually an open question; the answer was already in the locked docs and nobody had noticed.

- **"No value present" case.** [syntax.md](syntax.md#statements) already states: "A function body, a lambda block body, and any other `{ ... }` block is a sequence of zero or more statements followed by an optional trailing expression. The trailing expression is the block's implicit return value; **if it is absent the block returns `Unit`.**" No additional clause needed.
- **First-return-wins precedence.** [errors.md](errors.md#returns-and-precedence) already locks first-return-wins for both bare and typed returns, including from defer bodies.
- **Bare `return;` semantics.** `return;` is shorthand for `return ();` in a `-> Unit` function — the explicit spelling of the value the implicit return would produce anyway. Used only for early exit.
- **No silent discard for trailing expressions in `-> Unit` functions.** A `-> Unit` function whose body ends in an expression of type `Int` (or any non-`Unit`, non-`Nothing` type) is a compile error, not a silent drop. The fix is `;`-terminating the line, removing it, or changing the declared return type. The compiler suggests the matching edit. `Nothing` coerces into any declared return type (so a trailing `Panic::raise` satisfies `-> Unit`); nothing else coerces into `Unit`.

Clarifying lines added to [syntax.md](syntax.md#statements) (with the worked example) and [errors.md](errors.md#returns-and-precedence) (the type-match clause on implicit return); no other docs needed updating.

### 4. ~~Assert details~~ — CLOSED (2026-05-22)

**Closed.** All four sub-questions are now answered in [assert.md](assert.md):

- **Predicate set for narrowing.** Built on the language's clean type / value boolean-operator split: type-level (`is`, `is not`, `or`) covers `is T`, `is not T`, and `is T or is U`; value-level (`==`, `!=`, `||`) covers `!= EmptyString`, length comparisons, and `||` (which does *not* narrow — the compiler does not know which side held). `not` is type-level only (only in `is not`); value-level negation goes through `!=`. Multiple invariants compose via sequential `assert` statements, not boolean-AND.
- **Release-mode behavior (replaces soft-vs-hard).** Asserts are **stripped in release**. Compile-time narrowing stays — it shapes the emitted code — but the runtime check produces no instructions. This subsumes the earlier "soft assert" idea: in release every assert is effectively soft (absent); in dev/test/debug every assert is hard (raises Panic on failure). No per-site, per-actor, or mode-based override needed. Matches Rust's `debug_assert` / Zig / C++ idiom, extended with narrowing. Knock-on: `meta-substrate.md` emission table updated — both `AssertEvaluated (pass)` and `(fail)` are now `—` in release (the assert isn't there to emit). If you need a release-mode check, you have stated a typed error, not an invariant — use `Panic::raise` with an `or X` surface.
- **The two forms.** `assert(predicate)` (auto-hint from predicate text + source location) and `assert(predicate, "explanation")` (augmented hint — the explicit `String` adds the *why*, the auto-derived part keeps the *what* and *where*). Same overload pattern as `Panic::raise`, applied to the keyword. `assert` remains a keyword, not an effect operation; flow-sensitive narrowing stays compiler-internal.
- **Placement.** Anywhere a statement is legal. No restriction to boundary positions — line-by-line imperative invariant checks are the intended idiom.

The relevant edits landed in [assert.md](assert.md), [meta-substrate.md](meta-substrate.md#mode-based-emission), and the project memory.

### 5. `TaggedValue` shape

`TaggedValue` is referenced from many `MetaEvent` variants (see [meta-substrate.md](meta-substrate.md)) but not yet specified in [types.md](types.md). It is a stdlib closed sum type over the language's primitives plus user-defined records and variants. The exact shape — variant set, encoding overhead, serialization story — needs to land alongside the stdlib design. Current status and the open sub-questions are captured in [stdlib/type_tagged_value.md](stdlib/type_tagged_value.md).

### 6. Value-level identifier casing

PascalCase for type-level declarations (`data`, `record`, `trait`, `effect`, `actor`, `mod`) is locked. For values — function names, variable bindings, field names — `snake_case` vs `camelCase` is still undecided. Affects the canonical formatter.

## Language-level

### 7. Intersection types

`and` is currently constraint-only (`T is Iter and T is Show`). Whether it lifts to a type constructor (`Iter and Show` as a type) is deferred. Intersection types interact poorly with inference and add real implementation complexity; v1 stays without them.

### 8. ~~Actor `uses` inheritance~~ — DROPPED (2026-05-24)

Moot. The premise — that each actor declares its own `uses { Effect <- Provider }` bindings — no longer holds: parser slice 29 removed per-actor provider binding entirely. An actor's effect set is computed callee-driven from its slots' effect rows, and provider selection happens per environment, never per actor. With nothing bound per actor, there is no binding to inherit.

**Provider selection — resolved (2026-05-26).** The DI algorithm this item left open is now settled. An effect row names either a **concrete provider** (used directly, no config) or the **interface**, which is resolved by searching every `mod`/`actor … provides Effect` in the build: one implementation is used, two-or-more is a resolution error unless `config.{env}.ck` picks one with `Effect <- Provider`, and zero is an error. Testing is implicit — a provider inherits the interface's `test {}` mock, so no test-environment binding is written. See [effects.md](effects.md#resolving-an-effect-to-a-provider). Only the *implementation* remains, deferred to runtime milestone R6.

## Standard library

### 9. Standard library scope

What goes in the stdlib (and is therefore the *language's* idiom) vs. an external package. Decisions here shape what idioms the AI will reach for. Tentative direction: stdlib is opinionated and complete enough that 90% of programs need no external dependencies.

**Resolved sub-question — `Db` (2026-05-24).** Database access **is** a stdlib capability, named [`Sql`](stdlib/effect_sql.md) rather than `Db`: the honest capability is "speak SQL to a relational engine," and anything richer (query builders, migrations, ORMs) is a library on top. `Sql` is also the stdlib's first *composed* effect and the motivating case for the `permits` capability budget (see [effects.md](effects.md#the-capability-budget)). The broader "what is the stdlib" question stays open.

The per-item status of every standard effect and type — locked, sketched, or pending — is tracked in [stdlib/README.md](stdlib/README.md). The design pass that closes this question fills in the **Sketched** and **Pending** rows of that index.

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

### 24. ~~README tagline~~ — RESOLVED (2026-05-24)

**Resolved.** The previous tagline *"A terse, type-safe, AI-friendly programming language"* buried the thesis as one adjective among three. Per the [AI-first commitment](principles.md#designed-for-ai-not-for-human-comfort), "AI-friendly" (ergonomic *for* AI) is the weak framing the principle pushes against; "AI-first" (designed *for AI primarily*) is the thesis. New tagline: **"An AI-first programming language — terse, type-safe, and designed for machine authorship over human comfort."** Updated in [README.md](README.md).

## Compiler-architecture phase (added 2026-05-22, from #1 drop)

### 25. `const` evaluation rules

Replaces part of the dropped [`comptime` direction (#1)](#1-comptime-semantics--dropped-2026-05-22). Open: what subset of CkLang expressions can a `const` initializer use, and how does the compiler verify "compile-time-evaluable" without inheriting a full comptime language?

Minimum needed:

- Primitive literals.
- Other `const` references (no cycles).
- Pure functions over the above.
- Type-level constants used in type positions (e.g., `const path = "/users/{id}"` — the HTTP-routing layer reads the value at compile time).

Specifically open:

- **Purity check.** Effect-row-empty is a strong signal but not sufficient (a pure function may be non-terminating, or may use unbounded recursion). Likely: empty effect row + a termination check or a complexity bound.
- **Cross-module `const`.** A `const` in module `A` referenced from module `B`'s `const`: requires evaluation order. Straightforward dependency-graph evaluation; needs locking.
- **`const` in type positions.** Any `const` whose value the type checker needs must reduce to a literal at the point of use. Compile error if it cannot.
- **Failure mode.** What happens if a `const` initializer raises? It cannot — pure functions cannot raise. So the question collapses to: what is the diagnostic if you try to put something non-pure in a `const`?

This unblocks `impl/04-name-resolution.md`'s "compile-time evaluation of constants used in type positions" dependency.

### 26. `build.ck` shape

Replaces part of the dropped [`comptime` direction (#1)](#1-comptime-semantics--dropped-2026-05-22). The build script is itself a CkLang module run at build time — not "user code that runs at compile time." Open:

- **Entry point.** Strawman: a `build(b: Builder) -> Unit` function exported from `build.ck`.
- **Default capability surface.** Likely `effect File, Proc` — *no `Net` by default*, so a malicious dependency cannot silently download artifacts at build time. Network access is declared explicitly by the function that uses it, visible in the function's effect row.
- **`Builder` API surface.** Declare targets, dependencies, test runners, output paths, cross-compile triples. Concrete shape pending.
- **Cross-compile context.** Build code needs to distinguish "host triple" (where the build runs) from "target triple" (what the compiled program will run on). Likely two operations on the injected `Builder` value.
- **Location.** Project root (`build.ck` alongside `src/`), matching Zig's `build.zig` and Cargo's `Cargo.toml` placement.

Tied to package-specification work ([#20](#20-package-level-specification-files-undesigned)) and the future infrastructure-as-code direction.

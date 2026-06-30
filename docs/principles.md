# Design Principles

## What CkLang is optimizing for

1. **Terseness, with unambiguous syntax.** Small keyword set. Every operator has exactly one job. No context-dependent disambiguation. Reading a token tells you the kind of operation.

2. **Type-safety at the compile level.** The ambition is 90%+ of programmer error caught before the program runs. No nulls. No unchecked errors. No surprise I/O. No data races on shared state. No resource leaks.

3. **Architecture as a compile-time concern.** No classes. No runtime DI containers. Modules declare what they `require` and what they `provide`; the compiler builds the dependency graph and refuses to link an under-specified or ambiguous program.

4. **Concurrency primitives in the core.** Channels, structured concurrency, and `async`-as-effect are first-class language constructs, not library types.

5. **No garbage collector.** Memory is scoped by the actor model: actor-local arenas, freed when the scope or actor exits, with ownership transferred on `send`. Allocation *context* is visible in the effect row via `Alloc<Ctx>`. See [No GC](#no-gc).

6. **AI-first authorship.** The primary author is an AI agent. Where there is a tradeoff between "ergonomic for humans skimming" and "tractable for AI generation," we pick the latter. See the next section for what this actually means.

## Designed for AI, not for human comfort

CkLang's primary author is an AI agent. Humans review, test, operate, and write the code when they need to — but the language design optimizes for AI generation, AI review, and AI self-correction. Where there is a tradeoff between "ergonomic for humans skimming" and "tractable for AI generation," CkLang picks the latter.

This is the framing that explains every other choice in this document. Without it, the verbosity looks unjustified; with it, the verbosity is the *point*.

### What AI agents are bad at, and what CkLang does about it

AI code generation has well-known failure modes. The language is designed to make each one structurally hard to commit:

| AI failure mode | Countered by |
|---|---|
| Reimplementing existing functionality under a new name | Closed modules; project-global effect uniqueness; strict orphan rule; no re-exports or aliases |
| Diverging parallel paths that should be the same | One mechanism per concern; no overloads outside effect declarations; uniform grammar with no context-dependent disambiguation |
| Writing useless tests (mock returns mock returns mock) | Mandatory `test { }` block per effect with a real mock contract; `test fn` with mocks-as-parameters; mocks expose inspectable `state` and run `seed fn`s automatically before the test body |
| Hallucinating APIs that don't exist | Fully qualified paths everywhere; no `use` imports; header files (`.ckh`) as the only API surface; mandatory docstrings cross-checked against signatures |
| Missing edge cases on boundary data | Non-empty `String` / `EmptyString` split; runtime `Assert::guard` with type narrowing; the failure-and-observation taxonomy |
| Forgetting to handle errors | errors are returned in an `or` union and **every caller must exhaustively `match`** — a missing case is a compile error; no implicit propagation, no anonymous `catch` |
| Inconsistent style and structure | One canonical formatter with no options; mandatory header tags; punctuation rules with one meaning per symbol |

Each of these is a verbosity tax. An AI doesn't notice the tax — it generates tokens at the same rate either way. A human does notice. CkLang chooses to make the human notice and the AI succeed.

### What AI agents are good at, and what CkLang gives them

CkLang doesn't just defend against AI weaknesses; it actively amplifies what AI does well:

- **Observability and self-correction.** The two-substrate runtime gives the AI a live structured view of what the program is doing — every assert, every panic, every effect call, every actor transition. The AI reads the stream, compares against the header and tests, proposes patches. The substrate is the input without which self-correction is aspirational.
- **Spec-driven development.** Spec files are the AI's *first* read of any module — what is promised, what raises, what each parameter means. The AI's API knowledge is structural, not assumed. Spec/impl drift is a compile error.
- **Pattern recognition over uniform syntax.** The four-symbol grammar (`::`, `.`, `<>`, `[]`) gives every token exactly one job. The AI's pattern-matching never has to disambiguate. `grep` is a complete index.
- **Test-time generation.** Mandatory mock contracts mean the AI doesn't need to invent test infrastructure — it writes `test fn name(m: SomeEffect)` and gets a real implementation injected. No fixtures, no setup, no scaffolding.

### The human cost we accept

This design is verbose. Spec/impl splits feel like header files. Actor boilerplate for hello-world programs feels excessive. Mandatory docstrings, mandatory non-empty hints, mandatory `<raises>` tags — all of it adds tokens. Humans will not love writing this language.

That is a deliberate cost, not an oversight. The argument:

1. **Humans are not the primary writers anymore.** Most code in a modern project is AI-generated. Optimizing for AI is optimizing for the actual median author.
2. **Verbosity-as-context.** What feels like ceremony to a human is *structural context* for an AI that hasn't yet read your codebase. A function with a docstring, typed errors, named effects, and a mandatory test mock is one the AI can use correctly *without* the surrounding code as context.
3. **Verification compounds.** Every piece of mandatory structure (headers, hints, `<raises>` tags, tests) doubles as input to the verify-and-adapt loop. A header without a docstring is a contract without a comment. A test without mocks is theater. The language refuses both.

The bet: a language whose design appears human-hostile but is AI-tractable produces software that is more correct, more maintainable, and more adaptable than a language whose design feels good to humans but leaves AIs guessing. CkLang takes that bet.

## Errors as a first-class concern

Errors in most languages are bolted on — exceptions in some, return-value wrappers in others, error codes in a few. The mechanism is always added late, the conventions never quite cohere, and what an error *carries* is whatever the caller bothered to construct at the moment of failure.

CkLang inverts that. Errors are designed into the language from the syntax up, with three commitments:

1. **An error is just data, and it is rich.** An error is an ordinary `data` value — there is no `Result` and no `Err<T>` wrapper. Yet every error value carries, beyond its payload, a non-empty `hint`, a `site`, a `stacktrace` (captured at creation, so even a *returned* error has one), and a `cause` chain back to the prior error. The author supplies the hint; the system fills the rest; none are optional (see [errors.md](errors.md#an-error-is-just-data)). There is no "I forgot to add a message" path.
2. **Hints are AI-readable, not optional.** The `hint` is the trailing argument of every error constructor, typed `String` — structurally non-empty (see [types.md](types.md#the-string-and-emptystring-types)) — so `TaskErr::NotFound(id, "")` does not type-check. Every error tells a story.
3. **Errors are designed for auto-investigation.** The future debugging loop involves AI agents reading error output and following up without a human in the loop. The richer and more structured the envelope, the more an agent can investigate autonomously. Stacktrace + hint + cause + site is the minimum schema for that.

The cost is real: error sites are slightly more verbose, the compiler does more work tracking what can fail, the runtime captures stacktrace at every raise. The benefit is that *every* error in the system is comparable, navigable, and machine-readable — not just the ones the programmer thought to instrument.

## Failure modes and the observation axis

Most unreadable code is `if`-nested. Most `if`-nesting comes from conflating different categories of branch — success-checks, error-checks (returned), error-checks (raised), and invariant-checks — into the same `if` syntax. CkLang gives each category its own primitive, so the syntax tells the reader which kind of branch they are looking at. Three of those categories are **program-substrate outcomes** — they decide what the program computes or returns. The fourth, the invariant check, is **not** a program outcome at all: it is an *observation* emitted to the meta substrate, on a different axis.

| Axis | Outcome | Primitive |
|---|---|---|
| Program substrate | Happy — normal flow, success return | implicit return / explicit `return` |
| Program substrate | Unhappy — error the caller handles, returned in the type | `or X` in the return type, produced by `return`, handled by an exhaustive `match` |
| Program substrate | Raise — error the caller did not name, surfaced by `Panic::raise` | `Panic::raise(payload, hint)` — breaks the stack, handled by `catch` |
| **Meta substrate** | **Invariant observation** — what was true when execution passed through | **`assert`** — emits a `MetaEvent`; soft asserts continue, `Assert::guard` is the fatal sibling (see [assert.md](assert.md)) |

Everything in the program substrate is an **error** — a `data X composes Error` value. The two outcomes differ only in how the error reaches the consumer: **unhappy** errors are *returned* in the type and matched; **raised** errors travel via `Panic::raise` and are caught (locked 2026-05-28: there is no separate `Exception` family; the choice between return and raise is per-call-site transport, not a property of the error's type).

The rule: each branch in the source belongs to exactly one category. If two adjacent branches handle different categories, the syntax forces them apart — there is no way to collapse "is this an invariant violation?" and "is this a recoverable error?" into the same `if`.

Returning an error and raising one are **different transports, not two spellings of one thing.** A returned error is a value in an `or` union that the caller must exhaustively `match`; a raised error breaks the stack and unwinds to a `catch`. The discipline that follows — model every accountable failure as a returned error, trap raises at boundaries, and aim for application code that raises nothing — is what CkLang calls *great design*. See [errors.md](errors.md) for the full mechanism.

An `assert` is the odd one out by design: it neither returns a value nor (for the common soft case) breaks the stack. It records what was true when control passed through it, onto the meta substrate the AI consumes. A failed assert *poisons the handler's transaction* (commit is gated on zero violations), but detection is decoupled from recovery — see [assert.md](assert.md) for the full model.

This is a sibling principle to *errors as a first-class concern*. The first says the language treats errors as load-bearing; this one goes further and gives each category its own affordance, so the *shape* of failure handling — and of observation — is forced into clarity at the syntax level.

## The two-substrate runtime

A CkLang program at runtime runs on two co-existing execution layers.

1. **The program substrate** — the actor hierarchy doing the work. Function calls, typed errors, panics, catches, supervision. This is what the rest of the language describes.
2. **The meta substrate** — a continuous stream of structured events emitted alongside the program: assert outcomes, Panic raises, effect operations, actor lifecycle, supervisor decisions. Aggregated by a meta-supervisor actor. Consumed by other actors — AI clients, dashboards, custom mitigation logic.

The program does the work. The meta-supervisor watches. The AI reads the watcher's output and proposes improvements.

This is observability **as a peer substrate**, not as a feature. It is what makes "AI can self-correct the running program" concrete instead of aspirational. Without the substrate, an AI agent reasons about static code; with it, it reasons about *running* code plus all its actual data and invariant violations.

### Turtles all the way down

The meta-supervisor is itself an actor (`actor RuntimeMeta provides Meta`). Subscribers (AI clients, dashboards) are actors. The substrate is delivered via the same actor model, effects, supervision, and `test { }` block mocking that everything else uses. There is no privileged runtime carve-out — the meta layer is built from the same primitives as the program layer.

`Meta` has a built-in default provider (`RuntimeMeta`), so asserts and Panic raises emit without any per-actor declaration. Install a custom meta-supervisor by selecting a different `provides Meta` module (e.g. `HoneycombMeta`) in the environment's config; the runtime swaps in the user's implementation, same as any other effect provider.

### Run modes

The substrate's full schema lives in the language. What actually emits is selected at process start by a runtime mode flag — analogous to classical compiler modes.

| Mode | Emits | Use case |
|---|---|---|
| `release` | Assert failures, Panic raises, actor crashes, supervisor decisions, declared errors | Production |
| `dev` | All `release` events + effect operations + actor spawn/despawn + sampled assert passes | Local / staging |
| `debug` | All `dev` events + function entry/exit + catch invocations + defer executions + every assert evaluation + alloc events | Tests, post-mortem, AI auto-investigation runs |

The compiler always generates code capable of emitting any event; the runtime gates emission at each site by mode. Disabled-path overhead is branch-predicted, ~free. Mode is set per process at start, so operators can dial up telemetry on a running prod system without redeploy.

Per-actor mode override and mid-flight switching are deferred to v2.

### Orthogonal supervision

The program's actor supervision tree and the meta-supervisor live in parallel. Actor crashes emit meta-events; meta-events do not propagate as actor failures unless the meta-supervisor itself crashes — in which case its own root supervision policy applies. The two trees cooperate but do not nest.

## The editor as a peer artifact

A CkLang program is not consumed by just a runtime. It is consumed by the editor too. `ck edit` is itself a CkLang program — actors producing UI as data, with egui as a dumb renderer that paints whatever those actors emit. It is the canonical client of the meta substrate and the human surface over the AI-driven program. See [editor.md](editor.md) for the full design.

The editor is a peer artifact, not a feature. Three commitments follow:

1. **Bundled, not optional.** The compiler, the runtime, and the editor are one toolchain. `ck build`, `ckc run`, `ck edit`, `ck inspect`, `ck replay` are subcommands of one binary. Editor and language ship and version together.
2. **Built on the language, not above it.** The editor's actors are subject to the same effect rules, supervision tree, and reload mechanics as user actors. The Rust→CkLang boundary is at host providers (egui, file I/O, the compiler-as-effect) — not at "the editor is special."
3. **Same channel as everything else.** The editor talks to running programs over the meta substrate plus a control channel. Any actor — editor, AI client, dashboard — uses the same channel. There is no editor-specific protocol.

The motivation is the same AI-first argument as elsewhere. The AI generates the code and consumes the meta stream; the human needs one coherent view over both. Bundling avoids context-switching across five tools; building the editor on the language itself is the canonical eat-your-own-dogfood test — every primitive the editor uses must work.

This closes the runtime-tooling lineage question (see [editor.md](editor.md#lineage)). The five traditions are Delphi (bundled toolchain), Erlang Observer (side-car inspection), Erlang/BEAM (hot reload), rr/Pernosco (deterministic replay), and **Smalltalk (observability of every action — every assert, send, receive, spawn, effect call, error raise is reachable through one uniform substrate)**. Smalltalk's *image model* — persistence-by-snapshotting, direct mutation of live objects — is not in the lineage; the defining axis there is "image vs files as source of truth," and we stay on the file side. The observability discipline, applied to events instead of objects, is exactly what makes the meta substrate above coherent as a peer surface.

## The context triangle: header, test, meta

The AI has three structured data sources for any CkLang program:

```
      Header
      (what's promised)
        /\
       /  \
      /    \
     /      \
    Test ─── Meta
  (what's    (what actually
   verified)  happens at runtime)
```

Each side is required for AI-driven self-correction:

- Without the **header**, the AI doesn't know what was supposed to happen.
- Without the **test**, the AI can propose changes but has no verification mechanism.
- Without the **meta**, the AI reasons about static code, not running behavior.

Discrepancies between the sides are signal:

| Discrepancy | What it means | What the AI proposes |
|---|---|---|
| Header ≠ Meta | Contract is wrong, or implementation drifted | Header update or implementation fix |
| Test ≠ Meta | Tests don't cover real-world usage | New tests for observed scenarios |
| Header ≠ Test | Header or test changed without the other | Synchronization patch |

Headers (the `Name.ckh` files — see [modules.md](modules.md#two-files-per-regular-module-header-and-impl)) and tests (`test fn`) are not independent features; they are two of three required corners for AI-first development. Combined with the meta-substrate, they form the complete context-acquisition channel for AI agents. The triangle is what "verify and adapt" actually means — the AI verifies behavior against the header via test and meta, then adapts the code (or the header, or the tests) to close any gap.

## No GC

CkLang has **no garbage collector**. Memory is scoped by the actor model: each actor allocates into an actor-local arena, scoped allocations live in `with`-block arenas, and an arena is freed wholesale when its scope or its actor exits. Messages are owned values handed off on `send` — ownership transfers from the sender's arena to the receiver's, never shared. Allocation context is named in the effect row via the `Alloc<Ctx>` marker effect (see [effects.md](effects.md#allocctx--the-marker-exception), [stdlib/effect_alloc.md](stdlib/effect_alloc.md)).

The three historical motivations for a GC do not apply here:

1. **Pervasive sharing of long-lived heap objects** — removed by actor-only isolation. No actor shares memory with another.
2. **Programmer-time-over-machine-time ergonomics** — inverted by AI-first authorship: explicit allocation context is exactly the kind of verbosity the language wants, because it makes cost visible.
3. **Safety from use-after-free** — handled at compile time by arena-scoped lifetimes and ownership transfer, not by a runtime tracer.

This is load-bearing, not a performance footnote. A tracing collector is the single largest source of runtime non-determinism, so removing it is what makes **deterministic record/replay** and **time-travel debugging** ([editor.md](editor.md)) tractable. It also lets **out-of-memory be a first-class failure** the program can observe and a supervisor can act on, rather than an opaque runtime death — see [the failure modes](#failure-modes-and-the-observation-axis). And because allocation is explicit, the source is the ground truth for runtime cost rather than hiding pauses and deallocations the reader cannot see. The mechanics — arenas as a floor primitive, ownership transfer as message transport — are in [runtime.md](runtime.md#the-native-floor).

## Closed modules

Modules in CkLang **expose a closed surface**. They are not extensible by third parties; if you need different behavior, you wrap, not extend.

This principle is operating in several existing language features:

| Feature | Closure form |
|---|---|
| Effects | Project-global unique names; you contribute to canonical effects, you don't fork them ([effects.md](effects.md#name-uniqueness)) |
| Trait impls | Strict orphan rule — one `(Trait, Type)` impl across the entire project ([traits.md](traits.md#strict-orphan-rule)) |
| `data` sum types | Variants are fixed at declaration; no third-party additions |
| Spec files | Defined surface; no re-exports, no aliases ([modules.md](modules.md#what-v1-ships-without)) |
| The `Meta` effect | Built-in `MetaEvent` variants are fixed; custom telemetry uses parallel user-defined effects |

**Discourages extension, encourages cooperation.** If everyone needs a new variant in `MetaEvent`, the path is to contribute it upstream — same as for any other shared effect. If you need a private extension, declare a parallel structure (newtype wrapper, parallel effect) and own it.

The motivation is the same as the AI-first arguments elsewhere: closed surfaces have one canonical answer to "where does this come from?" — making the codebase predictable for AI generation, navigation, and reasoning. Extensibility creates forks; forks create ambiguity; ambiguity is the AI's enemy.

## Quality rules (non-negotiable)

- Warnings are a migration state, not a steady state. Every quality rule is an error.
- Ratchets ratchet — when a violation is fixed, the threshold tightens in the same commit.
- Allow-lists require a one-line written justification.
- Gates live in three layers: unit test, pre-commit hook, CI. All three or it can be bypassed.
- Zero-warning, zero-error is the default target. "Passes with N warnings" is not done.
- Architectural rules are machine-readable contracts, not prose.

## Lessons from Go, Zig, Rust

Each language solved a different axis of readability. We borrow from all three because the lessons compose.

- **Go: every two functions look the same** — uniformity.
- **Zig: reading one line tells you everything it does** — locality.
- **Rust: if it compiles, the shape is right** — verifiability.

All three are forms of *predictability*. That is what AI generation needs.

### From Go

| Take | Skip |
|---|---|
| Tiny keyword set | `nil` and zero values |
| Mandatory, optionless formatter | Implicit interface satisfaction |
| `defer` for cleanup | The `if err != nil` ladder |
| Single-binary toolchain | `interface{}` / `any` escape hatch |
| Fast compile times as the north star | |

### From Zig

| Take | Skip |
|---|---|
| `errdefer` for error-path cleanup | Manual memory management |
| No hidden control flow | `comptime` and macros (both: user-extensible metaprogramming conflicts with [Closed modules](#closed-modules) — see [open-questions.md item #1](open-questions.md#1-comptime-semantics--dropped-2026-05-22) for the full reasoning) |
| Allocator threading (via `Alloc<Ctx>` + actor-local arenas) | Duck-typed structural matching |
| Errors as union types | |
| Build script is just a program | |

### From Rust

| Take | Skip |
|---|---|
| Sum types with payloads + exhaustive `match` | Lifetimes (actor-local arenas + ownership transfer remove the need) |
| Traits as type-level behavior contracts (type-class style) | `async fn` coloring |
| The orphan rule | `unsafe` blocks |
| `derive` for standard contracts | `macro_rules!` / proc macros |
| Compiler-team-level error messages | Three string types |
| Edition system for evolution | |
| Cargo-grade dependency model | |

## The hard tradeoff

Fast compile times (Go) and a rich type/effect system (Rust) pull against each other. **Go's compilation speed is the north star — the Mount Everest CkLang pursues but does not expect to reach.** The discipline is real even if the destination isn't: when the type/effect/capability system threatens compile speed, we cut features or simplify them rather than accept slowness. The AI iteration loop is the product; a slow compiler poisons it.

There is no measurable "Go-speed" gate, and there will not be one until the implementation has an IR, an asset format, and a real program to compile. The aspiration shapes the design instinct ("this feature pushes us further from the dream — is the trade worth it?"), not a meetable bar. Converting it into one would let "the bar is met" silently retire the discipline.

What *is* locked at the architectural level — and acts as the compile-speed-respecting commitment for the front end — is **single-pass parser, multi-pass validation**. See [impl/README.md](impl/README.md). The parser produces a CST in one pass; validation (name resolution, effect-uniqueness, trait coherence, type-check) is necessarily multi-pass because each requires the full module graph. We accept the multi-pass cost where forced, refuse it where not.

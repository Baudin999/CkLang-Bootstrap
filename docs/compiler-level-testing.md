# Compiler-level testing

This document describes the framework for testing the **CkLang compiler itself** — the lexer, parser, name resolver, type checker, effect graph, interpreter, and the meta-substrate stream it emits. It is distinct from [test fn](effects.md#writing-tests) in [effects.md](effects.md), which is the framework user programs use to test themselves with injected effect mocks.

The two frameworks share one principle (auto-DI) and one philosophy (the mock is the contract). They sit at different layers and have different injected types.

## Why this exists, and why it co-evolves with the compiler

The compiler-test framework is one of the three corners of the [context triangle](principles.md#the-context-triangle-header-test-meta): the test corpus alongside the header and the meta substrate is what closes the AI's verify-and-adapt loop. Tests are not a downstream artifact of the compiler — they are a peer that grows alongside it.

The framework commits to a stronger position than "the compiler should have tests":

1. **Every language feature ships with the test fixture that exercises it.** A new keyword, a new operator, a new effect rule, a new diagnostic — none lands without a fixture asserting its observable behavior end-to-end.
2. **Every diagnostic the compiler can emit is reachable from a fixture.** If error `E0413` exists, there is at least one fixture whose `trap` declares it. Diagnostics with no reaching fixture are dead code in the compiler and are removed.
3. **Validators evolve alongside the implementation.** Assertion, mutation, fuzz, and static-metric validators are not added at the end as a quality afterthought; each lands with or before the compiler stage it inspects.

The third point is the load-bearing one. A compiler that has assertions but no mutation testing of its own test suite cannot tell whether its tests are actually exercising behavior. A compiler that has assertions and mutation but no fuzzing has not been told what its grammar does with garbage. A compiler that has all three but no structural metrics will architect itself into incoherence within a release. **All four validators are necessary; their order of introduction determines the order of compiler-stage maturity.**

## Two test layers, same framework

| Layer | What it tests | Injected types | Lives in |
|---|---|---|---|
| Compiler internals | Lexer / parser / resolver / type checker / effect graph | `Tokens`, `Cst`, `Ast`, `TypedAst`, `EffectGraph` | the compiler's own test suite |
| Compiler integration | Whole-program behavior end-to-end | `MetaStream`, `RuntimeState`, plus any of the above | the compiler's own test suite |

Both layers use the same fixture format and the same `Testing` effect (with its `trap` operation). The only difference is the DI surface — which compiler artifacts the test asks for in its parameter list.

[test fn](effects.md#writing-tests) is the third, outermost layer (user program tests) and is documented separately. The framework shape is parallel; the injected types are user-defined effect mocks rather than compiler artifacts.

## Fixture format

A compiler-test file is a `.cktest` file containing one or more **page blocks** followed by one or more test functions. The framework parses page blocks into a **virtual file system** and runs the compiler against it.

```
# page: /src/module1/main.ck

mod main

actor Main {
  spawn() -> Unit {
    Log::info("hello")
  }
}

# page: /src/module1/main.ckh

mod main

actor Main {
  spawn() -> Unit effect Log
}

# tests

test fn main_compiles_clean(ast: Ast, meta: MetaStream) {
  // assertions...
}

test fn main_has_one_actor(ast: Ast) {
  // assertions...
}
```

### Page directive

- `# page: <absolute-path>` introduces a new virtual file.
- Path is rooted at `/`; the framework treats it as the project root.
- Everything between one `# page:` and the next (or the `# tests` separator) is the literal file contents — no escaping, no preprocessing.
- `#` is not used anywhere in CkLang's own syntax (see [syntax.md](syntax.md)), so the directive cannot collide with fixture contents.

### Tests separator

`# tests` (literal) ends the virtual file system and begins test-function declarations. Everything after `# tests` is parsed as CkLang source in a synthetic test module whose imports include the test framework's types and effects.

### Capability block

`# capability` (literal) declares what the **back half** of the pipeline does with the fixture's pages: one line, one of `typecheck: E####[, E####]` / `lower: <LowerError variant>` / `codegen: <CodegenError variant>` / `runs: <exit code>`. It is the back-half sibling of `# trap` — authored intent, never blessed, reconciled strictly in both directions — and exists because lowering, codegen, and *running* have no renderable snapshot the way tokens, a CST, or diagnostics do; the only honest observation is the outcome. Only `tests/capability/` fixtures carry one, and only `ck_driver/tests/capability.rs` reads it. See [`tests/README.md`](../tests/README.md).

### Why a virtual file system, not real files on disk

- **Hermeticity.** Each fixture is self-contained. No accidental cross-fixture state.
- **Speed.** No syscalls per fixture. The compiler is a library (see [impl/README.md](impl/README.md)) and reads from a `File` provider; the test framework's provider serves from memory.
- **Diff-able.** A fixture is one file. Reviewing a new test means reading one file, not navigating a tree.
- **AI-ergonomic.** The AI proposes a fixture as a single text block. No editor tree navigation required to know what is being tested.

## Test functions and auto-DI

Compiler-level test functions use the same `test fn` keyword as user-program tests (see [effects.md](effects.md#writing-tests)) but ask for compiler artifacts rather than effect mocks. The framework injects whatever the parameter list names.

```
test fn parses_one_actor(ast: Ast) {
  Assert::equal(ast.actors.length, 1, "exactly one actor declared")
}

test fn type_check_flags_missing_effect(diags: Diagnostics) {
  Assert::contains(diags.codes, "E0413", "missing-effect diagnostic raised")
}

test fn meta_emits_actor_spawn(meta: MetaStream) {
  Assert::any(meta.events, (e: MetaEvent) => e is ActorSpawn { name: "Main", .. }, "Main actor spawned")
}

test fn mixed(ast: Ast, meta: MetaStream, diags: Diagnostics) {
  // assertions across stages
}
```

### The DI surface

The framework injects a closed set of compiler artifacts. The set grows as the compiler grows; new stages add new injectable types.

| Type | Stage | Stable? |
|---|---|---|
| `Source` | post-fixture-load, pre-lex | yes |
| `Tokens` | post-lex | yes |
| `Cst` | post-parse, lossless | yes |
| `Ast` | post-parse, projected | yes |
| `Diagnostics` | accumulated across stages | yes |
| `Resolved` | post-name-resolution | pending [open questions](open-questions.md) gate full shape |
| `TypedAst` | post-type-check | pending [actor-bounded resources](types.md#actor-bounded-resources) sub-questions |
| `EffectGraph` | post-effect-resolution | pending [standard effect contracts](effects.md) |
| `MetaStream` | post-interpret | yes, schema in [meta-substrate.md](meta-substrate.md) |
| `RuntimeState` | post-interpret | pending [actor lifetime](actors.md#actor-lifetime) for actor kinds |

A test that asks for a later stage implies the earlier stages must have succeeded. A test that asks for `Ast` but the fixture fails to parse fails the test with the parse diagnostics — the test runner does not silently inject a partial AST.

### Why auto-DI

Two reasons:

1. **The test signature documents what level the test inspects.** `test fn x(tokens: Tokens)` is a lexer test. `test fn x(ast: Ast)` is a parser test. `test fn x(meta: MetaStream)` is an integration test. No annotation, no naming convention — the parameter list is the truth.
2. **Auto-DI is the same mechanism that wires effect mocks in user-program tests.** The compiler-test framework is a *consumer* of CkLang's DI/effect system, not a parallel implementation. Once the language has auto-DI, the compiler-test framework is essentially free.

The framework's existence therefore depends on the DI/effect machinery landing first. See [Bootstrap](#bootstrap).

## The `Testing::trap` operation — exhaustive failure verification

`trap` is the test framework's mechanism for asserting that **specific failures occur and no other failures occur**. It is required because the [failure categories](principles.md#failure-modes-and-the-observation-axis) are first-class in CkLang and tests must be able to assert against each one with the same precision.

### Surface

```
effect Testing {
  /// <summary>Declare an expected failure. Consumed when a matching failure fires.</summary>
  /// <param name="match">Structured pattern over the failure's payload fields.</param>
  fn trap<T>(match: T)        -> Unit

  /// <summary>Declare an expected failure with substring message match.</summary>
  /// <param name="match">Structured pattern over the failure's payload fields.</param>
  /// <param name="message">Substring required to appear in the rendered hint.</param>
  fn trap<T>(match: T, message: String) -> Unit
}
```

`Testing` is an effect like any other (see [effects.md](effects.md)). The test framework provides the implementation; tests use `Testing` automatically inside a `test fn`. Production code cannot call `Testing::trap` — `Testing` is bound only inside the test runner's scope.

### Usage

```
test fn divide_by_zero_traps(diags: Diagnostics) {
  Testing::trap<ParseError>(ParseError {
    kind: UnexpectedToken,
    expected: ["expression"],
    found: "}",
  })

  // compile the fixture; the trap above is what we expect to fire.
  // if it fires, it is removed from the live trap list.
  // if it does not fire by end-of-test, the test fails.
}
```

### Rules (locked)

1. **Order — any.** Failures may fire in any order. Actor systems and async pipelines are non-deterministic; the framework refuses to encode an order coupling that the runtime does not enforce. Tests that *need* an ordering invariant assert it against the meta stream (`MetaStream` exposes a totally-ordered sequence of events), not against the trap list.

2. **Multiplicity — exactly-once per declaration.** A `trap<E>` declaration matches one failure. If `E` fires three times, the test must declare three `trap<E>` calls. The first-declared trap that matches the next-fired failure is consumed (removed from the live list). If no remaining trap matches a fired failure, the test fails immediately.

3. **Match depth — structured fields, optionally + message substring.** Matching is by **typed payload fields**, not by rendered message string. `trap<ParseError>(ParseError { found: "}", .. })` matches any `ParseError` with `found: "}"` regardless of other fields. The optional second-arg overload adds a substring check against the rendered hint, for the rare case where the message wording is the thing under test. Error-message UX may evolve freely without breaking tests; only behavior changes break them.

4. **Exhaustiveness — strict.**
   - At end-of-test, any **un-consumed** trap fails the test (the expected failure never fired).
   - During the test, any **un-trapped** failure fails the test (an unexpected failure fired).
   - The two checks together force every test to fully account for every failure path it touches.

### Matching algorithm

When a failure fires:
1. Scan the live trap list in declared order.
2. The first trap whose payload pattern matches the actual payload (and whose optional message substring matches the rendered hint) is consumed.
3. If no trap matches, the test fails with `UntrappedFailure { actual, remaining_traps }`.

This is the only matching rule the framework needs to be deterministic in an any-order world.

### What `trap` traps

The framework intercepts each raise-transport category uniformly (see [principles.md](principles.md#failure-modes-and-the-observation-axis)):

| Category | Payload type | Example trap |
|---|---|---|
| Unhappy (typed error) | user-defined | `trap<DivErr>(DivErr::ByZero)` |
| Guard violation (`Assert::guard`) | `AssertViolation` | `trap<AssertViolation>(AssertViolation { hint: "l.length > 0" })` |
| Raise (`Panic::raise`) | any raised error (e.g. `OutOfMemory`) | `trap<OutOfMemory>(OutOfMemory { .. })` or `trap<_>(...)` (wildcard for any raised) |
| Compile diagnostic | `Diagnostic` | `trap<Diagnostic>(Diagnostic { code: "E0413", .. })` |

The fourth row is the compiler-test-specific one: a fixture that should fail to compile traps the diagnostic it expects. The mechanism is the same as the other three.

**Soft asserts are not trapped — they are read from the meta stream.** A failed `Assert::check` / `Assert::equal` / … does not raise; it emits a failed `AssertEvaluated` and continues (collect-all). The harness reads those failed observations off the `MetaStream` and fails the suite if any was not expected. Only the fatal `Assert::guard` rides the raise transport and is `trap`pable. This is the [non-fatal-is-not-non-blocking](assert.md#quality-non-fatal-is-not-non-blocking) rule.

## Layered validators

Assertions alone are insufficient. The framework runs four kinds of validator against the fixture corpus, each catching a class of bug the others cannot. **All four are required for the language to evolve safely.** Tests assert intent; the other three validators stress-test the tests themselves and the architecture.

### 1. Assertion validator

The default. Each `test fn` runs once, traps are declared, the fixture is compiled and (optionally) interpreted, traps and untrapped failures are reconciled, and the test passes or fails. This is what users author.

### 2. Mutation validator

Tests are only as good as their coverage. The mutation validator perturbs the AST of the compiler under test (or, for integration tests, the AST of the fixture itself), reruns the suite, and **expects at least one `trap` to break per surviving mutant**. A mutant that no test catches is a hole in the suite.

The validator is cheap to add because the AST is already DI'd: the same machinery that injects an `Ast` into a test can replace the compiler's AST with a mutated copy before running the test.

Mutation classes initially: boolean-operator flip, comparison-operator flip, off-by-one in integer literals, drop-statement, swap-arms in `match`. The set grows with the language.

### 3. Fuzz validator

The fuzz validator generates inputs from the parser's grammar (a property the parser exposes by construction) and runs them through the compiler. The acceptance criterion is **the meta stream contains a valid diagnostic for every rejected input, and the compiler never panics**. This catches the class of bug where the compiler crashes instead of producing a diagnostic with a stable error code.

Fuzzing converges on the meta stream as the validation surface; see [Failure reports](#failure-reports-as-the-load-bearing-surface) below.

### 4. Static-metric validator

Pure static analysis over the compiler's *own source*. Examples:

- **LCOM** (Lack of Cohesion of Methods, variants 1–4 — LCOM4's graph-connectivity formulation is the one most commonly used) on every type in the compiler.
- **Dependency-direction checks** — front-end stages may not import back-end stages; tests may import compiler internals; compiler internals may not import tests.
- **Cyclomatic complexity ceilings** per function, ratcheted downward over time.
- **Forbidden-import lists** with allow-list-with-justification escape hatches.

This validator runs without fixtures; it reads the compiler's source and rejects regressions in architectural shape. Its outputs are diagnostics in the same `Diagnostic` shape as compile errors — the framework presents them identically.

### Where the validators converge

Three of the four (assertion, mutation, fuzz) converge on the meta stream as the artifact tests assert against and as the artifact failures replay through. The fourth (static metric) is independent — it operates on source text and module graphs, not runtime state.

This convergence reinforces the framework's load-bearing decision: the **meta stream is the test framework's primary input**, with AST and other artifacts as supporting context.

## Failure reports as the load-bearing surface

When a test fails, the framework emits a structured failure report. This report — not the assertion API, not the fixture format, not the `trap` rules — is what makes the AI-writes-compiler loop work. A test that fails with "AssertionError: expected X got Y" is useless to an AI agent. A test that fails with a structured diagnostic carrying the fixture filename, the failing test name, the artifact at each compiler stage, the meta-stream replay up to divergence, and a structured account of which traps fired vs which did not is what closes the loop.

The exact shape of the report is **not yet locked**. The principles are:

1. **Structured, not rendered.** The report is a typed value (likely a `MetaEvent` variant — see [meta-substrate.md](meta-substrate.md)), not a string. Rendering is a separate concern, done by the test runner's UI for humans and by the AI client's consumer for agents.
2. **Layered.** A failure at the type-checking stage carries tokens, CST, AST, and type-checker state up to the failure point — so the agent can correlate stages.
3. **Replay-able.** Meta-stream up to divergence is included verbatim; the agent can re-run the trace.
4. **Diff-aware where applicable.** trap mismatches show declared-vs-actual side-by-side at the field level, not just "expected X got Y".

The full schema is deferred to a later pass, written alongside the diagnostics doc ([impl/README.md](impl/README.md) item 08). What is locked now is that this is **the most important design question in the framework** and the rest of the framework's surface should be designed to feed it.

## Co-evolution: which validator lands when

The framework's parts are not optional, but they do have a natural ordering tied to compiler-stage maturity:

| Compiler maturity | Required validators |
|---|---|
| Lexer exists | Assertion (over `Tokens`) |
| Parser exists | Assertion (over `Cst`, `Ast`) |
| Name resolution exists | Assertion + mutation (mutate the AST, check traps fire) |
| Type checker exists | + fuzz (grammar-driven, check no panics + meta-stream coverage) |
| Interpreter + meta substrate exist | + integration tests over `MetaStream` |
| Compiler source-stable | + static-metric validator over the compiler's own source |

The schedule is not "build the compiler, then build a test framework." It is "every compiler stage's PR includes the validator extensions that exercise it." A stage that lands without its validator extension is incomplete.

This is the structural reason the test framework appears in the implementation doc list (see [impl/README.md](impl/README.md)) implicitly under every stage's "blocked by" entry, rather than as a separate doc. **It is not a separate concern from compiler construction.**

## Bootstrap

The v0 compiler is written in Rust (see [impl/README.md](impl/README.md)). The v0 test framework cannot itself be a CkLang program — there is no compiler to run it. Two consequences:

1. **v0 framework is in Rust.** A thin harness reads `.cktest` files, splits on `# page:` and `# tests`, invokes the Rust compiler library against the virtual file system, and asserts via Rust functions. trap semantics, mutation, and fuzz are implemented in Rust.
2. **Port happens at self-hosting.** Once the CkLang compiler self-hosts, the test framework is rewritten as a CkLang program — at which point it consumes its own `Testing` effect, its own DI, its own meta substrate. Self-evolution begins: the AI writes new fixtures, the framework runs them, the meta stream feeds the loop, the AI patches the compiler. The compiler's tests are then a CkLang program testing the CkLang compiler.

The fixture format and the high-level rules (DI surface, trap semantics, four-validator structure) are designed to survive the port unchanged. The v0 Rust harness is implementation; the contract is the same on both sides of bootstrap.

## What's not in this document

Deferred to later passes:

- **The exact schema of the failure report** — see [Failure reports as the load-bearing surface](#failure-reports-as-the-load-bearing-surface). Co-designed with [impl/diagnostics.md](impl/README.md).
- **The full DI-injectable type set.** Several entries in the [DI surface table](#the-di-surface) are gated on open design decisions in [open questions](open-questions.md) (linear types, async, actor kinds, standard effect contracts). The framework can add them incrementally as the language decisions lock.
- **Mutation class catalog.** The five classes named in [Mutation validator](#2-mutation-validator) are a starting set; the full catalog grows with the compiler's expressiveness.
- **Fuzzer grammar extraction.** The parser is supposed to expose its grammar, but the precise shape of that exposure (CST node schema? a separately-maintained grammar artifact?) is deferred to [impl/parser.md](impl/README.md).
- **Static-metric thresholds and ratchets.** Concrete LCOM bounds, complexity ceilings, and dependency rules are written as the compiler's own source matures. The principle (ratchets ratchet, allow-lists require justification) is fixed.
- **Test discovery, parallelism, and reporting CLI.** These are implementation concerns for the v0 Rust harness and the eventual self-hosted runner; the contract above is independent of them.

The principles in this document are stable:

- One framework, two layers (compiler-internal + compiler-integration), sharing DI with [test fn](effects.md#writing-tests).
- Multi-file `# page:` fixtures running against a virtual file system.
- Auto-DI of compiler artifacts (`Ast`, `MetaStream`, `Diagnostics`, ...) by parameter type.
- `trap<T>` with any-order, exactly-once, structured-field matching, strict exhaustiveness.
- Four required validators: assertion, mutation, fuzz, static-metric. Co-evolving with the compiler.
- Failure reports as the load-bearing decision surface, designed first when the schema is opened.

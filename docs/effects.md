# Effects

An effect is a named bundle of side-effecting operations that a function must declare in its `effect` clause to use. Effects are the language's primary mechanism for tracking and isolating side effects — file I/O, network access, time, logging, panic, async, allocation context.

There is no umbrella `Io` effect. Each kind of side effect is its own named effect. **File code that tries to make a network call without declaring `effect Net` is a compile error.**

## Effect declarations

An effect is declared with the `effect` keyword. Its body contains operation signatures and a **mandatory** `test` block.

```
effect File {
  fn read(p: Path)            -> Bytes or FileErr
  fn write(p: Path, b: Bytes) -> Unit  or FileErr
  fn delete(p: Path)          -> Unit  or FileErr
  fn exists(p: Path)          -> Bool
  fn list(dir: Path)          -> List<Path> or FileErr

  test {
    state {
      files: Map<Path, Bytes> = Map::new()
    }

    fn read(p: Path) -> Bytes or FileErr {
      // `Map` lookup return-shape is pending (type_collections.md); the
      // contains-then-index form stays agnostic to whichever shape lands.
      match files.contains(p) {
        true  -> files[p]
        false -> FileErr::NotFound(p, "no file at " + p.to_display_string())
      }
    }

    fn write(p: Path, b: Bytes) -> Unit or FileErr {
      files.set(p, b)
    }

    fn delete(p: Path) -> Unit or FileErr {
      match files.contains(p) {
        true  -> { files.remove(p); }
        false -> FileErr::NotFound(p, "no file at " + p.to_display_string())
      }
    }

    fn exists(p: Path) -> Bool {
      files.contains(p)
    }

    fn list(dir: Path) -> List<Path> or FileErr {
      files.keys().filter((p: Path) => p.starts_with(dir)).collect()
    }

    seed fn put(p: Path, b: Bytes) -> Unit { files.set(p, b) }
    seed fn clear()                -> Unit { files.clear() }
  }
}
```

The compiler refuses an effect declaration without a `test` block. Mocks are part of the contract, not an afterthought.

This `File` declaration is a *simplified* teaching example — five operations, enough to show the `effect`/`test`/`state`/`fn`/`seed fn` machinery. The full locked `File` contract (byte/text/line read·write·append, `metadata`, directory operations, `rename`, `copy`) lives in [stdlib/effect_file.md](stdlib/effect_file.md). Note the mock **returns** its error — the `false ->` arm yields `FileErr::NotFound(...)` as the operation's result, because `read`/`delete` return `... or FileErr` and an accountable failure is *returned, not raised* ([errors.md](errors.md)). The non-empty `hint` is the error constructor's trailing argument. It inspects via `contains`-then-index since `Map` lookup's return-shape is still pending.

Effect names are PascalCase, matching the rest of the language's type-level declarations (`data`, `record`, `trait`, `actor`, `mod`).

### Operation effects vs marker effects

**Operation effects** declare a body of operations callable as `EffectName::operation(args)`. Most effects are operation effects.

**Marker effects** have no body — just a name and a `test` block. They are raised implicitly by language constructs. The only marker effect in the standard set is `Alloc<Ctx>`, which the compiler attaches to scopes that construct values.

### Overloads — the only place they are allowed

Effect declarations may overload op names; user-level functions cannot. See [syntax.md](syntax.md#overloads-in-effect-declarations) for the full rule. The carve-out exists because effects are curated capability bundles where same-name-different-signature has clear meaning. Providers (`mod X provides Foo`) must mirror every overload shape.

**This carve-out is single-use.** The only standard-effect operation that uses it is `Panic::raise` (with and without `cause`). No other standard effect overloads; new effect declarations should avoid overloads unless the same-name-different-signature reading is as obvious as it is for `raise`. The carve-out is not a general capability — it is a named exception preserved for one specific shape.

### The `Meta` effect and its default provider

The runtime ships one effect — `Meta` (see [principles.md](principles.md#the-two-substrate-runtime)) — with a **built-in default provider**, `RuntimeMeta`. Asserts and `Panic::raise` desugar into `Meta::emit(...)` calls plus conditional control transfer, so every program emits to `Meta`. Because the default is built in, `Meta` resolves with zero configuration: unlike other effects, you need not name a `Meta` provider anywhere for it to work.

To route `Meta` elsewhere — e.g. to a `HoneycombMeta` provider — name it in the environment's config (`Meta <- HoneycombMeta`). As with every effect, that choice is made once per environment, never per actor (see [Resolving an effect to a provider](#resolving-an-effect-to-a-provider)); there is no per-actor `Meta` binding.

`Meta` is the only effect with a **built-in** default provider, so it resolves even with no implementation of your own in the build. Every other effect resolves by the rules in [Resolving an effect to a provider](#resolving-an-effect-to-a-provider): its sole implementation when there is one, or the provider the environment's config selects when several exist.

## Using effects

Functions declare the effects they require in the `effect` clause. Operations are accessed via the effect's namespace with `::`:

```
fn save_log(line: String) -> Unit effect File, Time {
  ts   = Time::now()
  data = (ts.show() + " " + line).bytes()
  File::write("/var/log/app.log", data)
}
```

### Enforcement

Calling an operation whose effect is not in the row is a compile error:

```
fn save_log(line: String) -> Unit effect File {
  File::write("/var/log/app.log", line.bytes())
  Net::send(socket, line.bytes())   // ERROR
}
```

> error[E0413]: operation `Net::send` requires effect `Net`
> this function declares only `effect File`
> add `Net` to the effect row, or remove the call

### Composition

Multiple effects compose by listing — comma-separated, order-insensitive:

```
fn fetch_and_save(url: String, path: Path) -> Unit effect File, Net, Log {
  payload = Net::recv(Net::connect(url, 80))
  File::write(path, payload)
  Log::info("saved")
}
```

There is no umbrella effect. If a function does file work and network work, it says both. That visibility is the whole point.

## The `test` block

Every effect declaration must include a `test` block. Its job is to provide a working in-memory implementation that tests use automatically. It has three kinds of members:

| Member | Purpose |
|---|---|
| `state { ... }` | Internal storage for the mock; persists across operation calls within a test |
| `fn ...` | Body for each operation declared in the effect's contract |
| `seed fn ...` | Test-only API for **setup only** — seeds the mock's `state` before the code runs; never reads it back. Not part of the production contract |

The `fn` signatures in the `test` block must match the contract signatures exactly. The compiler enforces this.

## Writing tests

A test function is declared with `test fn` — the same `fn` as any other function, prefixed by the `test` keyword. There are no attributes. The name is free-form; the convention is the function under test, or `<function>_<scenario>`.

```
fn say_hello(name: String) -> Unit effect Log {
  Log::info("Hi, " + name)
}

test fn say_hello(l: Log) {
  say_hello("Vincent");
  Assert::equal(l.entries[0].message, "Hi, Vincent", "logged the greeting");
}
```

`test` and `test fn` are deliberately parallel:
- **`test { ... }`** — the test implementation block inside an `effect` (or `actor`) declaration (the mock).
- **`test fn name(...) { ... }`** — a test function that exercises code using those mocks.

### Mocks as parameters

Each test parameter is a fresh mock instance for an effect. `(l: Log, f: File)` injects independent mocks for both — state is fresh per test invocation, so tests are isolated by construction.

Inside the body:
- Calls to functions using those effects are wired to the mocks automatically. No setup ceremony.
- **Inspection** reads the mock's `state` fields directly via `.`: `l.entries`, `f.files`, `sql.statements`. There is no inspection accessor — you read the field. (Returned errors are inspected by `match`ing the call's return value, not by reading a mock field.) (Derived inspection — a filter or count over a state field — is a plain `fn` in the `test` block, not a `seed fn`.)
- **Seeding is automatic.** Any `seed fn`s declared in the mock's `test { … }` block run **first**, before the test body, populating the mock's `state` (the precedence-marker rule — `seed` is a hard keyword, locked 2026-05-28). **The test never calls a `seed fn` itself** — there is no `.seed.X` accessor pattern; setup runs before the body. To customize setup per-test-scenario, derive a mock variant: `effect ExtraTestLog with Log { test { … different seed fns … } }`, then a different test names `(l: ExtraTestLog)` — the [Custom mocks](#custom-mocks) section.

### Multiple tests per function

Distinct names:

```
test fn say_hello_normal(l: Log)  { say_hello("Vincent"); Assert::equal(l.entries[0].message, "Hi, Vincent", "greeting for a name") }
test fn say_hello_empty(l: Log)   { say_hello("");        Assert::equal(l.entries[0].message, "Hi, ", "greeting for empty name") }
```

### Custom mocks

The bundled `test` block is the default. For tests needing different mock behavior (flaky network, throttled IO, partial failures), declare a named provider. A provider is a module — the `provides Effect` clause sits on the module header and the file's top-level `fn`s implement the operations (see [modules.md](modules.md#provider-modules-mod-name-provides-effect)):

```
// File: src/Providers/FlakyNet.ck
mod FlakyNet provides Net

// top-level fns implementing Net, ... failing 30% of the time ...
```

```
// File: src/NetTests.ck
mod NetTests

test fn fetch_retries(n: FlakyNet) {
  result = fetch_with_retry("http://example.com")
  Assert::ok(result, "retry eventually succeeds against a flaky net")
}
```

The parameter's type position names the provider. `(l: Log)` reads as "give me the bundled test impl for the `Log` effect." `(n: FlakyNet)` reads as "give me this specific provider."

## Production providers

Production implementations live in separate modules that `provide` the effect. The `provides Effect` clause is part of the module header line — the file *is* the provider, and its top-level `fn`s are the operation implementations (there is no `mod X provides Effect { ... }` block; see [modules.md](modules.md#provider-modules-mod-name-provides-effect)):

```
// File: src/Providers/PosixFile.ck
mod PosixFile provides File

fn read(p: Path) -> Bytes or FileErr { ... real syscall ... }
fn write(p: Path, b: Bytes) -> Unit or FileErr { ... real syscall ... }
fn delete(p: Path) -> Unit or FileErr { ... }
fn exists(p: Path) -> Bool { ... }
fn list(dir: Path) -> List<Path> or FileErr { ... }
```

Production binaries use real providers (`PosixFile`, `TcpNet`, ...). Tests use the bundled `test` block plus any custom provider named in a test's parameters. **Effects declare the contract; modules (or actors) provide the implementation;** how a function's row resolves to one is ["Resolving an effect to a provider"](#resolving-an-effect-to-a-provider) below.

### Module providers vs actor providers

Providers come in two forms, depending on whether the implementation needs runtime state:

- **`mod X provides Effect`** — stateless or trivially-stateful providers. Pure functions implementing the contract. Examples: `mod PosixFile provides File`, `mod SystemTime provides Time`. No mailbox, no supervision, just the operations.
- **`actor X provides Effect`** — providers that need their own state, mailbox, or supervision. The actor *is* the provider; effect operations dispatch into the actor's logic. Examples: `actor RuntimeMeta provides Meta` (the meta-supervisor holds subscription tables and a buffer; see [meta-substrate.md](meta-substrate.md)), in-memory caches with eviction, connection pools.

Use `mod` when the provider could be a free function with no observable state; use `actor` when the provider's correctness depends on private state or message ordering.

## Resolving an effect to a provider

An effect name in a function's row is either the **interface** or a **concrete provider**. The two resolve differently — but neither is hidden. CkLang never silently picks an implementation for you.

**Name a concrete provider directly.** The most explicit form names the implementation in the row:

```
fn announce(line: String) -> Unit effect StdoutLog {
  StdoutLog::info(line)
}
```

`StdoutLog` *is* the implementation (`mod StdoutLog provides Log`). There is nothing to bind and no config to write — the provider is named at the call site, and the code is pinned to it.

**Name the interface and let resolution pick.** The abstract form names the effect:

```
fn announce(line: String) -> Unit effect Log {
  Log::info(line)
}
```

The compiler resolves `Log` by searching every `mod`/`actor … provides Log` in the build target:

- **Exactly one** implementation → it is used. Deterministic, no config needed.
- **Two or more** (e.g. `StdoutLog` and `FileLog`) → a **resolution error**, unless the active environment's config picks one.
- **Zero** → an error: the interface has no production implementation.

There is no case where the compiler chooses among several on its own. Resolution is forced (one impl), explicit (config), or a compile error — never a silent default.

**Config is the per-environment tie-breaker.** When several providers implement one interface, `config.{env}.ck` says which to inject in that environment:

```
// config.prod.ck
config {
  Log <- FileLog       // among { StdoutLog, FileLog }, prod writes to a file
  Sql <- PgClient      // among { SqliteEngine, PgClient }, prod talks to a server
}
```

`Effect <- Provider` reads "inject this provider for this interface, in this environment." It exists *only* to resolve the multiple-implementations case — an interface with a single implementation is never listed, because there is nothing to choose. The binding is per environment, never per actor, so within one environment an effect name still means exactly one implementation everywhere — preserving the anti-implementation-polymorphism guarantee that [name uniqueness](#name-uniqueness) makes across the program. (This is the binding that replaced the removed per-actor `uses { Effect <- Provider }` slot; see [actors.md](actors.md#effects-are-resolved-callee-driven).)

**Testing is implicit and routes through the interface.** A `mod StdoutLog provides Log` carries **no mock of its own** — `Log`'s `test {}` block is the mock for *everything* that resolves to `Log`. A test of code using either `effect Log` or `effect StdoutLog` exercises `Log`'s mock automatically: no `config.test.ck`, no binding, nothing to wire. (A provider still writes its own `test fn`s to cover its own surface — `StdoutLog` proving it really reaches stdout — but for *consumers* it inherits the interface's mock.)

The tree-search-plus-config resolution above is the binding algorithm, and it has landed. The **resolve-side table it searches** was built in the front-end by slice [C2](impl/resolution/C2-provider-table.md) (each effect → the `… provides Effect` modules, with each provider's operation-name → implementing-`fn` map; diagnostic `E0502` for a `provides` clause naming an unknown effect). The **call-site resolution** that consults it is the driver's compile-time DI: sole-impl dispatch landed with C2, and the **config tie-break** for the two-or-more case landed in slice **E1** — the driver parses the active environment's `config.{env}.ck` (default env `dev`; see [configuration.md](configuration.md)) and consults its `Effect <- Provider` bindings, emitting `E0504` when a multi-provider tie is left unbroken and `E0505` when a binding names a non-provider. What remains deferred is provider-vs-contract signature-coherence checking; the design is settled.

## Effects that compose — encapsulation

Most standard effects are **leaf effects**: their providers bottom out in the
native floor (`mod PosixFile provides File` makes syscalls; `mod TcpNet
provides Net` drives the kernel's socket API). A leaf provider uses no other
CkLang effect.

Some effects are **composed**: their providers are built *out of* other
effects. The first standard one is [`Sql`](stdlib/effect_sql.md), whose
server-side provider speaks a wire protocol using `Net`, `Async`, `Alloc`,
`Rand`, and `Log`. Composed effects raise a question leaf effects never do:
**when an effect's provider uses lower effects, do those lower effects leak
into the caller's effect row?**

They do **not**. The boundary is opaque:

1. **Contract operations are rowless.** The `fn` signatures inside an `effect
   Foo { ... }` declaration carry no `effect` clause. Every standard effect
   already follows this — `File::read`, `Net::send`, `Panic::raise` all declare
   a return type and nothing about effects. The capability *is* the effect.
2. **Providers carry the rows.** A provider's implementing `fn`s *may* declare
   an effect row — the lower effects that provider composes. The
   return/parameter/`or`-surface must still mirror the contract exactly; the
   effect row is the one thing a provider adds.
3. **Callers see only the effect.** A function that calls `Foo::op(...)` adds
   `Foo` — and only `Foo` — to its own row. The provider's sub-effects do not
   propagate. They resolve callee-driven and project-globally (the same
   resolution every effect uses), bound where the provider actually runs.

This is what lets a `Sql` caller run unchanged on an embedded backend (provider
uses `File`) or a server backend (provider uses `Net`, `Async`) — see
[stdlib/effect_sql.md](stdlib/effect_sql.md#composition-and-encapsulation). It
is **not** the umbrella-`Io` anti-pattern this document opens by rejecting: an
umbrella effect groups *unrelated* capabilities under one name so callers stop
declaring what they use; a composed effect is *one* capability whose
implementation happens to need others. `File` hiding syscalls is the same move
one level down.

### The capability budget

Encapsulation hides a provider's effects from callers. That hiding is exactly
what makes a provider a security surface: if you cannot see what a third-party
`Sql` provider does, the compiler had better bound it. A composed effect
declares its **capability budget** with a `permits` clause:

```
effect Sql permits File, Net, Async, Rand, Log {
  fn query(stmt: String, params: List<SqlValue>) -> List<Row> or SqlErr
  ...
}
```

The `permits` clause is a comma-separated list of effect names before the body
brace — the same header-clause grammar as a record's `composes` list
(`record Point composes Show, Equals { ... }`):

```
EffectDecl   ::= effect Name PermitsClause? { EffectBody }
PermitsClause ::= permits Effect (, Effect)*
```

Its meaning: **a provider of this effect may use, in its implementing functions'
effect rows, only the effects named here** (plus the always-permitted set
below). A provider whose row reaches outside the budget is a compile error.

- **`Alloc<_>`, `Meta`, and `Panic` are always permitted** and are never
  listed. The compiler auto-attaches `Alloc<Ctx>` to any constructing scope,
  `Meta` is implicitly bound in every actor, and `Panic` is the raise
  transport. A budget that had to restate them every time would be
  noise; `permits` lists only the *grantable* capabilities a budget could
  meaningfully deny.
- **No `permits` clause means leaf-only**: the provider may use the
  always-permitted set and nothing else. This is the correct default for leaf
  effects — `File`, `Net`, `Rand` declare no `permits` because their providers
  are floor primitives with no CkLang effect row to bound.
- **The budget is a ceiling, not a floor.** A provider may use fewer effects
  than permitted (the embedded SQLite provider uses only `File`); it may not use
  more.
- **Floor providers are bounded by the floor, not the budget.** A native
  provider (`mod SqliteEngine provides Sql`) has no CkLang effect row, so
  `permits` has nothing to check; native code is gated by the runtime floor's
  trust model instead.

The rationale is the supply-chain rationale that already drives
[effect-name uniqueness](#name-uniqueness). Binding a `Sql` provider grants it a
capability; `permits` bounds that capability so a malicious or buggy provider
cannot `Proc::spawn` a subprocess, read files outside its declared `File` use,
or open unrelated sockets. The capability boundary is only as good as the limit
on what sits behind it.

### Enforcement

A dedicated pass — alongside the effect-name-uniqueness pass, before
type-checking — enforces both halves of the rule:

> error[E0510]: contract operation `Sql::query` declares an effect row
>   stdlib/effect_sql.ck:12
> operations inside an `effect` declaration are rowless — the capability is the
> effect. move the effect row to the provider's implementing function.

> error[E0511]: provider `PgClient` uses effect `Proc`, outside `Sql`'s budget
>   src/Providers/PgClient.ck:40  — `effect Net, Proc, Alloc`
> `effect Sql permits File, Net, Async, Rand, Log` (stdlib/effect_sql.ck:3)
> remove the `Proc` use, or — if databases legitimately need it — widen the
> budget in the `Sql` declaration (an architectural change, reviewed as one).

Both diagnostics are errors, never warnings, and like every quality gate the
rule lives in all three layers — a `#[test]` over the effect/provider tables, a
pre-commit hook, and CI. Widening a `permits` budget is an architectural
change: it enlarges the capability every consumer of that effect implicitly
grants, so it is reviewed with the same seriousness as changing a
forbidden-import list.

## Name uniqueness

Effect names are project-globally unique. Across the entire build target — your project plus all transitive dependencies — there is **exactly one** `effect Log`, exactly one `effect File`, exactly one of every named effect. Two libraries both declaring `effect Log` is a compile error.

This is enforced in a dedicated compiler pass that runs before type-checking:

1. Collect every `effect Foo { ... }` declaration across the project and all dependencies.
2. Fail with `E0501` if any name collides. The error names both source locations.
3. The resulting flat mapping (name → declaration) is the canonical set; everything else compiles against it.

### Why this is deliberate — supply-chain security first

The primary rationale is **supply-chain security**, not just ecosystem coherence. A malicious package shipping its own `effect Log` would be invisible at call sites — operations look identical to the canonical effect — but route every log write to an attacker-controlled provider. Project-global uniqueness makes that class of effect-shaped supply-chain attack **structurally impossible**: the second declaration is a compile error, not a runtime risk.

This generalizes. Effects are the language's capability boundary; if effect names could collide, every capability boundary becomes a potential attack surface. The uniqueness rule closes that off at the front door.

The secondary rationale is ecosystem coherence. The constraint forces **unified open-source collaboration** rather than fragmentation:

- If a core effect is missing operations or has a bug, contribute the fix to it upstream — do not fork it under a new name.
- If two libraries need a `Cache` effect, they share one, even if that means agreeing on a common surface. The project that uses both must pick canonical effects.
- A third-party library cannot ship its own `effect Log` to compete with core's. It either uses core's, or picks a structurally different name (`AuditLog`, `HttpLog`).

The failure mode this prevents is a fragmented ecosystem of slightly-different `Log`, `Cache`, `Net` effects that look the same but do not compose. CkLang treats that as worse than any short-term inconvenience to library authors.

It is uncomfortable for early-stage library development. It is healthy — and safer — for a long-lived ecosystem. This is the [Closed modules](principles.md#closed-modules) principle in concrete form.

### Sample compiler output

> error[E0501]: effect `Log` is declared twice
>   first:  core/log.ck:12
>   second: third_party/audit_log/log.ck:8
> effects must have unique names across the entire project.
> if you intended to extend the core effect, add operations there.
> if you intended a different effect, rename this one (e.g. `AuditLog`).

## Standard effect set

The language commits to these effect *names* as part of the standard set. Their full operation contracts are designed per-effect; what's locked here is each effect's *role* and rough operation surface.

| Effect | Role | Operation sketch |
|---|---|---|
| `File` | File-system access (**locked**) | `read`/`write`/`append` (bytes·text·lines), `exists`, `metadata`, `list`, dir ops, `rename`, `copy`. See [stdlib/effect_file.md](stdlib/effect_file.md) |
| `Net` | Network access | `connect`, `recv`, `send`, `close` (TCP shape; full set pending) |
| `Time` | Clock and sleep (**locked**) | `now` (wall), `mono` (monotonic), `sleep`, `sleep_until`. See [stdlib/effect_time.md](stdlib/effect_time.md) |
| `Rand` | Randomness | `next_u64`, `range`, `bool` |
| `Log` | Logging (**locked**) | `trace`, `debug`, `info`, `warn`, `error`, `fatal`. See [stdlib/effect_log.md](stdlib/effect_log.md) |
| `Proc` | Subprocess, environment, signals | `env`, `args`, `exit`, `spawn_proc`, signal hooks (full set pending) |
| `Panic` | The raise transport (stack-breaking; rare in app code) | See ["Panic — the raise transport"](#panic--the-raise-transport) above |
| `Async` | Yield / delay / tick / async iteration | Operations sketched as `delay`, `yield`, `tick`, plus async iterators; **full design open — see [async-as-effect design](stdlib/effect_async.md)** |
| `Sql` | Relational database access (the first composed effect) | `query`, `execute`; `permits File, Net, Async, Rand, Log`. See [stdlib/effect_sql.md](stdlib/effect_sql.md) |
| `Alloc<Ctx>` | Marker — allocates in context Ctx | No operations (marker) |
| `Meta` | Observability substrate; implicit binding in every actor | See [meta-substrate.md](meta-substrate.md) |

Full operation contracts for `Net`, `Rand`, `Proc` are part of the standard-library design pass — see [open questions](open-questions.md). The contracts here may evolve before v1 ships. (`File`, `Log`, and `Time` are locked — see [stdlib/effect_file.md](stdlib/effect_file.md), [stdlib/effect_log.md](stdlib/effect_log.md), [stdlib/effect_time.md](stdlib/effect_time.md); `Sql`'s surface is settled per [stdlib/effect_sql.md](stdlib/effect_sql.md).)

Libraries can define their own effects. An HTTP library can declare `effect Http { ... }` with its own contract and test block, subject to the name-uniqueness rule.

## `Panic` — the raise transport

`Panic::raise` is the **raise transport**: it produces a failure that *breaks the stack*, unwinding to a `catch` or the actor supervisor. It is **not** how you produce an ordinary error — accountable errors are *returned* in an `or` union and matched (see [errors.md](errors.md)). Reserve `Panic::raise` for the genuinely unaccounted-for: a reached `unreachable()`, a catastrophic condition the runtime surfaces by raise today (`OutOfMemory`, `HardwareFault`, …), or a path not yet converted into a returned error. In well-designed code it is rare, and `effect Panic` in an application-layer row is a smell (see [errors.md](errors.md#effect-panic-is-a-smell-in-application-code)).

What travels on the raise transport:

- **Catastrophic-condition errors** (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) — each an ordinary `data X composes Error`; the runtime currently surfaces these by raise rather than return, but that is a per-call-site transport choice, not a type-level rule (locked 2026-05-28 — no `Exception::*` family; see [stdlib/type_err.md](stdlib/type_err.md#catastrophic-condition-errors));
- **`AssertViolation`** — raised by a failed `Assert::guard`; it rides the raise *transport* but is a meta-substrate observation, and does **not** add `effect Panic` (see [assert.md](assert.md));
- **a user payload you deliberately raise** rather than return — the unconverted case.

The contract:

```
effect Panic {
  /// <summary>Raise a typed payload with an AI-readable hint; never returns.</summary>
  /// <param name="payload">The error payload — what gets matched in catch arms.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  fn raise<T>(payload: T, hint: String) -> Nothing

  /// <summary>Raise with an explicit cause, for chaining outside a catch/match.</summary>
  /// <param name="payload">The payload to raise.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  /// <param name="cause">The prior error value this one chains from.</param>
  fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing

  test {
    state { last: Error or NoCause = NoCause }      // Error used as a type (existential) — see effect_panic.md
    fn raise<T>(payload: T, hint: String) -> Nothing { … }
    fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing { … }
  }
}
```

`Nothing` (the bottom type — see [types.md](types.md#the-nothing-type)) correctly models "this call never returns to its enclosing scope." `Nothing` coerces to any type, which is what makes `match` arms ending in `Panic::raise` type-check uniformly.

Two overloaded shapes exist — one with cause, one without. This is the only place in the language where overloads are allowed; see [syntax.md](syntax.md#overloads-in-effect-declarations) for the carve-out rule.

The hint parameter has type `String`, which is structurally non-empty (see [types.md](types.md#the-string-and-emptystring-types)). `Panic::raise(payload, "")` is a compile error — every raise must explain itself. This is what *errors as a first-class concern* (see [principles.md](principles.md#errors-as-a-first-class-concern)) looks like at the operation level.

### Example — a genuine raise, caught

`Panic::raise` is appropriate only when no caller could reasonably have planned for the failure. An *accountable* division-by-zero — one the caller should handle — is a **returned** error (`fn divide(a, b) -> Int or DivErr`, matched at the call site). A *supposedly-impossible* one is a raise:

```
fn checked_div(a: Int, b: Int) -> Int {
  // the caller already guaranteed b != 0; reaching the zero case is a bug
  match b {
    0 -> Panic::raise(Unreachable {}, "divisor was bounds-checked by the caller")
    _ -> a / b
  }
}

// at the top of an actor — the last line before the supervisor:
catch(e: _) { Log::error("unaccounted: " + e.hint) }
```

`catch(e: _)` is the wildcard — it binds any raised error value and reads its `hint` / `site` / `cause` (see [errors.md](errors.md#raised-panics-catch-and-why-they-should-be-rare)). The choice between *returning* `DivErr` and *raising* `Unreachable` **is** the choice of failure mode (see [principles.md](principles.md#failure-modes-and-the-observation-axis)).

See [errors.md](errors.md) for the full picture — the two transports, `match` vs `catch`, propagation, and the visibility rules for `AssertViolation` and the catastrophic-condition errors. See [stdlib/effect_panic.md](stdlib/effect_panic.md) for the standalone contract.

## `Alloc<Ctx>` — the marker exception

Allocation happens implicitly via constructor calls (`Point { x, y }`), not by an explicit function call. `Alloc<Ctx>` is therefore a marker effect with an empty body. The compiler attaches it automatically to any scope that constructs a value, parameterized by the active allocation context (the calling actor's arena by default; scoped arenas and pools via a `with` block).

```
effect Alloc<Ctx> {
  test { state {} }
}
```

Spelling `Alloc<Ctx>` at every construction site would be too pervasive. This is the one place the language picks "implicit" over "explicit" — and the cost is named in the effect row so the choice is visible.

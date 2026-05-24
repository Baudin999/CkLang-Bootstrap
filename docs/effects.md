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
      match files.get(p) {
        Some(b) -> b
        None    -> FileErr::NotFound
      }
    }

    fn write(p: Path, b: Bytes) -> Unit or FileErr {
      files.set(p, b)
    }

    fn delete(p: Path) -> Unit or FileErr {
      match files.remove(p) {
        Some(_) -> ()
        None    -> FileErr::NotFound
      }
    }

    fn exists(p: Path) -> Bool {
      files.contains(p)
    }

    fn list(dir: Path) -> List<Path> or FileErr {
      files.keys().filter((p) => p.starts_with(dir)).collect()
    }

    seed fn put(p: Path, b: Bytes) -> Unit { files.set(p, b) }
    seed fn clear()                -> Unit { files.clear() }
  }
}
```

The compiler refuses an effect declaration without a `test` block. Mocks are part of the contract, not an afterthought.

Effect names are PascalCase, matching the rest of the language's type-level declarations (`data`, `record`, `trait`, `actor`, `mod`).

### Operation effects vs marker effects

**Operation effects** declare a body of operations callable as `EffectName::operation(args)`. Most effects are operation effects.

**Marker effects** have no body — just a name and a `test` block. They are raised implicitly by language constructs. The only marker effect in the standard set is `Alloc<Ctx>`, which the compiler attaches to scopes that construct values.

### Overloads — the only place they are allowed

Effect declarations may overload op names; user-level functions cannot. See [syntax.md](syntax.md#overloads-in-effect-declarations) for the full rule. The carve-out exists because effects are curated capability bundles where same-name-different-signature has clear meaning. Providers (`mod X provides Foo`) must mirror every overload shape.

**This carve-out is single-use.** The only standard-effect operation that uses it is `Panic::raise` (with and without `cause`). No other standard effect overloads; new effect declarations should avoid overloads unless the same-name-different-signature reading is as obvious as it is for `raise`. The carve-out is not a general capability — it is a named exception preserved for one specific shape.

### The `Meta` effect and implicit default binding

The runtime ships one effect — `Meta` (see [principles.md](principles.md#the-two-substrate-runtime)) — that is implicitly bound to its runtime default provider (`RuntimeMeta`) in every actor's `uses { ... }` block. Asserts and `Panic::raise` desugar into `Meta::emit(...)` calls plus conditional control transfer; without the implicit binding, every actor would need explicit `uses { Meta <- RuntimeMeta }` boilerplate.

Override by declaring the binding explicitly:

```
actor Main {
  uses {
    Meta <- HoneycombMeta            // explicit override of the default
    File <- Providers::PosixFile
  }
  ...
}
```

`Meta` is the only effect with implicit default binding. All other effects must be bound explicitly in `uses`.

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
| `seed fn ...` | Test-only API for setup and inspection; not part of the production contract |

The `fn` signatures in the `test` block must match the contract signatures exactly. The compiler enforces this.

## Writing tests

A test function is declared with `test fn` — the same `fn` as any other function, prefixed by the `test` keyword. There are no attributes. The name is free-form; the convention is the function under test, or `<function>_<scenario>`.

```
fn say_hello(name: String) -> Unit effect Log {
  Log::info("Hi, " + name)
}

test fn say_hello(l: Log) {
  say_hello("Vincent")
  expect::equal(l.entries[0], "Hi, Vincent")
}
```

`test` and `test fn` are deliberately parallel:
- **`test { ... }`** — the test implementation block inside an `effect` (or `actor`) declaration (the mock).
- **`test fn name(...) { ... }`** — a test function that exercises code using those mocks.

### Mocks as parameters

Each test parameter is a fresh mock instance for an effect. `(l: Log, f: File)` injects independent mocks for both — state is fresh per test invocation, so tests are isolated by construction.

Inside the body:
- Calls to functions using those effects are wired to the mocks automatically. No setup ceremony.
- The mock parameter exposes its `state` fields directly via `.`: `l.entries`, `f.files`.
- Seed functions live under `.seed`: `l.seed.clear()`, `f.seed.put(path, bytes)`.

### Multiple tests per function

Distinct names:

```
test fn say_hello_normal(l: Log)  { say_hello("Vincent"); expect::equal(l.entries[0], "Hi, Vincent") }
test fn say_hello_empty(l: Log)   { say_hello("");        expect::equal(l.entries[0], "Hi, ") }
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
  expect::ok(result)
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

Production binaries use real providers (`PosixFile`, `TcpNet`, ...). Tests use the bundled `test` block plus any custom provider named in a test's parameters. Actors bind providers explicitly via their `uses { ... }` blocks — see [actors.md](actors.md#uses--binding-effects-to-providers).

**Effects declare the contract; modules provide the implementation.** Effect names are resolved project-globally (see "Name uniqueness" below); the provider-binding algorithm is still open — see [open-questions.md](open-questions.md).

### Module providers vs actor providers

Providers come in two forms, depending on whether the implementation needs runtime state:

- **`mod X provides Effect`** — stateless or trivially-stateful providers. Pure functions implementing the contract. Examples: `mod PosixFile provides File`, `mod SystemTime provides Time`. No mailbox, no supervision, just the operations.
- **`actor X provides Effect`** — providers that need their own state, mailbox, or supervision. The actor *is* the provider; effect operations dispatch into the actor's logic. Examples: `actor RuntimeMeta provides Meta` (the meta-supervisor holds subscription tables and a buffer; see [meta-substrate.md](meta-substrate.md)), in-memory caches with eviction, connection pools.

Use `mod` when the provider could be a free function with no observable state; use `actor` when the provider's correctness depends on private state or message ordering.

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
| `File` | File system access | `read`, `write`, `delete`, `exists`, `list` |
| `Net` | Network access | `connect`, `recv`, `send`, `close` (TCP shape; full set pending) |
| `Time` | Clock and sleep | `now`, `sleep` |
| `Rand` | Randomness | `next_u64`, `range`, `bool` |
| `Log` | Logging | `info`, `warn`, `error`, `debug` |
| `Proc` | Subprocess, environment, signals | `env`, `args`, `exit`, `spawn_proc`, signal hooks (full set pending) |
| `Panic` | The unified failure transport | See ["Panic — the unified failure transport"](#panic--the-unified-failure-transport) above |
| `Async` | Yield / delay / tick / async iteration | Operations sketched as `delay`, `yield`, `tick`, plus async iterators; **full design open — see [todo.md](../todo.md) item 3** |
| `Alloc<Ctx>` | Marker — allocates in context Ctx | No operations (marker) |
| `Meta` | Observability substrate; implicit binding in every actor | See [meta-substrate.md](meta-substrate.md) |

Full operation contracts for `File`, `Net`, `Time`, `Rand`, `Log`, `Proc` are part of the standard-library design pass — see [todo.md](../todo.md). The contracts here may evolve before v1 ships.

Libraries can define their own effects. An HTTP library can declare `effect Http { ... }` with its own contract and test block, subject to the name-uniqueness rule.

## `Panic` — the unified failure transport

`Panic::raise` is the *only* way to produce a non-success outcome in a CkLang program. It carries:

- typed errors (user payloads appearing in `or` surfaces),
- assert failures (special-cased `AssertFailed` payloads invisible to `or` propagation),
- and exceptions (built-in `Exception::*` payloads, also invisible to `or` propagation).

The contract:

```
effect Panic {
  /// <summary>Raise a typed payload with an AI-readable hint; never returns.</summary>
  /// <param name="payload">The error payload — what gets matched in catch arms.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  fn raise<T>(payload: T, hint: String) -> Nothing

  /// <summary>Raise with an explicit cause for chain construction outside a catch.</summary>
  /// <param name="payload">The error payload.</param>
  /// <param name="hint">A non-empty AI-readable explanation. Required.</param>
  /// <param name="cause">The previous Err in a re-raise chain.</param>
  fn raise<T>(payload: T, hint: String, cause: Err<_>) -> Nothing

  test {
    state { last: Err<_> or NoCause = NoCause }
    fn raise<T>(payload: T, hint: String) -> Nothing { … }
    fn raise<T>(payload: T, hint: String, cause: Err<_>) -> Nothing { … }
    seed fn last_err() -> Err<_> or NoCause { last }
  }
}
```

`Nothing` (the bottom type — see [types.md](types.md#the-nothing-type)) correctly models "this call never returns to its enclosing scope." `Nothing` coerces to any type, which is what makes `match` arms ending in `Panic::raise` type-check uniformly.

Two overloaded shapes exist — one with cause, one without. This is the only place in the language where overloads are allowed; see [syntax.md](syntax.md#overloads-in-effect-declarations) for the carve-out rule.

The hint parameter has type `String`, which is structurally non-empty (see [types.md](types.md#the-string-and-emptystring-types)). `Panic::raise(payload, "")` is a compile error — every raise must explain itself. This is what *errors as a first-class concern* (see [principles.md](principles.md#errors-as-a-first-class-concern)) looks like at the operation level.

### Example — a typed error path

```
data DivErr { ByZero, Overflow }

fn divide(a: Int, b: Int) -> Int or DivErr effect Panic {
  if b == 0 { Panic::raise(DivErr::ByZero, "divisor was zero") }
  a / b
}

test fn divide_by_zero(p: Panic) {
  divide(10, 0)
  match p.seed.last_err() {
    Err<DivErr> { payload, .. } -> assert(payload == DivErr::ByZero)
    NoCause                     -> Panic::raise(
                                     AssertFailed { predicate: "expected raise" },
                                     "expected Panic::raise to have fired"
                                   )
  }
}
```

In test mode, `raise` records the envelope and triggers a `TestPanic` that the runner catches. The syntax stays the same; the runtime semantics differ in test vs. production. The recorded envelope is inspectable via the bundled `test { }` mock's `seed` helpers.

See [errors.md](errors.md) for full propagation semantics, catch syntax, and the visibility rules that distinguish typed errors from asserts and exceptions.

## `Alloc<Ctx>` — the marker exception

Allocation happens implicitly via constructor calls (`Point { x, y }`), not by an explicit function call. `Alloc<Ctx>` is therefore a marker effect with an empty body. The compiler attaches it automatically to any scope that constructs a value, parameterized by the active allocation context (the calling actor's arena by default; scoped arenas and pools via a `with` block).

```
effect Alloc<Ctx> {
  test { state {} }
}
```

Spelling `Alloc<Ctx>` at every construction site would be too pervasive. This is the one place the language picks "implicit" over "explicit" — and the cost is named in the effect row so the choice is visible.

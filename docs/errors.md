# Errors

This document describes how failure flows through a CkLang program. It assumes you've read [principles.md](principles.md), especially "Errors as a first-class concern," "Failure modes and the observation axis," and "The two-substrate runtime."

The single most important sentence in this document:

> **Returning an error and raising a panic are two different things.**

An error is the *unhappy path you accounted for*. A panic is the admission that *a real, possible problem reached code that did not account for it*. They use different transports, are handled by different constructs, and mean different things to a reader. Conflating them is the mistake this document exists to prevent.

## The two questions at every call site

When you call a function that can fail, there are exactly two questions, and they have different answers:

1. **Is failure part of the return?** Then the return type is a union (`T or E`), and you **exhaustively `match`** the result. The error is a value handed back; the stack never broke.
2. **Can something be raised?** Then the function carries `effect Panic`, and you may install a **`catch`** to intercept it. The raise unwound the stack to get to you.

`match` handles returned errors. `catch` handles raised errors. **They do not overlap.** A returned error is never caught; a raised error is never matched.

| | Returned error (unhappy) | Raised error (via `Panic::raise`) |
|---|---|---|
| Produced by | `return E_value` | `Panic::raise(E_value, hint)` |
| Appears in the signature as | `or E` in the return type | `effect Panic` in the effect row |
| Reaches the caller via | the return value | stack unwinding |
| Handled by | exhaustive `match` | `catch(e: E)` |
| Propagated by | re-`return` in a match arm | re-`Panic::raise` in a catch body |
| If unhandled | **compile error** (match is exhaustive) | escalates to the actor supervisor |
| Means | "a failure I planned for" | "a failure I did not plan for" |

## An error is just data

An error is never *wrapped*. There is no `Result`, no `Err<T>` envelope, and no error-carrying `Option` or `Either` — an error is not boxed inside a success/failure container. (`Option<T>` exists as an ordinary nullable — see [types.md](types.md#generics) — but errors do not ride inside it.) An error is an ordinary `data` value (see [types.md](types.md#data-declarations)), returned directly in a union. You declare it like any other sum type:

```
data TaskErr composes Error {
  NotFound(i64),     // the id is caller-actionable — kept as a payload
  Backend,           // bare: the store's message goes in the hint, the cause in `cause`
}
```

You produce one by returning it, and you carry it in the return type with `or`:

```
fn complete(id: i64) -> Task or TaskErr {
  match store.get(id) {
    t: Task -> t with { done: true }
    None    -> return TaskErr::NotFound(id, "no task has id " + Show::show(id))
  }
}
```

`-> Task or TaskErr` is the return type: the function yields a `Task`, **or** a `TaskErr`. That is the whole error mechanism for the unhappy path — a union return type and `return`.

### Every error value carries a hint, a site, a stacktrace, and a cause

Although an error is "just data," a type becomes an error by `composes Error` (see [types.md](types.md#errors-are-data) and [stdlib/type_err.md](stdlib/type_err.md#the-error-trait)), which contributes four fields beyond its declared payload:

| Field | Supplied by | Purpose |
|---|---|---|
| `hint` | the author, at the construction site | A non-empty, AI-readable explanation of *why* this happened |
| `site` | the compiler | The `file:line:col` where the error was created |
| `stacktrace` | the runtime | A **snapshot** of the call stack captured *at creation* — see below |
| `cause` | the runtime | The error being handled when this one was created, or `NoCause` |

The author supplies *meaning* (the `hint`); the system supplies *navigation* (`site`, `stacktrace`, `cause`). The `hint` is the **trailing argument** to the error constructor and is typed `String`, which is structurally non-empty (see [types.md](types.md#the-string-and-emptystring-types)) — so `TaskErr::NotFound(id, "")` does not type-check. There is no path to a hintless error. The remaining three fields are filled automatically; you never write them.

Read them off any error value by name:

```
match complete(id) {
  t: Task    -> render(t)
  e: TaskErr -> Log::error(e.hint + " at " + Show::show(e.site))
}
```

> **The stacktrace does not require unwinding.** It is captured at the moment the value is created, the way a snapshot backtrace works — so a *returned* error carries a full stacktrace even though nothing unwound. Richness is a property of the error value, independent of whether it travels by return or by raise. Stacktraces stop at the actor boundary; cross-actor causal chains are reconstructed from the meta-substrate's `MessageSent` / `MessageReceived` events sharing a `TraceId` (see [meta-substrate.md](meta-substrate.md)).

## Returned errors: exhaustive `match`, explicit propagation

A function whose return type is `T or E` hands back a value that is *either* a `T` or an `E`. The caller **must** account for both — `match` is exhaustive, and a missing arm is a compile error pointing at the union:

```
fn show_one(id: i64) -> String effect Log {
  match complete(id) {
    t: Task            -> render(t)
    TaskErr::NotFound(_) -> "(no such task)"
    TaskErr::Backend(_)  -> "(store unavailable)"
  }
}
```

Errors **do not propagate on their own.** There is no `?`-style operator and no implicit subtyping that floats an error up the call chain. If you want to pass an error to *your* caller, you say so, by re-returning it in a match arm:

```
fn label(id: i64) -> String or TaskErr {
  match complete(id) {
    t: Task    -> "task: " + t.title
    e: TaskErr -> return e          // propagate: adds `or TaskErr` to this signature
  }
}
```

This is the rule from [principles.md](principles.md#failure-modes-and-the-observation-axis) made concrete: handling and propagation are both **explicit**. The `or` set in any signature lists exactly the errors that the function chose to pass on — nothing leaks into it silently, and nothing leaks out of it silently.

### Converting one error into another

A boundary that sits over a lower layer matches the lower error and returns its own:

```
fn add(title: String) -> Task or TaskErr effect Sql {
  let rows = match Sql::query(
    "INSERT INTO todos (title, done) VALUES (?, 0) RETURNING id, title, done",
    [SqlValue::Text(title)]
  ) {
    rs: List<Row> -> rs
    e:  SqlErr    -> return TaskErr::Backend(e.hint, "could not add task")
  };
  match rows {
    [r, ..] -> decode_task(r)
    []      -> return TaskErr::Backend("empty result", "insert returned no row")
  }
}
```

When you construct `TaskErr::Backend(...)` inside the `e: SqlErr` arm, the runtime sets the new error's `cause` to `e` automatically — the chain back to the original `SqlErr` is preserved without you threading it by hand. The effect row is just `Sql`: nothing is raised, so there is no `Panic`.

## Raised panics: `catch`, and why they should be rare

`Panic::raise(payload, hint)` is the other transport. It **breaks the stack** — the function does not return a value; its contribution to the result is `Nothing` (see [types.md](types.md#the-nothing-type)). The runtime unwinds frame by frame, running `defer`s, until it reaches a matching `catch` or the actor's supervisor.

```
fn parse_config(raw: String) -> Config effect Panic {
  match validate(raw) {
    c: Config -> c
    Invalid   -> Panic::raise(Unreachable {}, "validate() already checked this")
  }
}
```

A function that can raise carries `effect Panic` in its effect row. The raised payload types are **not** enumerated in the signature — unlike returned errors, raises are not part of the typed return surface. `effect Panic` is the whole signal: "a panic can originate here."

### `catch` — type-directed interception of raises

`catch(e: T) { ... }` installs a handler for raised payloads of type `T`, applicable to raises that happen *after* it within the enclosing lexical scope. It binds the error value directly — `catch(e: SqlErr)`, **not** `catch(e: Err<SqlErr>)`; there is no envelope wrapper.

```
fn run(p: Path) -> Unit effect File, Log, Panic {
  catch(e: FileErr) { Log::error("file: " + e.hint) }
  let f = File::open(p)         // if File::open could raise FileErr, this catch sees it
  defer f.close()
  f.write("data")
}
```

Inside the catch body, `e.hint`, `e.cause`, `e.stacktrace`, and `e.site` are the fields described above. A catch can:

- **Resolve** the raise (log, return a default, `return` a value);
- **Convert** it to a returned error — `catch(e: SqlErr) { return TaskErr::Backend(e.hint, "store down") }` — which is the boundary pattern that turns a raise into the accounted-for return lane;
- **Re-raise** it — `catch(e: DbErr) { Panic::raise(e) }` — to propagate the panic further up, for the genuinely unconvertible case.

Catches are **non-exhaustive**: you catch what you choose to, and anything uncaught escalates to the supervisor. This is the opposite of returned errors, where exhaustiveness is mandatory — and the asymmetry is the point.

#### Layered specificity, lexical scoping, no resumption

- **Best match wins.** `catch(e: FileErr::NotFound)` is more specific than `catch(e: FileErr)`, which is more specific than the wildcard `catch(e: _)`. Overlap at the same specificity is a compile error.
- **Lexically closest wins.** An inner block can install a handler that shadows an outer one for the same type; the inner scope terminating on a caught raise does not abort the outer scope.
- **No anonymous catch.** `catch(e)` without a type is forbidden; every catch names a payload type or the wildcard `_`. Muffling the compiler is not allowed.
- **No resumption.** After a catch body completes, execution resumes at the *end of the catch's lexical scope* — not at the failing expression. There is no algebraic-effects-style "supply a replacement value and continue at the raise site." Resumption is easy to add later and impossible to remove; v1 omits it.

## "Great design": drive raises to zero

The two transports are not equals. The discipline that makes a CkLang program good is:

> **Model every failure that *can* happen as a returned error, and trap every raise at its boundary, converting it into a returned error. Ideally, nothing is raised in application code.**

The reasoning:

- An **error** is a failure you *named* — `NotFound`, `Backend`, `Timeout`. You put it in a return union and the compiler forces every caller to match it. The failure is part of the design.
- A **raise** is a failure you *did not* name. It is, by definition, the gap — the case you didn't model. A raise reaching the supervisor is not normal flow; it is a defect, and the fix is to go add the error you forgot, converting the raise into a matched return.

This is why the stdlib's own fallible operations **return** their errors rather than raising them: a database being down or a file being missing is an accountable, nameable possibility, so `Sql::query` returns `List<Row> or SqlErr` and you match it (see [effects.md](effects.md), [stdlib/effect_sql.md](stdlib/effect_sql.md)). Raises remain for `assert` failures, catastrophic-condition errors (`OutOfMemory`, `HardwareFault`, `Unreachable`, …) that the runtime currently surfaces by raise rather than by return, and the shrinking set of paths a program has not yet converted into named, returned errors.

### `effect Panic` is a smell in application code

It follows that `effect Panic` appearing in an application-layer or boundary signature is a **detectable signal** that a raise has not been converted into a returned error. Well-designed code keeps `effect Panic` confined to the lowest layers (the native floor, the runtime). An app-layer function still carrying `effect Panic` is a candidate finding for a compiler/meta quality gate, in the same spirit as CkLang's other architectural contracts ([principles.md](principles.md#quality-rules-non-negotiable)). (The exception is `assert`, which does **not** contribute `effect Panic` — see below.)

## Asserts off the `or` surface

There is **no static "tags forbidden in `or`-surface" rule** (locked 2026-05-28 — see [stdlib/type_err.md](stdlib/type_err.md#catastrophic-condition-errors)). Catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …) are ordinary `data X composes Error` types; the runtime *currently* surfaces them by raise rather than return, but that is a per-call-site transport choice, not a property of the type. A user `try_alloc` returning `T or OutOfMemory` would be entirely well-typed.

**`assert` is a different axis entirely** — it is a meta-substrate *observation*, not a returned error and not (for the soft forms) a raise (see [assert.md](assert.md) and [stdlib/effect_assert.md](stdlib/effect_assert.md)). Soft asserts (`Assert::check`, `Assert::equal`, …) emit a `MetaEvent` and continue. `Assert::guard` is the one fatal form: on failure it raises an `AssertViolation` through the Panic transport (caught as `catch(e: AssertViolation)` or trapped by the test runner). `AssertViolation` rides the meta/assert axis — it does not appear in any function's `or` surface because of how the meta layer is wired, not because of any type-level rule about a forbidden family.

`assert` is special in one further way: **even `guard`'s raise does not contribute `effect Panic` to its function's effect row.** A guard validating runtime data is an invariant observation, not a raise path — and keeping it out of the effect row is what lets `effect Panic` mean precisely "an explicit, non-assert `Panic::raise` lives here," so the "drive raises to zero" gate can actually reach zero.

## Defer and cleanup

`defer` runs its body when the enclosing scope ends, on every exit path — normal return, returned-error return, or raised-panic unwind. It is the language's cleanup guarantee.

```
fn save(p: Path, c: String) -> Unit or FileErr effect File {
  let f = match File::open(p) {
    h: File   -> h
    e: FileErr -> return e
  };
  defer f.close()
  match f.write(c) {
    Unit       -> ()
    e: FileErr -> return e
  }
}
```

Cleanup is satisfied by the *call* to `close()`, not by its success. If `f.close()` itself returns an error you care about, match it in the defer body. Resources whose lifetime equals the actor's are released by actor death instead; see [types.md](types.md#actor-bounded-resources).

## Returns and precedence

A function commits to exactly one result. **The first `return` reached during execution wins;** later `return`s (including from `defer` bodies) still run their side effects but their values are subordinate. A function's last expression is its implicit return, type-checked against the declared return type the same as an explicit `return` — there is no silent discard of a trailing value (see [syntax.md](syntax.md#statements)). `Nothing` coerces into any return type, so a trailing `Panic::raise` satisfies any signature; nothing else coerces into `Unit`. A `defer` body cannot be the implicit return.

## Errors and the meta-substrate

Every `Panic::raise` emits a `MetaEvent::PanicRaised` to the meta-substrate (see [principles.md](principles.md#the-two-substrate-runtime)) carrying the full error value — hint, site, stacktrace, cause. Because raises are meant to be rare and significant, a `PanicRaised` event is a high-signal record: it marks a path that escaped the return lane. Returned errors flow as ordinary values and are visible wherever the program inspects them; they are not separately emitted in v1. This is the observability half of "drive raises to zero": the AI subscribing to the substrate sees every raise as exactly the kind of unaccounted-for event worth investigating.

## See also

- [principles.md](principles.md#failure-modes-and-the-observation-axis) — the failure-modes-and-observation taxonomy this document implements.
- [types.md](types.md#errors-are-data) — `data` declarations, the error value's fields, `Nothing`, `Unit`.
- [effects.md](effects.md#panic--the-raise-transport) — the `Panic` effect contract.
- [assert.md](assert.md) — asserts as meta-substrate observations (soft asserts + `Assert::guard`).
- [stdlib/type_err.md](stdlib/type_err.md) — `NoCause`, `Frame`, `SourceLoc`, `AssertViolation`, and the catastrophic-condition errors (`OutOfMemory`, `Unreachable`, `HardwareFault`, …).

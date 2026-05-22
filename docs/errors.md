# Errors

This document describes how errors flow through a CkLang program: where they come from, how they propagate, how they are caught, and how they relate to the language's other failure primitives (`assert`, `Panic` for exceptions). It assumes you've read [principles.md](principles.md), especially "Errors as a first-class concern," "Four failure modes, four primitives," and "The two-substrate runtime."

## Two slots

CkLang has a strict separation between *what a function produces* and *what a function does*:

- **Return type** — every value the function can produce, including success and possible panic payloads, joined with `or`.
- **`effect` clause** — every ambient capability the function uses (file system, network, time, panic, log, etc.).

```
fn handle(conn: Conn) -> Unit or Proto effect Net, Panic { ... }
```

`Unit or Proto` is the return type: success is `Unit`, or the function may raise a `Proto` payload. `Net, Panic` is the effect row: this function does network operations and may panic.

This separation kills the `Result<Option<Future<T>>>` nesting other languages suffer from. Errors are not wrapped; options are not wrapped; async is not wrapped. Composition is union, never nesting.

## Errors are typed `Panic` payloads

There is no `Result` type. Errors are union members in the return type, joined with `or`:

```
fn login(u: String, p: String) -> Sess or AuthErr or DbErr effect Db, Time, Panic { ... }
```

The `or AuthErr or DbErr` clauses name the **panic-payload surface** — the set of payload types this function can raise via `Panic::raise`. They are not return-value variants in the traditional sense; they are the typed lane of the panic mechanism. (See [effects.md](effects.md#panic--the-unified-failure-transport) for the `Panic` effect's full contract.)

To produce an error, call `Panic::raise` with the typed payload and a non-empty hint:

```
if user is None {
  Panic::raise(AuthErr::NotFound, "no user matched the username")
}
```

The compiler tracks that this function can raise `AuthErr` and verifies that callers handle the payload or include it in their own panic surface.

## The `Err<T>` envelope

Every raised payload travels wrapped in an `Err<T>` envelope (see [types.md](types.md#the-errt-envelope)). The runtime shape of the envelope at the point of catch looks like this (**illustration only — `Err` values are not constructed by hand**; `Panic::raise` produces them):

```
Err {
  payload:    AuthErr::NotFound,
  hint:       "no user matched the username",
  cause:      NoCause,
  stacktrace: [ ... captured at the raise site ... ],
  site:       <login.ck:42:5>,
}
```

The envelope is what `catch` operates on. The split between user-supplied fields (`payload`, `hint`, `cause`) and system-supplied fields (`stacktrace`, `site`) is mandatory: an empty hint does not type-check; a missing stacktrace is impossible by construction.

## Implicit propagation by subtyping

When a callee raises a payload type that is in the caller's panic surface, propagation is implicit. The assignment binds the success value; raises propagate up.

```
fn login(u: String, p: String) -> Sess or AuthErr or DbErr effect Db, Time, Panic {
  user = Db::find(u)               // Db::find raises DbErr; propagates
  verify(p, user.hash)             // verify raises AuthErr; propagates
  mksess(user, Time::now())        // implicit return: Sess
}
```

If a callee raises a payload type *not* in the caller's surface, that is a compile error:

> error[E0231]: cannot propagate `NetErr` from `Db::find` on line 4
> the enclosing function declares panic surface `Sess or AuthErr or DbErr`
> add `or NetErr` to the return type, or handle locally with `catch`

## Three visibility tiers for payloads

Not every Panic payload appears in the `or` surface. The four failure modes (see [principles.md](principles.md#four-failure-modes-four-primitives)) produce three categories of payload, and the type system tracks them with different rules:

| Payload | In `or` surface? | Caught by | Notes |
|---|---|---|---|
| User error types (`DbErr`, `AuthErr`, …) | **yes** | `catch(e: Err<T>)` for the specific type, or wildcard | normal subtyping rules; propagation is enforced |
| `AssertFailed` (from `assert(p)`) | **no** — never | `catch(e: Err<AssertFailed>)` or wildcard `catch(e: Err<_>)` only | compiler special-cases as invisible to propagation |
| `Exception::*` (catastrophic, built-in) | **no** — never | wildcard catch or supervisor only | compiler special-cases as invisible to propagation |

The visibility distinction encodes the "errors vs invariants vs exceptions" categorical split from the four-failure-modes principle. User-typed errors must be acknowledged in every caller's signature; asserts and exceptions don't pollute every chain.

## `catch` — type-directed handling

`catch(e: Err<T>) { ... }` registers a handler at the point of declaration, applicable to errors raised after it within the enclosing lexical scope. The shape is the same as `defer`'s — declare once, handles everything matching that comes after.

```
fn login(u: String, p: String) -> Sess effect Db, Time, Log, Panic {
  catch(e: Err<DbErr>)   { Log::error("db down: "   + e.hint); return guest() }
  catch(e: Err<AuthErr>) { Log::error("bad creds: " + e.hint); return guest() }

  user = Db::find(u)
  verify(p, user.hash)
  mksess(user, Time::now())
}
```

Both error types are *subtracted* from the panic surface because they are handled here. The signature is just `-> Sess` even though inner code can raise `DbErr` or `AuthErr`.

The catch binds the entire envelope `Err<T>`, not just the payload. Inside the catch body:

- `e.payload` is the typed value the program raised.
- `e.hint` is the non-empty AI-readable explanation.
- `e.cause` is the previous error in a re-raise chain, or `NoCause`.
- `e.stacktrace` is the captured stack at the raise site.
- `e.site` is the source location.

## Layered specificity

Catches form a hierarchy. Best-match wins. Overlap at the same level of specificity is a compile error.

```
catch(e: Err<FileErr::NotFound>) { ... }   // most specific — one variant
catch(e: Err<FileErr::DiskFull>) { ... }   // another specific variant
catch(e: Err<FileErr>)           { ... }   // less specific — the whole union
catch(e: Err<_>)                 { ... }   // wildcard — any payload type
```

If a call raises `FileErr::NotFound`, the first arm runs. If it raises `FileErr::Interrupted`, the third arm runs (since `Interrupted` is a `FileErr` variant but not listed specifically). If something *not* a `FileErr` is raised, the wildcard catches.

## The wildcard catch — `catch(e: Err<_>)`

`Err<_>` matches any payload type. It is the only way to catch:

- `AssertFailed` events (they never appear in the `or` surface, so no typed catch can name them as part of a contract)
- `Exception::*` payloads (same)
- Any user error type without naming it specifically

The wildcard is the **untyped lane** — last resort before the actor supervisor takes over. Use it for top-of-actor catch-alls that log and continue, or that escalate after recording context:

```
catch(e: Err<_>) {
  Log::error("unhandled: " + e.hint)
  // The Meta substrate already saw this; supervisor will see the panic if we re-raise.
}
```

## Lexical scoping

A catch applies only to errors raised *after* its declaration, within the enclosing scope. Different blocks can install different handlers for the same payload type, and the **lexically closest catch wins**:

```
fn handler(conn: Conn) -> Unit effect Net, Log, Panic {
  catch(e: Err<NetErr>) { Log::warn("outer: " + e.hint) }            // outer

  req = Net::recv(conn)              // outer catch applies here

  {
    catch(e: Err<NetErr>) { Log::warn("write phase: " + e.hint) }    // shadows outer
    Net::send(conn, response(req))   // inner catch applies here
  }

  Log::info("post-write cleanup")    // still runs even if write raised — inner caught
}
```

When the inner catch handles a raise, execution resumes at the end of the inner block; the outer code continues normally. **An inner scope terminating because of a caught error does not abort the outer scope.**

## Rule of thumb for catch placement

- **Distinguish by variant** when the *cause* of the error matters (`NotFound` vs `DiskFull`).
- **Distinguish by scope** when the *phase* of the error matters (during open vs during write).
- Both compose; pick whichever expresses the actual structure of the failure.

## No anonymous catch-all

`catch(e)` without a type is forbidden. Every catch must name a payload type or wildcard. Anonymous catches degrade compiler error messages and let errors silently disappear. The compiler exists to tell us what can fail; we do not muffle it.

The `Err<_>` wildcard is **not** an anonymous catch — it explicitly names the wildcard payload type. It is the deliberate untyped lane.

## Multiple errors and multiple catch invocations

A catch is a handler. When an error matches it, the body runs. The same catch can fire multiple times during a single function exit — for example, when the main body raises and a defer's cleanup also raises.

```
fn save(p: Path, c: String) -> Unit effect File, Log, Panic {
  catch(e: Err<FileErr>) { Log::error("file: " + e.hint) }
  f = File::open(p)
  defer f.close()
  f.write(c)                          // may raise FileErr::Write
}
```

If `f.write` raises `FileErr::Write` and the deferred `f.close()` also raises `FileErr::Close`:

1. `f.write` raises. The catch fires, logs `"file: <write hint>"`.
2. Execution resumes at end of catch's scope (end of function).
3. Defer runs. `f.close()` raises `FileErr::Close`.
4. The catch fires *again*, logs `"file: <close hint>"`.
5. Defer scope ends. Function returns Unit.

No suppression. No double-throw termination. Two errors, two log entries.

## Returns and precedence

A function commits to exactly one return value. **The first `return` reached during execution wins.** All subsequent `return`s are ignored.

When a catch body executes `return value`, the function commits to that value at the first invocation. Later catch invocations or defer bodies may still run — their side effects happen — but their `return`s are silently subordinate to the committed value.

In `-> Unit` functions, no `return` is required. The function exits with `Unit` naturally, including after catches that log without returning. Bare `return` (no value, for early exit) is permitted in `-> Unit` functions.

A function's last expression is its **implicit return** if no explicit `return` was reached. A `defer` body cannot be the implicit return. The implicit return is type-checked against the declared return type the same as an explicit `return value` — there is no "silently discard the trailing value when the function returns `Unit`" rule (see [syntax.md](syntax.md#statements) for the example and remediation). `Nothing` coerces into any declared return type; nothing else coerces into `Unit`.

## Defer and catch

`defer` is, semantically, a syntactic guarantee: this code runs when the enclosing scope ends, regardless of success or raise path. It is the language's way of *gluing* and *mandating* execution on exit.

Defers can themselves raise. Errors from defer bodies propagate to catches in scope the same as errors from the main body:

```
fn save(p: Path, c: String) -> Unit effect File, Log, Panic {
  catch(e: Err<FileErr>) { Log::error("file: " + e.hint) }
  f = File::open(p)
  defer f.close()                     // close() may raise FileErr
  f.write(c)
}
```

This is legal even if `f.close()` declares `or FileErr`. If close raises inside the defer, the surrounding catch fires.

A defer body can itself contain `return value`, which participates in the first-return-wins precedence. In practice defers rarely return; their role is side-effecting cleanup that the language forces to run on scope exit.

## Resource cleanup

Resources (`File`, `Socket`) live inside the actor that opens them — see [Actor-bounded resources](types.md#actor-bounded-resources). Two cleanup mechanisms apply:

1. **Actor death.** When an actor terminates, its `despawn` runs and the runtime releases the resources it held. This is the ultimate cleanup; nothing escapes the actor.
2. **`defer`.** For resources whose lifetime is shorter than the actor's, `defer` runs cleanup on every exit path of the enclosing scope:

```
f = File::open(p)
defer f.close()
f.write(content)
```

Cleanup is satisfied by the *call* to `close()`, not by its success. If `close()` raises, a catch handles the error; the bookkeeping is already discharged.

Whether `defer`-or-explicit-close is **required** by the compiler at the value's declaration site, or whether reliance on actor death is permitted, is the remaining sub-question on the resource model — see [todo.md](../todo.md) item 6.

## No resumption

After a catch body completes, execution resumes at **the end of the catch's lexical scope**. It does not resume at the failing expression. There is no algebraic-effects-style "produce a replacement value, continue at the call site" mechanism.

Decided and intentional: resumption is powerful but it makes control flow non-local in a way that hurts both human readers and AI generation. Adding resumption later is easy; removing it later is impossible.

## Errors and the meta-substrate

Every `Panic::raise` emits to the meta-substrate (see [principles.md](principles.md#the-two-substrate-runtime)). The `Err<T>` envelope is the program-substrate value; a corresponding `MetaEvent::PanicRaised { err: Err<_> }` is the meta-substrate view. AI agents subscribing to the meta stream see every raise — caught and uncaught alike — as part of the program's runtime behavior.

This is why the envelope is rich and mandatory: every error in the system is also a record in the AI's understanding of what the program does.

## Assert failures and exceptions

Both `assert(p)` and exception-class panics (e.g., out-of-memory) emit to the meta-substrate the same way, and are caught the same way (`catch(e: Err<AssertFailed>)`, `catch(e: Err<Exception>)`, or wildcard `catch(e: Err<_>)`). What distinguishes them from declared errors is purely the visibility-tier rule above — they don't propagate through `or` surfaces, so callers never have to declare them.

See [assert.md](assert.md) for the assertion-specific semantics.

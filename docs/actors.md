# Actors

Actors are the unit of execution in CkLang. Every program is a hierarchy of actors that communicate over typed channels and run under a runtime-managed supervisor tree. There is no bare `main` function — the entry point is `actor Main`.

This is a strong architectural commitment, taken because:

- All non-pure code runs inside an actor — the execution context the runtime supplies effect providers to.
- Concurrency is structured by construction — no detached threads, no orphaned tasks.
- Failure isolation comes for free: a crashing actor does not take its siblings down.
- HTTP, observability, and supervision are first-class language concerns, not framework concerns.

## The actor slot model

An actor is a typed bag of named slots. The runtime introspects which slots an actor declares and scales itself accordingly.

| Slot | Purpose | Required? |
|---|---|---|
| `state { ... }` | Per-actor state, same shape as in [effects](effects.md) | optional |
| `spawn(...) -> Unit` | One-time initializer | required |
| `receive<T>(msg) -> Unit effect …? concurrency N? { ... }` | Typed mailbox handler — one block per accepted message type; carries the same optional return-type + effect-clause tail as every fn-shaped slot (MA2b), plus the `concurrency N` mailbox-depth tail clause (D2 — see below) | optional |
| `get` / `post` / `put` / `patch` / `delete` / … `(req, …) -> Response` | Per-verb HTTP endpoint handlers; the actor carries one `const path` (see [http-routing.md](http-routing.md)) | optional |
| `despawn() -> Unit` | Cleanup before destruction | optional |
| `test { ... }` | Bundled test implementation | required |
| `const name = expr` | Compile-time constants at the actor root | optional (**does not parse today** — the §2a desugar has no target for an actor-scope `const`; every form, `lifetime`/`supervise`/`path`/plain, is **E0307**, T7 2026-08-11) |

Users may declare their own functions inside an actor; they become internal helpers callable only from within the actor.

## Actor lifetime

> **Unwritable today** (T7, 2026-08-11): `const lifetime` does not parse — an
> actor-scope `const` has no §2a desugar target and is refused outright
> (**E0307**, `ck_load::desugar::collect_fn_members`), verified standalone.
> This chapter describes the intended surface; nothing below runs.

`const lifetime` declares how many instances of an actor exist and how long each lives. It is one of the constants at the actor root, alongside [supervise](#supervision) and (for HTTP actors) `path`.

```
actor Worker {
  const lifetime = Bound
  ...
}
```

| Lifetime | Cardinality | Lives until |
|---|---|---|
| `Ephemeral` | many concurrent | `spawn` (and any further work in `receive` / HTTP slots) completes; then it terminates |
| `Singleton` | exactly one across the whole program | program exit |
| `Bound` | many concurrent, each tied to one parent | its spawning actor terminates; then it dies with the parent |

The defaults:

- `Main` defaults to `Singleton` — exactly one `Main` per program. There is no syntax to override Main's lifetime.
- All other actors default to `Ephemeral`. Long-lived behavior is opt-in.

Lifetime and slots are orthogonal: the slot configuration (`receive`, HTTP verb slots) determines an actor's *behavior*; the lifetime declares *persistence and cardinality*. An `Ephemeral` actor with a `receive` slot processes its mailbox until it chooses to `stop()`, then terminates. A `Singleton` with no `receive` runs its `spawn` once at program start and lives until exit (useful for actors that exist solely to be reached via an HTTP slot).

Lifetime interacts with supervision (see [Supervision](#supervision)): a `Singleton + Permanent` is always-on with restart; an `Ephemeral + Temporary` is the fire-and-forget shape. Not every combination is meaningful — `Ephemeral + Permanent` ("restart this thing that's designed to die immediately") is a compile error. The full combination matrix is part of the open sub-questions in [actor lifetime](#actor-lifetime).

### Open sub-questions

The following sub-questions are tracked under [actor lifetime](#actor-lifetime) and are not yet locked:

- The exact return-type shape of `Type::spawn(args)` per lifetime — in particular how an `Ephemeral` actor returning a non-`Unit` value exposes its result (likely `Future<T>`, the Task shape).
- How `Singleton` cardinality is enforced — compiler-checked (preferred, matches the [closed-modules](principles.md#closed-modules) discipline) or runtime-panic on second spawn.
- The exact parent-coupling semantics of `Bound` — does the child auto-die when the parent terminates? Auto-restart with parent under the supervisor? How does this interact with `supervise` policy?

The lifetime framework is fixed; these three sub-questions are the remaining surface.

## Minimal program

```
actor HelloWorld {
  spawn() -> Unit effect Log {
    Log::info("Hello, world")
  }

  test {}
}

actor Main {
  spawn() -> Unit {
    HelloWorld::spawn()
  }

  test {}
}
```

`Main` is the entry actor. The runtime spawns it when the program starts; `Main`'s `spawn` runs once, kicks off `HelloWorld`, and — since `Main` has no `receive` or HTTP slot — terminates. `HelloWorld` does its work and terminates too. The program exits when all actors are dead.

## State

```
actor Counter {
  state {
    count:        Int     = 0,
    last_updated: Instant = Instant::epoch(),
  }
}
```

The `state` block declares the actor's persistent storage across handlers. Fields support defaults the same way records do. State is private to the actor — nobody outside can read or write it directly. Messages are the only interface.

Inside the actor, state fields are read by bare name (`count`) and mutated in place with `with mut`: `count with mut count + 1` ([syntax.md](syntax.md#mutation-with-and-with-mut)).

### Actor state is mutable — the deliberate carve-out

Records ([records.md](records.md)) are immutable: updating a record produces a *new* value via `with` (copy). An actor's `state { ... }` is **`uniq`** — mutable-unique, like a `let mut` local or a `Buffer` ([impl/memory-model/capabilities.md](impl/memory-model/capabilities.md)) — so its fields are mutated in place with `with mut`, the language's single mutation operator. There is no bare-`=` reassignment carve-out; `state` is not a special syntax, just a `uniq` binding.

```
record Counter   { count: Int }     // immutable: count2 = c with { count: c.count + 1 }
actor  Counter { state { count: Int = 0 } ; ... }   // uniq: count with mut count + 1
```

What makes the in-place mutation sound is the actor isolation boundary — `state` is touched by one receive at a time, so it is race-free by construction, which is exactly why an actor's `state` carries the `uniq` capability. Outside an actor (in records, in module-level data, in mock `state` blocks within `test { }`, which follow the same `uniq` rule), the same operator applies: `with` copies an `imm` value, `with mut` mutates a `uniq` one. The single mutability rule across the language: **`with mut` mutates a `uniq` binding in place (actor/mock `state`, `let mut`, buffers); everything else is `imm`, copied with `with`.**

## Effects are resolved callee-driven

An actor does **not** declare or bind the effects it uses. Its effect set is *computed*: read off the effect rows of its slots (`spawn` / `receive` / HTTP verb slots / `despawn`) and everything they transitively call. If `spawn` calls a function declaring `effect Log`, the actor needs `Log` — without restating it.

```
actor Counter {
  state { count: Int = 0 }

  spawn() -> Unit effect Log, Time {   // the effect set is on the slots, not a uses block
    count = count + 1
    Log::info("started at " + Time::now().show())
  }
}
```

*Which* implementation runs is resolved per effect, not per actor. An effect named in a slot's row resolves to its **sole** implementation, or — when several exist (a stdout `Log` vs. a file `Log`) — to the one the environment's `config.{env}.ck` selects. The choice is made once per environment, never per actor, so a single effect name can never mean two implementations in two places. There is no per-actor binding slot; binding, *when there is a choice to make at all*, lives in config via `Effect <- Provider`. The full rules — naming a concrete provider directly vs. naming the interface, the tree-search, and the config tie-breaker — are in [effects.md](effects.md#resolving-an-effect-to-a-provider).

In tests, every effect an actor's slots pull in resolves to the effect's bundled `test { }` mock automatically — no `config.test.ck`, no wiring. To customize a mock without touching production, derive a test-only effect (`effect ExtraTestLog with Log { test { ... } }`) and name it as a test parameter — see [effects.md](effects.md#custom-mocks). The per-actor `uses { Effect <- Provider }` slot was removed; per-environment provider selection is settled (tree-search + config), with implementation deferred to runtime R6 (see [open-questions.md](open-questions.md)).

## `spawn`

`spawn` runs exactly once when the actor is created. Use it for initialization that depends on effects or for kicking off other actors:

```
actor Counter {
  state { count: Int = 0 }

  spawn(initial: Int) -> Unit effect Time {
    count = initial
    last_updated = Time::now()
  }
}

// caller:
Counter::spawn(42)
```

`spawn` can take parameters; those become arguments to the static `Type::spawn(...)` call. If `spawn` panics, the actor's supervision policy applies.

## Multi-typed `receive`

An actor can declare multiple `receive` blocks, each typed differently. Each is its own logical inbox:

```
data CounterMsg     { Inc, Get, Stop }
data LifetimeSignal { Shutdown }

actor Counter {
  state { count: Int = 0 }

  spawn() -> Unit {}

  receive<CounterMsg>(msg) {
    match msg {
      CounterMsg::Inc  -> count with mut count + 1
      CounterMsg::Get  -> sender.send(count)
      CounterMsg::Stop -> stop()
    }
  }

  receive<LifetimeSignal>(_) {
    // graceful shutdown — flush, notify, then terminate
    stop()
  }
}
```

The runtime routes incoming messages by type. Senders call `target.send(msg)`; the runtime delivers it to the matching `receive`. If an actor tries to send a message of a type the target does not handle, that is a compile error.

### `concurrency N` — the mailbox depth (owner decision D2, 2026-08-11)

Each `receive` owns its own mailbox, and how deep that mailbox is is **written, not guessed**:

```
fn receive<Inc>(m: Inc) -> Unit effect Log concurrency 12 { ... }
```

`concurrency N` is a **tail clause**, after the return type and the effect row — deliberately *not* a generic argument. The `<…>` already carries the dispatch key, and putting a value beside a type there would make one list out of two unrelated things. It is slot **metadata**: the desugar reads it to size the mailbox and it never reaches the generated `Receive<T, M>` method, so the trait's arity and its coherence row are untouched.

Omitted means **4**. The clause takes a bare integer between 1 and 1024 (E0315 otherwise): 0 would reserve a mailbox nothing could ever be delivered into, and 1024 is the bounded scan that searches the slots.

What `N` buys today is **queue depth** — how many messages of that type may be resident at once. `CLAUDE.md` defines a block as "the message plus the max transient of the chain", which would make `N` a count of full call-chain reservations; the two numbers coincide while every handler runs to completion on the drain's own stack, and they diverge the moment a handler can suspend (`await`). The clause is specified as **queue depth** until then, and this paragraph — together with [`Slots.ckh`](../tests/corpus/stdlib/Slots.ckh), the unit that implements it — is where that choice is recorded: when `await` lands, the slice that adds it decides whether `N` starts also reserving the chain's transients, and it will find the question stated rather than have to re-derive it.

A full mailbox does not block and does not allocate: the send raises and crashes the system, naming the receive slot and the `concurrency` it declared.

Inside any `receive`:

- **`self`** — the current actor, as `Actor<Self>`.
- **`sender`** — the actor that sent the current message, as an opaque `Actor<_>` suitable for fire-and-forget replies. For typed reply, embed the reply channel in the message.
- **`stop()`** — terminate the actor.

## Inter-actor transport

Messages between actors travel over a **transport**. The transport is a runtime concern, not a per-actor source declaration: the actor source describes *what* is sent and received (typed messages); the deployment describes *how* those messages physically move. The source-level call site is always `target.send(msg)` regardless of transport — the wire is invisible at the call site by design, so source is portable across transports.

Transport is configured at application startup via the `CK_TRANSPORT` environment variable — one of the runtime's reserved keys in the [`.env` values layer](configuration.md#reserved-keys). A `.env.{env}` file may declare a default; the OS environment variable wins so deployment pipelines can override per-environment without source changes. That override rule is now the general rule for every runtime value (see [configuration.md](configuration.md#precedence)); `CK_TRANSPORT` is the precedent it generalizes.

```
CK_TRANSPORT=mailbox  ckc run myapp        # the v1 default
```

| Transport | Status | Wire model | Cluster boundary |
|---|---|---|---|
| `Mailbox` | v1 — locked | Runtime-owned IPC; shared memory within process, transparent network within cluster | Single cluster |
| `Grpc` | post-v1 | Typed RPC; `.proto` emitted from `receive<T>` signatures at compile time | Cross-cluster, cross-language |
| (others) | post-v1 | Library work | n/a |

The transport is **symmetric per actor pair**: if actor A sends to actor B over a given transport, B's responses to A travel the same way. The model has no concept of "A uses Mailbox, B uses gRPC for the same conversation" — that pathology is ruled out at the framework level.

Inter-actor transport is distinct from an actor's HTTP verb slots. Those slots are **external receivers** that accept requests from outside the actor system over HTTP (see [HTTP actors and auto-routing](#http-actors-and-auto-routing)). They are layered on top of whatever internal transport is in use. An HTTP actor still talks to peer actors via the configured internal transport; HTTP is purely how external callers reach it.

### Why Mailbox is the v1-only transport

- **Runtime-owned IPC.** The runtime carries every message; the supervisor and the meta-substrate get full visibility into sends, receives, queue depths, latencies, and retries. Any wire transport cedes part of that visibility to the network layer.
- **Durability.** Mailbox messages can be persisted, replayed, and resupervised. Wire transports are stateless at the protocol level — durability has to be reconstructed.
- **Transparent distribution within a cluster.** The runtime ships messages over its own protocol within the cluster; from source's perspective, in-process and cross-node are identical. Adding a second transport before this is rock-solid would split the runtime's mental model.

### Open sub-questions

Tracked under [inter-actor transport](#inter-actor-transport); all post-v1 concerns (v1 is unblocked):

- **Project-config file syntax.** Env var is locked as primary; a config-file alternative is secondary. The file format depends on the not-yet-designed project-packaging concern.
- **Build-time vs startup-time choice for post-v1.** If a transport requires compile artifacts (gRPC's `.proto`), the choice may be locked at build time rather than startup.
- **`ActorId<T>` portability across transports.** Parameterize by transport (`ActorId<T, Mailbox>`) or resolve handles per-transport internally.

## `despawn`

```
actor Counter {
  despawn() -> Unit {
    Log::info("counter terminated at " + count.show())
  }
}
```

`despawn` runs exactly once when the actor is being destroyed. It is to an actor what `defer` is to a function: a guaranteed cleanup hook. It runs whatever the cause of termination — spawn returned with no further work, `stop()` was called, the supervisor killed the actor, a panic occurred, or the program is exiting.

`despawn` returns `Unit`: a normal function whose body produces no value. After it returns, the runtime destroys the actor — there is no further code path from despawn's caller (the caller is the runtime, not user code).

> **Scope today (T13, 2026-08-12):** `despawn` runs from the hard kill — the generated `Actor::stop`, whatever reached it (`stop()` from a `receive`, from `spawn`, or from a helper). It runs **first**, before the tick registration is released, the instance is deregistered and the region is unmapped, so it still reads live state. The supervisor-killed and panic paths do not exist yet; when they land they bottom out in the same `stop`. Gated by `tests/corpus_test_run/actor_despawn`.

## `test`

> **Not enforced today** (T7, 2026-08-11): the §2a desugar accepts an actor
> with NO `test { }` block at all, and an EMPTY `test {}` is accepted and
> inert (parses, drops with the sugar, asserts nothing) — verified standalone
> against `ck_load::desugar`. "Required, no exceptions" below is the intended
> rule; today presence is neither checked nor run.

Every actor must include a `test { ... }` block — **no exceptions, `Main` included**. When non-empty, the block provides an in-memory implementation mirroring the actor's surface — same slots, same signatures — with deterministic in-memory bodies and `seed fn` helpers for setup (seeding `state` only; inspection reads the state fields directly):

```
actor Counter {
  state { count: Int = 0 }
  spawn(initial: Int) -> Unit { count = initial }
  receive<CounterMsg>(msg) { ... }
  despawn() -> Unit {}

  test {
    state { count: Int = 0 }
    spawn(initial: Int) { count = initial }
    receive<CounterMsg>(msg) {
      match msg {
        CounterMsg::Inc  -> count = count + 1
        CounterMsg::Get  -> sender.send(count)
        CounterMsg::Stop -> stop()
      }
    }
    despawn() {}

    seed fn set(n: Int) -> Unit { count = n }   // seeds state; a test reads `count` directly to inspect
  }
}
```

**The block is mandatory; richness is not.** A leaf actor — no `state`, and nothing spawns or sends to it, so its mock is never consumed — writes the empty block:

```
actor Main {
  spawn() -> Unit effect Log { greet("world") }

  test {}
}
```

`test {}` is the whole ceremony. The compiler infers an empty `spawn` and no other slots; you never hand-write the hollow `spawn() {}`. The rule is presence, so no actor can silently ship without a test surface — but *what an actor's behaviour asserts* lives in `test fn`s and depends on the application. For a leaf entry actor like `Main`, the block is empty and the app-specific verification (spawn the flow, assert on the mocked effects) is written as `test fn`s.

`test fn` declarations exercise actors the same way they exercise effects — the actor's `test` impl is wired in automatically. See [effects.md](effects.md#writing-tests).

## HTTP actors and auto-routing

> **Unwritable today** (T7, 2026-08-11): `const path` does not parse either —
> the same actor-scope `const` refusal (**E0307**) as `const lifetime` below.
> This section describes the intended surface; nothing below runs.

HTTP is the first protocol with language-level support. WebSocket and gRPC will follow the same auto-routing + schema-emission pattern; the design here is the template, not a permanent privilege.

The full route grammar, the standalone route parser, placeholder destructuring, static analysis, OpenAPI emission, and the runtime dispatch path live in [http-routing.md](http-routing.md). This section gives only the actor-shaped summary.

An HTTP actor is **one actor per route**: it declares a single `const path` and one slot per HTTP verb it handles. The slot's name *is* the lowercase verb (`get`, `post`, `put`, `patch`, `delete`, `head`, `options`); each is declared independently and may have its own signature. Typed placeholders in the path (`{id: Int}`) destructure into matching, name- and type-checked slot parameters — they are language-level route syntax, not a `Path::matches` library convention.

```
actor UsersApi {
  const path = "/api/users/{id: Int}"

  get(req: Request, id: Int) -> Response effect Db {
    user = Db::find_by_id(id)
    Response::ok_json(user)
  }

  delete(req: Request, id: Int) -> Response effect Db {
    Db::delete_by_id(id)
    Response::no_content()
  }

  test { ... }
}
```

At compile time the compiler aggregates every HTTP actor's `const path` and verb slots, validates that no two routes can match the same path (collision → compile error naming both locations), rejects a `const path` with no verb slot (dead route), and emits an OpenAPI 3.1 document as a build artifact. At runtime a single HTTP listener dispatches each request to the matching actor's verb slot; a route match with no slot for the method returns an automatic `405 Method Not Allowed`. HTTP actors are spawned at program start and live for the program's lifetime.

`const path` segments may use placeholders and wildcards (`*` = one segment, `**` = greedy remainder); the full grammar and modifiers are in [http-routing.md](http-routing.md#the-route-grammar).

## Supervision

> **Unwritable today** (T7, 2026-08-11): `const supervise` does not parse
> either — the same actor-scope `const` refusal (**E0307**) as `const
> lifetime` above. This section describes the intended surface; nothing below
> runs, and out-of-scope for T7's fix (a real answer needs `trap`, which does
> not reach codegen yet — `plan_actor.md`).

The runtime maintains a supervisor tree. Every spawned actor has its spawner as parent; the runtime watches for panics in `spawn`, `receive`, an HTTP slot, or `despawn` and applies the actor's declared supervision policy.

Policy is declared at the actor root via the special const `supervise`. Default if absent: `Permanent`.

```
actor Counter {
  const supervise = Permanent
  ...
}
```

| Policy | Behavior |
|---|---|
| `Permanent` | Always restart on crash |
| `Temporary` | Never restart |
| `Transient` | Restart only on panic, not on graceful `stop()` |
| `OneShot { max: Int, within: Duration }` | Restart up to N times in window, then escalate |
| `Escalate` | Let the panic walk up to the parent's supervisor |

When an actor crashes:

1. The runtime calls its `despawn` (cleanup).
2. The runtime applies the supervision policy.
3. For `Permanent` / `Transient` / `OneShot` (within budget), the actor is respawned — its `spawn` runs again with the original arguments, state resets to defaults.
4. For `Temporary`, the actor is gone; siblings are unaffected.
5. For `Escalate` (or `OneShot` budget exhausted), the panic walks up to the parent, whose policy then applies *to itself*.

If the panic reaches `Main` and `Main`'s policy does not recover, the program exits with the panic message and a non-zero status.

Custom supervisor *logic* — different policies per child, fan-out restarts, dynamic re-supervision — is deferred to v2 (see [open-questions.md](open-questions.md)).

## Actor IDs and references

Every live actor has a typed handle:

```
ActorId<T>             // typed handle to an actor of type T
Actor<T>               // value-like reference; the thing send() is called on
Actor::byId::<T>(id)   // lookup; returns Option<Actor<T>>; None if dead or wrong type
```

The type parameter is required at the lookup site so the compiler can check what messages the result accepts.

> **Bootstrap status (MA2c, 2026-07-03).** Send/receive *typing* is live: the
> compiler checks every `target.send(msg)` against the target actor's declared
> `receive<T>` set (a miss is **E0736**), and inside a `receive` body the
> message binder carries the declared `T` while `sender` is the opaque
> `Actor<_>`. In today's bootstrap the actor-reference type is written by
> naming the actor directly in a type annotation (`w: World` — the same
> mock-as-parameter surface the tests use); the explicit `Actor<T>` spelling
> and `ActorId<T>`/`Actor::byId` are not lifted yet, and `Type::spawn(args)`
> (actor creation) lands with the multi-actor slice (MA4). Sends do not *run*
> yet — the transport (`Mailbox`) is MA3's slice, and a send reaching code
> generation is an honest "does not lower yet" compile error until then.
>
> **Bootstrap status (MA3c-1, 2026-07-05).** Receive slots *compile*: each
> `receive<T>` body is hoisted into a handler fn and the actor gets a
> compiler-settled tag → handler dispatch table (the table the MA3c-2
> scheduler kernel dispatches off). One `receive` slot per message type is
> machine-checked — a duplicate is **E0737** ("the per-actor dispatch is a
> tag → handler table", decisions-scheduler-model.md). In the bootstrap a
> message rides ONE mailbox word (an `Int` or a bare-variant tag); richer
> message shapes are MA4's codec, and a `receive` body using `sender` is an
> honest "does not lower yet" error until MA3c-3.
>
> **Bootstrap status (MA3c-2a, 2026-07-05).** Actor **state is real**:
> `state { field: T = default, … }` lives one word per field at the base of
> the actor's arena bump space (bytes 16, 24, …), reserved by the spawn-side
> init — the cursor after init is the post-state watermark the per-dispatch
> arena reset (MA3c-2b) rewinds to. Inside `spawn` and `receive` bodies a
> field reads by bare name at its DECLARED type and mutates with `with mut`
> (the single operator — the carve-out above; bare `=` remains a parse
> error), lowering to word loads/stores off the region the receive ABI's
> first word carries. Bootstrap frame, each edge an honest error: fields are
> `Int`/`i64` (or an opaque `Region` handle) with `Int`-literal defaults —
> wider fields and richer defaults are MA4's codec; actor `const`s / helper
> `fn`s in slot bodies, and `with mut` on `let` locals / `Buffer`s, are
> later slices.

Inside an actor's slots, the following are in scope without qualification:

- **`self`** — current actor.
- **`sender`** — the actor that sent the current message (inside `receive`).
- **`stop()`** — terminate self.
- **`spawn<T>(args)`** — spawn a child actor.

State fields and `const` declarations are also accessible by bare name inside the actor (no `Self::` prefix).

## Lifecycle

1. The actor is created via `Type::spawn(args)`. Memory and state are allocated.
2. `spawn(args)` runs.
3. If neither `receive` nor an HTTP slot is declared, the actor's job is done; proceed to step 5.
4. Otherwise the actor lives, processing messages and HTTP requests, until:
   - `stop()` is called from within, or
   - the supervisor decides to terminate it, or
   - the program is exiting.
5. `despawn()` runs.
6. Resources release; the actor is dead.

`despawn` always runs in step 5, regardless of how termination was triggered.

### How a live actor is driven

Step 4 is not a loop somebody runs on the actor's behalf. **Every actor with a `receive` set registers exactly one recurring tick in its own start, and drains its own mailboxes when that tick fires** (owner decision D4, 2026-08-12). There is no scheduler pass over a registry, no root privilege and no central loop: an actor started ten levels down is driven identically to one started at the top, because the only thing that makes an actor run is the registration it made for itself.

The recurrence itself is the one unboundedness CkLang's surface deliberately cannot spell — every loop in the language carries a declared bound (`while<N>`, `rec<N>`), so "fire indefinitely" lives in the tick and nowhere else ([plan_actor.md](../plan_actor.md) §4). A handler makes its own registration **one-shot for the span of its body** — stopped on entry, armed again on exit — so a drain can never be entered twice over the same `uniq` state.

**Program exit is the last registration going away.** The hard kill releases the actor's tick, so the registry emptying and the last row going inactive are the same event. An actor that never stops keeps the program running, which is correct: servers do not exit.

The period is a project setting — `const tickInterval: Int` in `project.ck`, in nanoseconds, defaulting to 1 ms with a 100 µs floor. See [modules.md](modules.md#the-manifest-and-the-project-root) for the number and the reasoning behind it.

## Spawning and the actor tree

Actors spawn other actors via `Type::spawn(args)`:

```
actor Main {
  spawn() -> Unit {
    Counter::spawn(0)
    HelloWorld::spawn()
  }
}
```

The runtime tracks the tree: `Main` is the root (spawned by the runtime); both `Counter` and `HelloWorld` are children. When a child crashes, supervision rules apply at the child's policy and may walk up the tree.

`Type::spawn(args)` returns `Actor<T>` — a handle through which messages can be sent. To detach (no later interaction), discard the handle.

## Pure functions outside actors

Pure functions (no `effect` clause) need no actor context. They can be called from any actor's slots, from other pure functions, or from a top-level expression in tests:

```
fn double(n: Int) -> Int { n * 2 }
fn parse_int(s: String) -> Int or ParseErr { ... }
```

Effectful functions must be called from within an actor — that is the execution context where effects are provided. The effects an actor needs are computed from its slots' effect rows, not declared (see [Effects are resolved callee-driven](#effects-are-resolved-callee-driven)).

## Observability — the meta-substrate's first manifestation

Actors emit observability events to the **meta substrate** (see [principles.md](principles.md#the-two-substrate-runtime)). At minimum, every actor contributes:

- Message rates (per typed mailbox)
- Mailbox depths (queue lengths)
- Per-`receive` processing time
- HTTP request/response latency (for HTTP actors)
- Spawn/despawn lifecycle events
- Supervisor restart counts and policy decisions
- Trace propagation across `send` boundaries (automatic)

These events flow through the same `Meta` effect that asserts and Panic raises use. The runtime ships `RuntimeMeta` as the default `Meta` provider; route events elsewhere by selecting a different `provides Meta` module (e.g. `HoneycombMeta`) in the environment's config — applied per environment, not per actor.

What actually emits depends on the runtime mode:

| Mode | Actor events emitted |
|---|---|
| `release` | Actor crashes, supervisor decisions |
| `dev` | Above + spawn/despawn + message rates + processing time |
| `debug` | Above + every `receive` invocation + per-message timing + state mutations |

Mode is set at process start (see [principles.md](principles.md#run-modes)). The compiler always generates code capable of emitting any event; the runtime gates emission per mode.

The full schema and subscription contract for these events live in the meta-substrate doc (see [open-questions.md](open-questions.md) until that lands).

Per-actor mode override and dynamic subscription are deferred to v2; v1 ships with one mode for the whole program and a static subscription list at the meta-supervisor.

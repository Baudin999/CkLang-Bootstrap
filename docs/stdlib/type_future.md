# `Future<T>` — handle for non-`Unit`-returning ephemeral actors

**Status: Pending.** Return-type-per-lifetime mapping is open per [actor lifetime](../actors.md#actor-lifetime).

## Role

`Future<T>` is the handle returned by spawning an `Ephemeral` actor that returns a non-`Unit` value. It is the language's Task / Promise shape — a way for the spawner to retrieve the actor's eventual return value.

Locked in [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types) at the role level.

## What is currently locked

- **`Future<T>` is the shape returned by `Type::spawn(args)`** for an `Ephemeral` actor whose return type is `T` (where `T ≠ Unit`).
- **Existence as a stdlib type.**
- **Used only with `Ephemeral` actors.** `Singleton` actors don't return values to the spawner (the spawner is the runtime). `Bound` actors return `Actor<Self>` — not `Future<T>`.

## What is pending design

Per [actor lifetime](../actors.md#actor-lifetime), three related sub-questions block locking:

1. **`Type::spawn(args)` return type per lifetime.**
   - `Bound` actor → `Actor<Self>`. (Locked.)
   - `Singleton`'s spawn is called by the runtime — what does an explicit `Type::spawn(args)` return at a user call site? Existing handle? Compile error?
   - `Ephemeral` returning `Unit` → no handle.
   - `Ephemeral` returning `T` → **`Future<T>`** (the Task shape). This is what `Future<T>` is *for*.

2. **`Future<T>` operation surface.** Expected operations:
   - `await(f: Future<T>) -> T or ActorCrashed` — block this actor until the ephemeral completes.
   - `poll(f: Future<T>) -> T or Pending or ActorCrashed` — non-blocking check.
   - `cancel(f: Future<T>) -> Unit` — terminate the spawned actor; future yields `Cancelled`.

   The exact names and the error/cancellation payload shape are pending.

3. **`Future<T>` and `Async`.** `await` is naturally an `Async`-yielding point — it suspends the current actor until the future resolves. The integration with `effect Async` is part of [open question #3 (Async-as-effect design)](../open-questions.md) and [async-as-effect design](effect_async.md).

## What `Future<T>` is *not*

- **Not a monad to compose with `map` / `flatMap`.** CkLang does not generally do monadic composition; an actor that wants to chain "do A, then B with A's result" just calls `await(spawn_a()) |> spawn_b()` (sketch syntax).
- **Not a representation of an arbitrary deferred computation.** `Future<T>` is specifically the return-value handle for an ephemeral actor. There is no separate "promise" or "deferred" type — actors are the language's unit of concurrent execution.
- **Not a way to keep a reference to a finished actor.** Once an `Ephemeral` actor's body returns, the actor is gone (despawned, supervisor-permitting). The `Future<T>` carries the value, not a handle to the dead actor.

## Why pending

The `Future<T>` API depends on:

- The full `Ephemeral` lifetime model ([actor lifetime](../actors.md#actor-lifetime)).
- The `Async` operation surface ([async-as-effect design](effect_async.md)), specifically whether `await` is part of `Async` or its own primitive.
- The supervisor-failure propagation policy (how does `await` see a supervisor-killed ephemeral?).

All three are open. Locking `Future<T>` before they're answered risks needing to revisit it.

## See also

- [../actors.md](../actors.md) — actor lifetimes, `Ephemeral` / `Singleton` / `Bound`.
- [actor lifetime](../actors.md#actor-lifetime) — the open record on actor-lifetime sub-questions.
- [effect_async.md](effect_async.md) — `await` is an async-yielding point.
- [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types) — canonical role declaration.

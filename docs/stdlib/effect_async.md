# `effect Async` — yield, delay, tick, async iteration

**Status: Pending.** The decision that `Async` exists as a standard effect is locked (2026-05-21). The operation surface and several integration questions are open — see [../../todo.md](../../todo.md) item 3.

## Role

`Async` is the capability for **yielding** to the runtime: explicit suspension points that let the actor's mailbox process other messages, the scheduler advance other actors, or wall-clock time pass before resumption. Functions that yield, delay, tick periodically, or iterate over async streams must declare `effect Async`.

The actor model alone does not cover these needs:

- Yielding mid-computation so the mailbox can handle a higher-priority message.
- Delaying without holding the actor's `receive` loop hostage.
- Periodic ticks (`every 1s`).
- Async iteration — consuming a stream where each next-element fetch is itself a suspension point.

`Async` is the effect that makes those operations declarable, mockable, and traceable.

## Operation surface (sketched — not locked)

```
effect Async {
  fn delay(d: Duration)  -> Unit
  fn yield()             -> Unit
  fn tick(d: Duration)   -> Tick           // shape pending
  // async iterator shape — pending
}
```

These names and signatures are placeholders. The locked decision is **that `Async` exists with operations along these lines**, not that this exact contract is final.

## What is locked

- **`Async` exists as a standard effect.** Decision recorded in [../../todo.md](../../todo.md) item 3.
- **Role.** Yield, delay, tick, async iteration — operations the actor model doesn't subsume.
- **`Async::delay` is distinct from `Time::sleep`.** See [effect_time.md#time-vs-async](effect_time.md#time-vs-async).

## What is pending design

Five sub-questions, all open per [../../todo.md](../../todo.md) item 3:

1. **Operation set.** At minimum `delay(d: Duration)`, `yield()`, a periodic-tick shape, and an async-iterator shape. The full signatures need locking.
2. **Implicit on every actor, or explicit?** Every actor's runtime is async; does that mean `effect Async` is implicit on every actor (no declaration needed when calling `Async::*`), or must it be declared like any other effect? Implicit is ergonomic; explicit matches the rest of the effects discipline.
3. **`receive` ↔ `Async::yield`.** Actor `receive` is already an await point. Is `receive` a special form, or sugar over an `Async` primitive? If the latter, every `receive` is an `effect Async` site.
4. **Async iterators.** Shape unknown — `Iter<T, Async>` as a row, generator syntax, a dedicated `AsyncIter<T>` type, or something else.
5. **Meta-substrate interaction.** Does every `await` / `yield` / `delay` emit a `Meta` event? Almost certainly yes in `debug` mode; the boundary for `dev` and `release` modes is pending alongside the [meta-substrate emission table](../meta-substrate.md#mode-based-emission).

## Why this is intentionally not yet specified

Each of the open sub-questions has knock-on effects on actor semantics, message-passing semantics, and the meta-substrate emission table. Locking the operation surface without locking the four other questions would lock the wrong surface. The design pass for `Async` is therefore deferred until either (a) the actor / receive / yield boundary is decided, or (b) a concrete program needs the missing operations.

## See also

- [../../todo.md#3-async-as-effect-design](../../todo.md) — the canonical open-question record.
- [effect_time.md](effect_time.md) — `Time::sleep` vs `Async::delay`.
- [../actors.md](../actors.md) — `receive` is the existing await point; `Async` will integrate with it.
- [../meta-substrate.md](../meta-substrate.md) — emission table that `Async` operations will populate.

# `effect Alloc<Ctx>` — allocation-context marker

**Status: Locked as a marker effect.** Operation contracts: none (markers have no operations).

`Alloc<Ctx>` is the only **marker effect** in the standard effect set. It has no operations callable as `Alloc::*`. Instead, the compiler attaches `Alloc<Ctx>` to the effect row of any function whose body constructs values — capturing *where the allocation happens* in the function's signature, parameterized by the allocation context `Ctx`.

See [../effects.md](../effects.md#operation-effects-vs-marker-effects) for the marker-effect mechanism in general.

## Why the context parameter `<Ctx>`

CkLang has [no garbage collector](../principles.md#no-gc) (locked decision). Memory is managed by **actor-local arenas with ownership transfer on send**. The `<Ctx>` parameter is how a function's signature declares *which arena* allocations land in — the calling actor's arena, a scoped arena set up by a `with` block, the message-send arena that participates in cross-actor ownership transfer, etc.

This makes allocation a *visible* effect, the same way `File` and `Net` are visible. A function that allocates in arena `A` cannot be silently called from a context that allocates only in arena `B`: the effect row catches the mismatch at compile time.

## Contract (sketch)

```
effect Alloc<Ctx> { }   // no operations; marker only
```

The compiler treats `Alloc<Ctx>` as a tag the type system propagates through call sites, not as an effect with user-callable operations.

## What is locked

- **Existence as a marker effect.** Confirmed in [../effects.md](../effects.md#standard-effect-set).
- **Role.** Allocations are tracked through the effect system, not through a separate type discipline.
- **The "no GC" commitment.** Actor-local arenas + ownership transfer on send is the load-bearing design that `Alloc<Ctx>` makes visible at the call-site level. See [../principles.md#no-gc](../principles.md#no-gc) and [../runtime.md#the-native-floor](../runtime.md#the-native-floor).

## What is *not yet* locked

- The full shape of `Ctx` — likely a type-level identifier for an arena, but the encoding (phantom marker, kind, structural) is part of the stdlib design pass.
- Whether `with arena { … }`-style scoping syntax materializes as a separate language construct, or as ordinary actor / function nesting with the effect row carrying the change.
- Interaction with `Async` — does yielding across an `Async` point carry the `Alloc<Ctx>` context with it? Almost certainly yes; not yet written down.
- Interaction with the meta-substrate `AllocationOccurred` event — the variant exists (see [../meta-substrate.md](../meta-substrate.md)), but the binding from `Alloc<Ctx>` site to event payload is part of the stdlib design pass.

These are deferred to the stdlib design phase. The marker effect exists; its operational details follow once arenas are fully written up.

## No `test` block?

`Alloc<Ctx>` is a marker effect. The mandatory `test` block on effect declarations is for *operation* effects — there are no operations to mock. The compiler's marker-effect rule carves this out; see [../effects.md](../effects.md#operation-effects-vs-marker-effects).

## See also

- [../effects.md#operation-effects-vs-marker-effects](../effects.md#operation-effects-vs-marker-effects) — marker effects in general.
- [../principles.md#no-gc](../principles.md#no-gc) — the no-GC commitment; load-bearing for record/replay, time-travel, and the failure-and-observation model.
- [../runtime.md](../runtime.md) — arenas as a floor primitive, ownership transfer as message transport.

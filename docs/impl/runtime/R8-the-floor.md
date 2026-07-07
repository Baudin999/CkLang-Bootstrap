# The rest of the floor — multi-actor messaging

| | |
|---|---|
| **Phase** | D — concurrency & supervision (orders 13–15) |
| **Order** | 14 |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [R7 — Native leaf](R7-native-leaf.md) (order 12); the [substrate](substrate-and-supervisor.md) (order 5); [R9 — Lifetimes & supervision](R9-lifetimes-supervision.md) (order 13) |
| **Front-end prerequisite** | `actor` declarations + user-facing `spawn` / `send` / `receive` typing |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `03-the-floor.md` |

The [substrate slice](substrate-and-supervisor.md) (order 1) already landed the floor's *basics* — single carrier, shared event loop, one mailbox, a safe arena, and the supervisor's spawn/reclaim mechanism. **This slice adds the rest:** `send` / `receive` *between user actors* and ownership-on-`send` transport (the concurrency the substrate's single-child-at-a-time loop did not need). See [runtime.md · the native floor](../../runtime.md#the-native-floor). Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

Multi-actor messaging on the minimal floor: two user actors `send` typed messages and `receive` them, with ownership-on-`send` transport moving an owned value between arenas. Keep it minimal — no work-stealing, no multi-carrier (those arrive with [R10](R10-as-if-optimizer.md), the same order).

## Gating fixture

`MessageSent` / `MessageReceived` **between two user actors**. This is where `trap`'s any-order rule first earns its keep (the substrate's single-actor stream was totally ordered).

## Mechanism status

The floor *machinery* is design-locked: the floor in [runtime.md](../../runtime.md#the-native-floor), the `Mailbox` transport in [actors.md](../../actors.md#inter-actor-transport).

## Blocked on

The **user-facing `spawn` surface** — what `Type::spawn()` returns to the caller, and the `ActorId<T>` handle a sender holds — is open ([actor lifetime](../../actors.md#actor-lifetime), [inter-actor transport](../../actors.md#inter-actor-transport)). The substrate sidestepped this by spawning runtime-internally; *user-actor* messaging cannot — a sender needs a handle. The slice is blocked **there**, not on the engine.

## Scope

- **In:** user-actor `send` / `receive`, ownership-on-`send` transport between arenas, `ActorId<T>` handles.
- **Out:** the floor basics already in the [substrate](substrate-and-supervisor.md) (order 1); lifetimes & supervision restart (order 9 / [R9](R9-lifetimes-supervision.md)); the as-if optimizer + multi-carrier ([R10](R10-as-if-optimizer.md)).

## Open questions / to refine

- Resolve the user-facing `spawn` return surface + `ActorId<T>` ([actor lifetime](../../actors.md#actor-lifetime), [inter-actor transport](../../actors.md#inter-actor-transport)) before this can move 🚫 → ⬜.
- _(refine here)_
